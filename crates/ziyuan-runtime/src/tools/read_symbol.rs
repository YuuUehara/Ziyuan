//! 按符号名精准直读源码定义体：`read_symbol`（随 `Capability::ReadFile` 授予，零新增玉玺代码）。
//!
//! 复用 `.ziyuan/index/symbols-v1.json` 增量符号索引与起止行号，一步直读函数、结构体、枚举、
//! trait、impl、类、接口等实现体，减少 `find_symbols` + `read_file` 两轮往返与上下文消耗。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::BoxError;
use crate::agent_loop::{Tool, ToolSpec};

use super::{
    MAX_OUTLINE_BYTES, MAX_READ_BYTES, MAX_SYMBOL_FILE_BYTES, Sandbox, StagedEntry, index,
    object_args, optional_bool, optional_i64, optional_string, required_string, symbols,
    under_skipped,
};

/// 单次 `read_symbol` 默认与最多返回的正文行数、前置上下文行上限、最多直接展开的同名定义数。
const DEFAULT_MAX_LINES: usize = 200;
const MAX_SYMBOL_LINES: usize = 400;
const MAX_CONTEXT_BEFORE: usize = 20;
const MAX_EXPANDED_MATCHES: usize = 3;

pub(super) struct ReadSymbol(pub(super) Arc<Sandbox>);

