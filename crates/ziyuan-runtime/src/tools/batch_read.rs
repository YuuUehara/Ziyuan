//! 批量只读文件工具 `read_files`：单轮合并读取最多 12 个文件或行窗口，共享 64 KiB 总预算。
//!
//! 随 `Capability::ReadFile` 授予，不新增玉玺能力代码、不新增朝廷事件。
//! 先对全部条目完成参数与玉玺边界预检（越界、禁区、非法参数整批拒绝），再按序读取（暂存优先）。

use std::fs;
use std::sync::Arc;

use serde_json::Value;

use crate::BoxError;
use crate::agent_loop::{Tool, ToolSpec};

use super::{
    MAX_READ_BYTES, Sandbox, StagedEntry, clip_str, object_args, optional_bool, optional_i64,
    read::read_window_bounded, required_string,
};

const MAX_BATCH_FILES: usize = 12;

pub(super) struct ReadFiles(pub(super) Arc<Sandbox>);

struct ReadItem {
    relative: String,
    offset: Option<i64>,
    effective_lines: Option<i64>,
    line_numbers: bool,
}

impl Tool for ReadFiles {
    fn is_read_only(&self) -> bool {
        true
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "read_files".into(),
            description: format!(
                "一次批量读取最多 {MAX_BATCH_FILES} 个授权范围（{}）内的文本文件或行窗口（暂存改动优先于磁盘），整批共享 {MAX_READ_BYTES} 字节上限，减少多次 read_file 往返。每项支持 path、offset、lines、end_line（与 lines 互斥）与 line_numbers；也可在顶层设默认 line_numbers。",
                self.0.scope_label()
            ),
            input_schema_json: format!(
                r#"{{"type":"object","properties":{{"files":{{"type":"array","minItems":1,"maxItems":{MAX_BATCH_FILES},"description":"要读取的文件列表（1 到 {MAX_BATCH_FILES} 项）","items":{{"type":"object","properties":{{"path":{{"type":"string","description":"相对项目根目录的文件路径"}},"offset":{{"type":"integer","description":"可选：从第几行开始读，从 1 起"}},"lines":{{"type":"integer","description":"可选：最多读几行（与 end_line 互斥）"}},"end_line":{{"type":"integer","description":"可选：读到第几行（含，从 1 起，与 lines 互斥）"}},"line_numbers":{{"type":"boolean","description":"可选：覆盖顶层 line_numbers"}}}} ,"required":["path"],"additionalProperties":false}}}},"line_numbers":{{"type":"boolean","description":"可选：为 true 时默认给每项每行附 `行号 | `"}}}} ,"required":["files"],"additionalProperties":false}}"#
            ),
        }
    }

    fn execute(&self, args_json: &str) -> Result<String, BoxError> {
        let args = object_args(args_json, &["files", "line_numbers"])?;
        let default_line_numbers = optional_bool(&args, "line_numbers")?.unwrap_or(false);
        let Some(arr) = args.get("files").and_then(Value::as_array) else {
            return Err("files 必须是非空数组".into());
        };
        if arr.is_empty() || arr.len() > MAX_BATCH_FILES {
            return Err(format!("files 数量须在 1 到 {MAX_BATCH_FILES} 之间").into());
        }

        // 第一阶段：全量参数与安全边界预检（任何越界、禁区或非法参数一律整批失败关闭）。
        let mut items = Vec::with_capacity(arr.len());
        for (idx, raw) in arr.iter().enumerate() {
            let Some(obj) = raw.as_object() else {
                return Err(format!("files[{}] 必须是对象", idx).into());
            };
            for key in obj.keys() {
                if !matches!(
                    key.as_str(),
                    "path" | "offset" | "lines" | "end_line" | "line_numbers"
                ) {
                    return Err(format!("files[{idx}] 含有不支持的参数：{key}").into());
                }
            }
            let relative = required_string(obj, "path")?;
            let offset = optional_i64(obj, "offset")?;
            let lines = optional_i64(obj, "lines")?;
            let end_line = optional_i64(obj, "end_line")?;
            let line_numbers = optional_bool(obj, "line_numbers")?.unwrap_or(default_line_numbers);

            if let Some(o) = offset
                && o < 1
            {
                return Err(format!("files[{idx}]（{relative}）offset 从 1 起").into());
            }
            if let Some(l) = lines
                && l < 1
            {
                return Err(format!("files[{idx}]（{relative}）lines 至少为 1").into());
            }
            if lines.is_some() && end_line.is_some() {
                return Err(
                    format!("files[{idx}]（{relative}）lines 与 end_line 不能同时指定").into(),
                );
            }
            let effective_lines = match end_line {
                None => lines,
                Some(e) if e < 1 => {
                    return Err(format!("files[{idx}]（{relative}）end_line 从 1 起").into());
                }
                Some(e) => {
                    let start = offset.unwrap_or(1);
                    if e < start {
                        return Err(format!(
                            "files[{idx}]（{relative}）end_line ({e}) 不能小于 offset ({start})"
                        )
                        .into());
                    }
                    let span = e
                        .checked_sub(start)
                        .and_then(|d| d.checked_add(1))
                        .ok_or("行号范围过大")?;
                    Some(span)
                }
            };
            // 预检路径：拒绝 `..`、绝对路径、玉玺范围外与禁区（`.ziyuan`/`.git`/`.jj`/`.env*`）。
            self.0.resolve_write(&relative)?;
            items.push(ReadItem {
                relative,
                offset,
                effective_lines,
                line_numbers,
            });
        }

        // 第二阶段：按序在共享预算内读取各条目。
        let total = items.len();
        let mut remaining = MAX_READ_BYTES;
        let mut sections = Vec::with_capacity(total);
        for (idx, item) in items.iter().enumerate() {
            let header = format!("=== [{}/{}] {} ===", idx + 1, total, item.relative);
            if remaining == 0 {
                sections.push(format!(
                    "{header}\n〔已达整批 {MAX_READ_BYTES} 字节上限，请改用 read_file 或缩小行范围单独读取〕"
                ));
                continue;
            }
            let bytes = match self.0.staged_entry(&item.relative) {
                Some(StagedEntry::Deleted) => {
                    sections.push(format!("{header}\n〔读取失败：该文件已被暂存删除〕"));
                    continue;
                }
                Some(StagedEntry::Content(text)) => text.into_bytes(),
                None => match self.0.resolve(&item.relative) {
                    Ok(resolved) => match fs::read(&resolved) {
                        Ok(b) => b,
                        Err(e) => {
                            sections.push(format!("{header}\n〔读取失败：{e}〕"));
                            continue;
                        }
                    },
                    Err(e) => {
                        let msg = e.to_string();
                        if msg.contains("拒绝访问玉玺查阅范围之外的路径") {
                            return Err(e);
                        }
                        sections.push(format!("{header}\n〔读取失败：{msg}〕"));
                        continue;
                    }
                },
            };

            let body =
                if item.offset.is_none() && item.effective_lines.is_none() && !item.line_numbers {
                    let limit = bytes.len().min(remaining);
                    let text = String::from_utf8_lossy(&bytes[..limit]);
                    if bytes.len() > remaining {
                        format!(
                            "{text}\n[已截断：文件共 {} 字节，达批量读取上限]",
                            bytes.len()
                        )
                    } else {
                        text.into_owned()
                    }
                } else {
                    match std::str::from_utf8(&bytes) {
                        Ok(text) => match read_window_bounded(
                            text,
                            item.offset,
                            item.effective_lines,
                            item.line_numbers,
                            remaining,
                        ) {
                            Ok(window) => window,
                            Err(e) => format!("〔读取失败：{e}〕"),
                        },
                        Err(_) => "〔读取失败：不是 UTF-8 文本文件，不能按行读取〕".into(),
                    }
                };
            let clipped = if body.len() > remaining {
                format!(
                    "{}\n[已按整批 {MAX_READ_BYTES} 字节上限截断]",
                    clip_str(&body, remaining)
                )
            } else {
                body
            };
            remaining = remaining.saturating_sub(clipped.len());
            sections.push(format!("{header}\n{clipped}"));
        }

        Ok(sections.join("\n\n"))
    }
}