impl Tool for ReadSymbol {
    fn is_read_only(&self) -> bool {
        true
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "read_symbol".into(),
            description: format!(
                "在授权范围（{}）内按符号名（短名或限定名如 `Court::apply`）一步直读完整定义体源码与行号；暂存改动优先于磁盘。建议传 path 限文件或目录、kind 限类别以精准定位；若同名定义超过 {MAX_EXPANDED_MATCHES} 处则列出候选供缩小范围。默认带行号（方便衔接 replace_text 行范围锚定），单定义默认最多 {DEFAULT_MAX_LINES} 行（上限 {MAX_SYMBOL_LINES} 行），总输出不超过 {} KiB。",
                self.0.scope_label(),
                MAX_READ_BYTES / 1024
            ),
            input_schema_json: format!(
                r#"{{"type":"object","properties":{{"symbol":{{"type":"string","description":"要读取的符号名（如 apply 或 Court::apply）"}},"path":{{"type":"string","description":"可选：限定单个相对文件或目录；省略则扫描整个授权范围"}},"kind":{{"type":"string","description":"可选：限定符号类别，如 fn、struct、enum、trait、impl、class、interface、type、const、mod"}},"context_before":{{"type":"integer","description":"可选：额外向前包含 0 到 {MAX_CONTEXT_BEFORE} 行（用于连带读取文档注释或属性宏），默认 0"}},"max_lines":{{"type":"integer","description":"可选：单个符号最多返回 1 到 {MAX_SYMBOL_LINES} 行，默认 {DEFAULT_MAX_LINES}"}},"line_numbers":{{"type":"boolean","description":"可选：是否附加 1 起始行号前缀，默认 true"}}}},"required":["symbol"],"additionalProperties":false}}"#
            ),
        }
    }

    fn execute(&self, args_json: &str) -> Result<String, BoxError> {
        let args = object_args(
            args_json,
            &[
                "symbol",
                "path",
                "kind",
                "context_before",
                "max_lines",
                "line_numbers",
            ],
        )?;
        let symbol = required_string(&args, "symbol")?.trim().to_owned();
        if symbol.is_empty() {
            return Err("symbol 不能为空".into());
        }
        let path = optional_string(&args, "path")?
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty() && p != ".");
        let kind = optional_string(&args, "kind")?
            .map(|k| k.trim().to_owned())
            .filter(|k| !k.is_empty());
        let context_before = match optional_i64(&args, "context_before")? {
            None => 0usize,
            Some(n) if (0..=MAX_CONTEXT_BEFORE as i64).contains(&n) => n as usize,
            Some(_) => {
                return Err(format!("context_before 须在 0 到 {MAX_CONTEXT_BEFORE} 之间").into());
            }
        };
        let max_lines = match optional_i64(&args, "max_lines")? {
            None => DEFAULT_MAX_LINES,
            Some(n) if (1..=MAX_SYMBOL_LINES as i64).contains(&n) => n as usize,
            Some(_) => return Err(format!("max_lines 须在 1 到 {MAX_SYMBOL_LINES} 之间").into()),
        };
        let line_numbers = optional_bool(&args, "line_numbers")?.unwrap_or(true);

        let mut matches: Vec<(String, Option<PathBuf>, symbols::Symbol)> = Vec::new();
        let staged_snapshot: BTreeMap<String, Option<String>> = {
            let staged = self.0.staged.lock().expect("暂存区锁未中毒");
            staged
                .iter()
                .map(|(k, v)| (k.clone(), (!v.deleted).then(|| v.after.clone())))
                .collect()
        };

        // 单文件直查快速路径（先检查暂存再检查磁盘，允许直读跳过目录如测试夹具中的显式文件）。
        if let Some(relative) = path.as_deref() {
            match self.0.staged_entry(relative) {
                Some(StagedEntry::Deleted) => {
                    return Err(format!("{relative} 已被暂存删除").into());
                }
                Some(StagedEntry::Content(staged)) => {
                    let (_, key) = self.0.resolve_write(relative)?;
                    let Some((_, syms)) = symbols::extract_for_path(Path::new(&key), &staged)
                    else {
                        return Err(format!("{key} 暂不支持符号提取，请改用 read_file").into());
                    };
                    for sym in syms {
                        if matches_symbol(&sym, &symbol, kind.as_deref()) {
                            matches.push((key.clone(), None, sym));
                        }
                    }
                }
                None => {
                    let resolved = self.0.resolve(relative)?;
                    if resolved.is_file() {
                        let display_path = self.0.display(&resolved);
                        let meta = fs::metadata(&resolved)?;
                        if meta.len() > MAX_OUTLINE_BYTES as u64 {
                            return Err(format!(
                                "文件过大（{} 字节），请改用 read_file 按行读取",
                                meta.len()
                            )
                            .into());
                        }
                        if symbols::Language::from_path(Path::new(&display_path)).is_none() {
                            return Err(format!(
                                "{display_path} 暂不支持符号提取，请改用 read_file"
                            )
                            .into());
                        }
                        let syms = self.load_file_symbols(&display_path, &resolved, &meta)?;
                        for sym in syms {
                            if matches_symbol(&sym, &symbol, kind.as_deref()) {
                                matches.push((display_path.clone(), Some(resolved.clone()), sym));
                            }
                        }
                    } else {
                        if under_skipped(&self.0.root, &resolved) {
                            return Err(format!("不搜索构建产物: {relative}").into());
                        }
                        self.collect_matches_under(
                            &[resolved],
                            &staged_snapshot,
                            &symbol,
                            kind.as_deref(),
                            &mut matches,
                        )?;
                    }
                }
            }
        } else {
            self.collect_matches_under(
                &self.0.scope,
                &staged_snapshot,
                &symbol,
                kind.as_deref(),
                &mut matches,
            )?;
        }

        if matches.is_empty() {
            return Ok(format!(
                "未找到符号 `{symbol}`{}（可用 find_symbols 或 rank_code 模糊查找）",
                path.as_deref()
                    .map(|p| format!("（范围：{p}）"))
                    .unwrap_or_default()
            ));
        }

        if matches.len() > MAX_EXPANDED_MATCHES {
            let mut out = format!(
                "符号 `{symbol}` 匹配到 {} 处定义（超过自动展开上限 {MAX_EXPANDED_MATCHES}），请传 path 或 kind 缩小范围：\n",
                matches.len()
            );
            for (rel, _, sym) in matches.iter().take(25) {
                out.push_str(&format!(
                    "{rel}:{}: [{}] {} — {}\n",
                    sym.line_span(),
                    sym.kind,
                    sym.name,
                    sym.signature
                ));
            }
            if matches.len() > 25 {
                out.push_str(&format!("…另余 {} 处未列出", matches.len() - 25));
            } else {
                out.pop();
            }
            return Ok(out);
        }

        let mut out = String::new();
        let mut total_bytes = 0usize;
        for (idx, (rel, disk_path, sym)) in matches.iter().enumerate() {
            let content = if let Some(Some(staged)) = staged_snapshot.get(rel) {
                staged.clone()
            } else if let Some(disk) = disk_path {
                fs::read_to_string(disk)?
            } else {
                let resolved = self.0.resolve(rel)?;
                fs::read_to_string(resolved)?
            };
            let lines: Vec<&str> = content.lines().collect();
            let total_lines = lines.len();
            if total_lines == 0 {
                continue;
            }
            let start_line = sym.line.saturating_sub(context_before).max(1);
            let sym_end = sym.end_line.max(sym.line).min(total_lines);
            let max_end = start_line
                .saturating_add(max_lines.saturating_sub(1))
                .min(total_lines);
            let end_line = sym_end.min(max_end);

            let mut section = format!(
                "{rel}:{}-{} [{}] {}\n",
                start_line, end_line, sym.kind, sym.name
            );
            for line_no in start_line..=end_line {
                let text = lines.get(line_no - 1).copied().unwrap_or("");
                if line_numbers {
                    section.push_str(&format!("{line_no}: {text}\n"));
                } else {
                    section.push_str(text);
                    section.push('\n');
                }
            }
            if sym_end > end_line {
                section.push_str(&format!(
                    "[定义共到第 {sym_end} 行，已按 max_lines={max_lines} 截断；可用 read_file(path=\"{rel}\", start_line={}, end_line={sym_end}) 续读]\n",
                    end_line + 1
                ));
            }
            if idx > 0 {
                section.insert(0, '\n');
            }
            if total_bytes + section.len() > MAX_READ_BYTES {
                let remain = MAX_READ_BYTES.saturating_sub(total_bytes);
                if remain > 80 {
                    let cut = floor_char_boundary(&section, remain.saturating_sub(48));
                    out.push_str(&section[..cut]);
                    out.push_str("\n[总输出已达 64 KiB 上限，已截断]");
                } else if !out.is_empty() {
                    out.push_str("\n[其余同名定义因 64 KiB 上限未展开]");
                }
                break;
            }
            total_bytes += section.len();
            out.push_str(&section);
        }
        while out.ends_with('\n') {
            out.pop();
        }
        Ok(out)
    }
}

impl ReadSymbol {
    fn load_file_symbols(
        &self,
        display_path: &str,
        resolved: &Path,
        meta: &fs::Metadata,
    ) -> Result<Vec<symbols::Symbol>, BoxError> {
        let stamp = index::FileStamp::from_metadata(meta);
        if let Some(stamp) = stamp {
            let cached = {
                let mut idx = self.0.symbol_index.lock().expect("符号索引锁未中毒");
                idx.get_symbols(display_path, stamp)
            };
            if let Some(syms) = cached {
                return Ok(syms);
            }
        }
        let bytes = fs::read(resolved)?;
        let text = String::from_utf8(bytes).map_err(|_| "不是 UTF-8 文本文件，无法读取符号")?;
        let Some((_, syms)) = symbols::extract_for_path(Path::new(display_path), &text) else {
            return Ok(Vec::new());
        };
        if let Some(stamp) = stamp {
            let mut idx = self.0.symbol_index.lock().expect("符号索引锁未中毒");
            idx.put_symbols(display_path.to_owned(), stamp, &syms);
            idx.flush_if_dirty();
        }
        Ok(syms)
    }

    fn collect_matches_under(
        &self,
        roots: &[PathBuf],
        staged_snapshot: &BTreeMap<String, Option<String>>,
        symbol: &str,
        kind: Option<&str>,
        matches: &mut Vec<(String, Option<PathBuf>, symbols::Symbol)>,
    ) -> Result<(), BoxError> {
        let mut files: BTreeMap<String, Option<PathBuf>> = BTreeMap::new();
        for root in roots {
            self.0.collect_symbol_files(root, &mut files)?;
        }
        let prefixes: Vec<String> = roots.iter().map(|d| self.0.display(d)).collect();
        for (rel, content) in staged_snapshot {
            let under = prefixes
                .iter()
                .any(|p| p == "." || rel == p || rel.starts_with(&format!("{p}/")));
            if !under {
                continue;
            }
            if content.is_some() {
                files.entry(rel.clone()).or_insert(None);
            } else {
                files.remove(rel);
            }
        }

        let mut index_dirty = false;
        for (rel, disk_path) in files {
            if symbols::Language::from_path(Path::new(&rel)).is_none() {
                continue;
            }
            let syms = if let Some(entry) = staged_snapshot.get(&rel) {
                let Some(staged) = entry else {
                    continue;
                };
                let Some((_, syms)) = symbols::extract_for_path(Path::new(&rel), staged) else {
                    continue;
                };
                syms
            } else if let Some(disk) = disk_path.as_ref() {
                let Ok(meta) = fs::metadata(disk) else {
                    continue;
                };
                if meta.len() > MAX_SYMBOL_FILE_BYTES {
                    continue;
                }
                let stamp = index::FileStamp::from_metadata(&meta);
                let cached = stamp.and_then(|s| {
                    let mut idx = self.0.symbol_index.lock().expect("符号索引锁未中毒");
                    idx.get_symbols(&rel, s)
                });
                if let Some(syms) = cached {
                    syms
                } else {
                    let Ok(text) = fs::read_to_string(disk) else {
                        continue;
                    };
                    let Some((_, syms)) = symbols::extract_for_path(Path::new(&rel), &text) else {
                        continue;
                    };
                    if let Some(s) = stamp {
                        let mut idx = self.0.symbol_index.lock().expect("符号索引锁未中毒");
                        idx.put_symbols(rel.clone(), s, &syms);
                        index_dirty = true;
                    }
                    syms
                }
            } else {
                continue;
            };
            for sym in syms {
                if matches_symbol(&sym, symbol, kind) {
                    matches.push((rel.clone(), disk_path.clone(), sym));
                }
            }
        }
        if index_dirty {
            let mut idx = self.0.symbol_index.lock().expect("符号索引锁未中毒");
            idx.flush_if_dirty();
        }
        Ok(())
    }
}

fn symbol_short_name(name: &str) -> &str {
    let tail = name.rsplit("::").next().unwrap_or(name);
    tail.rsplit('.').next().unwrap_or(tail)
}

fn matches_symbol(sym: &symbols::Symbol, query: &str, kind: Option<&str>) -> bool {
    if let Some(k) = kind
        && !symbols::kind_matches(sym.kind, k)
    {
        return false;
    }
    if sym.name == query {
        return true;
    }
    if !query.contains("::") && !query.contains('.') {
        return symbol_short_name(&sym.name) == query;
    }
    false
}

fn floor_char_boundary(s: &str, mut index: usize) -> usize {
    if index >= s.len() {
        return s.len();
    }
    while index > 0 && !s.is_char_boundary(index) {
        index -= 1;
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use ziyuan_core::{Capability, Seal};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ziyuan-read-symbol-{name}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn read_symbol_extracts_body_with_context_and_staged_overlay() {
        let root = temp_dir("basic");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("src/lib.rs"),
            "// 重要文档注释\npub fn compute(x: i32) -> i32 {\n    x + 1\n}\n\npub struct Boxed {\n    pub v: i32,\n}\n",
        )
        .unwrap();
        let seal = Seal {
            capabilities: BTreeSet::from([Capability::ReadFile, Capability::WriteFile]),
            scope: vec![".".into()],
            mcp: BTreeSet::new(),
        };
        let sealed =
            super::super::sealed_tools_with_presets(&root, &seal, None, BTreeMap::new()).unwrap();
        let tool = sealed
            .tools
            .iter()
            .find(|t| t.spec().name == "read_symbol")
            .expect("read_symbol 随 ReadFile 授予");
        assert!(tool.is_read_only());

        let out = tool
            .execute(r#"{"symbol":"compute","path":"src/lib.rs","context_before":1}"#)
            .unwrap();
        assert!(out.contains("src/lib.rs:1-4 [fn] compute"), "{out}");
        assert!(out.contains("1: // 重要文档注释"), "{out}");
        assert!(out.contains("3:     x + 1"), "{out}");

        // 暂存修改后优先读暂存内容。
        let replace = sealed
            .tools
            .iter()
            .find(|t| t.spec().name == "replace_text")
            .unwrap();
        replace
            .execute(r#"{"path":"src/lib.rs","old":"x + 1","new":"x * 42"}"#)
            .unwrap();
        let staged_out = tool.execute(r#"{"symbol":"compute"}"#).unwrap();
        assert!(staged_out.contains("x * 42"), "{staged_out}");

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn read_symbol_lists_candidates_when_more_than_three_matches() {
        let root = temp_dir("ambiguous");
        fs::create_dir_all(root.join("src")).unwrap();
        for i in 1..=4 {
            fs::write(
                root.join(format!("src/m{i}.rs")),
                format!("pub fn helper() -> usize {{ {i} }}\n"),
            )
            .unwrap();
        }
        let seal = Seal {
            capabilities: BTreeSet::from([Capability::ReadFile]),
            scope: vec![".".into()],
            mcp: BTreeSet::new(),
        };
        let sealed = super::super::sealed_tools(&root, &seal, None).unwrap();
        let tool = sealed
            .tools
            .iter()
            .find(|t| t.spec().name == "read_symbol")
            .unwrap();
        let out = tool.execute(r#"{"symbol":"helper"}"#).unwrap();
        assert!(out.contains("匹配到 4 处定义"), "{out}");
        assert!(
            out.contains("src/m1.rs") && out.contains("src/m4.rs"),
            "{out}"
        );

        let narrowed = tool
            .execute(r#"{"symbol":"helper","path":"src/m3.rs"}"#)
            .unwrap();
        assert!(
            narrowed.contains("pub fn helper() -> usize { 3 }"),
            "{narrowed}"
        );

        let _ = fs::remove_dir_all(root);
    }
}
