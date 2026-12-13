//! 离线混合代码检索工具 `rank_code`（BM25 词法＋符号加权＋路径加权）。
//!
//! - 随 `Capability::SearchCode` 授予，不新增玉玺能力代码、不新增朝廷事件；
//! - 零外部依赖、零网络调用，纯离线计算；
//! - 严格遵循玉玺查阅范围、禁区（`.ziyuan`、`.git`、`.jj`、`.env*`）、构建产物跳过与暂存视图覆盖；
//! - 默认尊重仓库根 `.gitignore` 规则（可传 `respect_gitignore: false` 显式关闭，但仍受玉玺与禁区限制）。

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use crate::BoxError;
use crate::agent_loop::{Tool, ToolSpec};

use super::{
    CollectedTextFiles, MAX_SYMBOL_FILE_BYTES, Sandbox, glob, index, object_args, optional_bool,
    optional_i64, optional_string, required_string, symbols,
};

const DEFAULT_RANK_LIMIT: usize = 10;
const MAX_RANK_LIMIT: usize = 30;
const MAX_GITIGNORE_BYTES: u64 = 256 * 1024;
const BM25_K1: f64 = 1.2;
const BM25_B: f64 = 0.75;

pub(super) struct RankCode(pub(super) Arc<Sandbox>);

impl Tool for RankCode {
    fn is_read_only(&self) -> bool {
        true
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "rank_code".into(),
            description: format!(
                "在授权范围（{}）内按「符号定义加权＋路径词加权＋BM25 词法相关性」做离线混合代码检索（支持多关键词、自然语言短语、驼峰/蛇形拆分与中文双字切分；含暂存新建／改动，跳过暂存删除，默认遵守根 `.gitignore`）。适合先快速定位相关文件与核心符号入口，再配合 read_file / read_files / find_references 深读。默认返回前 {DEFAULT_RANK_LIMIT} 项，最多 {MAX_RANK_LIMIT} 项。",
                self.0.scope_label()
            ),
            input_schema_json: format!(
                r#"{{"type":"object","properties":{{"query":{{"type":"string","description":"自然语言短语或多个关键词／标识符，如 `login session token` 或 `profile cleanup retry`"}},"path":{{"type":"string","description":"可选：只查这个相对目录或文件；省略则查整个授权范围"}},"glob":{{"type":"string","description":"可选：路径通配过滤，如 *.rs、crates/**/*.rs"}},"exclude_glob":{{"type":"string","description":"可选：排除匹配该通配符的相对路径，如 **/tests/**、*.md"}},"limit":{{"type":"integer","description":"可选：返回前 K 项（1 到 {MAX_RANK_LIMIT}，默认 {DEFAULT_RANK_LIMIT}）"}},"respect_gitignore":{{"type":"boolean","description":"可选：默认 true，遵守仓库根 `.gitignore`；设为 false 可查被 gitignore 的文件（仍严格受玉玺与禁区限制）"}}}},"required":["query"],"additionalProperties":false}}"#
            ),
        }
    }

    fn execute(&self, args_json: &str) -> Result<String, BoxError> {
        let args = object_args(
            args_json,
            &[
                "query",
                "path",
                "glob",
                "exclude_glob",
                "limit",
                "respect_gitignore",
            ],
        )?;
        let query = required_string(&args, "query")?;
        if query.trim().is_empty() {
            return Err("query 不能为空".into());
        }
        let path = optional_string(&args, "path")?;
        let glob_matcher = match optional_string(&args, "glob")? {
            Some(pat) if !pat.trim().is_empty() => Some(glob::GlobMatcher::compile(&pat)?),
            Some(_) => return Err("glob 不能为空".into()),
            None => None,
        };
        let exclude_matcher = match optional_string(&args, "exclude_glob")? {
            Some(pat) if !pat.trim().is_empty() => Some(glob::GlobMatcher::compile(&pat)?),
            Some(_) => return Err("exclude_glob 不能为空".into()),
            None => None,
        };
        let limit = match optional_i64(&args, "limit")? {
            None => DEFAULT_RANK_LIMIT,
            Some(n) if (1..=MAX_RANK_LIMIT as i64).contains(&n) => n as usize,
            Some(_) => return Err(format!("limit 须在 1 到 {MAX_RANK_LIMIT} 之间").into()),
        };
        let respect_gitignore = optional_bool(&args, "respect_gitignore")?.unwrap_or(true);

        let query_terms = extract_query_groups(&query);
        if query_terms.is_empty() {
            return Ok("无相关匹配".into());
        }
        let raw_query_lower = query.trim().to_ascii_lowercase();
        // 单一不含空白的长复合标识符（如 `SYNTHETIC_IGNORED_RECORD` / `made_up_symbol_997`）拆分后若 ≥ 3 个概念词项，
        // 要求至少命中 2 个不同词项，避免仅靠其中 1 个常见词段（如 `ignored` / `symbol`）产生噪声误报。
        let min_matched_terms =
            if !raw_query_lower.contains(char::is_whitespace) && query_terms.len() >= 3 {
                2
            } else {
                1
            };

        let gitignore = if respect_gitignore {
            GitIgnoreRules::load(&self.0.root)
        } else {
            GitIgnoreRules::default()
        };

        let CollectedTextFiles {
            files,
            staged: staged_snapshot,
            explicit_file,
        } = self.0.collect_text_files(path.as_deref())?;

        let mut docs: Vec<IndexedDoc> = Vec::new();
        let mut index_dirty = false;

        for (relative, disk_path) in files {
            if let Some(g) = &glob_matcher
                && !g.is_match(&relative)
            {
                continue;
            }
            if let Some(ex) = &exclude_matcher
                && ex.is_match(&relative)
            {
                continue;
            }
            if !explicit_file && respect_gitignore && gitignore.is_ignored(&relative) {
                continue;
            }

            let (text, is_staged, stamp) = if let Some(entry) = staged_snapshot.get(&relative) {
                let Some(staged) = entry else {
                    continue;
                };
                (staged.clone(), true, None)
            } else if let Some(disk) = disk_path {
                let Ok(meta) = fs::metadata(&disk) else {
                    continue;
                };
                if meta.len() > MAX_SYMBOL_FILE_BYTES {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&disk) else {
                    continue;
                };
                (text, false, index::FileStamp::from_metadata(&meta))
            } else {
                continue;
            };

            let lang = symbols::Language::from_path(Path::new(&relative));
            let file_symbols = if let Some(lang) = lang {
                if is_staged {
                    symbols::extract(lang, &text)
                } else if let Some(stamp) = stamp {
                    let cached = {
                        let mut idx = self.0.symbol_index.lock().expect("符号索引锁未中毒");
                        idx.get_symbols(&relative, stamp)
                    };
                    if let Some(syms) = cached {
                        syms
                    } else {
                        let syms = symbols::extract(lang, &text);
                        let mut idx = self.0.symbol_index.lock().expect("符号索引锁未中毒");
                        idx.put_symbols(relative.clone(), stamp, &syms);
                        index_dirty = true;
                        syms
                    }
                } else {
                    symbols::extract(lang, &text)
                }
            } else {
                Vec::new()
            };

            let mut tf: HashMap<String, usize> = HashMap::new();
            let mut doc_len = 0usize;
            for tok in tokenize_text(&text) {
                *tf.entry(tok).or_insert(0) += 1;
                doc_len += 1;
            }
            let path_tokens: BTreeSet<String> = tokenize_text(&relative).into_iter().collect();
            let is_code = lang.is_some_and(|l| l != symbols::Language::Markdown);
            docs.push(IndexedDoc {
                relative,
                text,
                tf,
                doc_len,
                path_tokens,
                symbols: file_symbols,
                is_code,
            });
        }

        if index_dirty {
            let mut idx = self.0.symbol_index.lock().expect("符号索引锁未中毒");
            idx.flush_if_dirty();
        }

        if docs.is_empty() {
            return Ok("无相关匹配".into());
        }

        let n_docs = docs.len() as f64;
        let avg_dl = (docs.iter().map(|d| d.doc_len).sum::<usize>() as f64 / n_docs).max(1.0);

        let mut df: Vec<usize> = vec![0; query_terms.len()];
        for (ti, group) in query_terms.iter().enumerate() {
            let mut count = 0usize;
            for doc in &docs {
                if group.matches_map(&doc.tf) || group.matches_set(&doc.path_tokens) {
                    count += 1;
                }
            }
            df[ti] = count;
        }

        let mut scored: Vec<RankedHit> = Vec::new();
        for doc in &docs {
            let mut score = 0.0f64;
            let mut matched_terms = 0usize;
            let dl = doc.doc_len.max(1) as f64;

            for (ti, group) in query_terms.iter().enumerate() {
                let term_df = df[ti] as f64;
                let idf = ((n_docs - term_df + 0.5) / (term_df + 0.5) + 1.0)
                    .ln()
                    .max(0.1);
                let tf = group.tf_in(&doc.tf) as f64;
                let in_path = group.matches_set(&doc.path_tokens);
                if tf > 0.0 || in_path {
                    matched_terms += 1;
                }
                if tf > 0.0 {
                    let denom = tf + BM25_K1 * (1.0 - BM25_B + BM25_B * (dl / avg_dl));
                    score += idf * (tf * (BM25_K1 + 1.0)) / denom;
                }
                if in_path {
                    score += idf * 1.8;
                }
            }

            // 符号定义加权：命中符号短名或限定名的可执行代码文件显著靠前。
            let mut matched_symbols: Vec<(f64, usize, String)> = Vec::new();
            let mut best_sym_boost = 0.0f64;
            for sym in &doc.symbols {
                let sym_lower = sym.name.to_ascii_lowercase();
                let mut sym_score = 0.0f64;
                if sym_lower == raw_query_lower {
                    sym_score += 8.0;
                } else if raw_query_lower.len() >= 3 && sym_lower.contains(&raw_query_lower) {
                    sym_score += 4.0;
                }
                let sym_tokens: BTreeSet<String> = tokenize_text(&sym.name).into_iter().collect();
                let mut sym_term_hits = 0usize;
                for group in &query_terms {
                    if group.matches_set(&sym_tokens) {
                        sym_term_hits += 1;
                        sym_score += 2.6;
                    }
                }
                if sym_score > 0.0 {
                    if sym_term_hits > matched_terms {
                        matched_terms = sym_term_hits;
                    }
                    if sym_score > best_sym_boost {
                        best_sym_boost = sym_score;
                    }
                    matched_symbols.push((
                        sym_score,
                        sym.line,
                        format!("{} {}", sym.kind, sym.name),
                    ));
                }
            }
            if matched_terms < min_matched_terms && best_sym_boost < 4.0 {
                continue;
            }
            score += best_sym_boost;
            // 多词覆盖奖励：同时命中更多不同查询词的文件排在前面。
            if query_terms.len() > 1 && matched_terms > 1 {
                score *= 1.0 + 0.25 * (matched_terms as f64 / query_terms.len() as f64);
            }
            // 可执行代码文件略优先于纯说明文档（例如同名标识符在实现与历史笔记间优先实现）。
            if doc.is_code {
                score *= 1.3;
            }

            matched_symbols.sort_by(|a, b| {
                b.0.total_cmp(&a.0)
                    .then_with(|| a.1.cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            });

            let (anchor_line, snippet) =
                pick_anchor_line(&doc.text, &query_terms, &raw_query_lower, &matched_symbols);
            let sym_tags: Vec<String> = matched_symbols
                .into_iter()
                .take(2)
                .map(|(_, _, label)| label)
                .collect();

            scored.push(RankedHit {
                relative: doc.relative.clone(),
                line: anchor_line,
                score,
                snippet,
                sym_tags,
            });
        }

        if scored.is_empty() {
            return Ok("无相关匹配".into());
        }

        scored.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.relative.cmp(&b.relative))
                .then_with(|| a.line.cmp(&b.line))
        });

        let total = scored.len();
        scored.truncate(limit);
        let mut out = format!(
            "〔共 {total} 个相关文件，显示前 {} 项（按符号＋路径＋BM25 综合排序）〕\n",
            scored.len()
        );
        for (idx, hit) in scored.iter().enumerate() {
            let tag = if hit.sym_tags.is_empty() {
                format!("分 {:.2}", hit.score)
            } else {
                format!("分 {:.2} | 符号 {}", hit.score, hit.sym_tags.join("、"))
            };
            out.push_str(&format!(
                "{}. {}:{} [{}] — {}\n",
                idx + 1,
                hit.relative,
                hit.line,
                tag,
                hit.snippet
            ));
        }
        out.pop();
        Ok(out)
    }
}

struct IndexedDoc {
    relative: String,
    text: String,
    tf: HashMap<String, usize>,
    doc_len: usize,
    path_tokens: BTreeSet<String>,
    symbols: Vec<symbols::Symbol>,
    is_code: bool,
}

struct RankedHit {
    relative: String,
    line: usize,
    score: f64,
    snippet: String,
    sym_tags: Vec<String>,
}

fn pick_anchor_line(
    text: &str,
    query_terms: &[QueryTerm],
    raw_query_lower: &str,
    matched_symbols: &[(f64, usize, String)],
) -> (usize, String) {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return (1, String::new());
    }
    // 优先使用得分最高的命中符号定义行。
    if let Some((_, sym_line, _)) = matched_symbols.first()
        && *sym_line >= 1
        && *sym_line <= lines.len()
    {
        return (*sym_line, clip_snippet(lines[*sym_line - 1].trim()));
    }
    let mut best_line = 1usize;
    let mut best_score = 0.0f64;
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        let mut s = 0.0f64;
        if raw_query_lower.len() >= 2 && lower.contains(raw_query_lower) {
            s += 5.0;
        }
        let line_tokens: BTreeSet<String> = tokenize_text(trimmed).into_iter().collect();
        for group in query_terms {
            if group.matches_set(&line_tokens) {
                s += 1.5;
            }
        }
        if s > best_score {
            best_score = s;
            best_line = idx + 1;
        }
    }
    (best_line, clip_snippet(lines[best_line - 1].trim()))
}

fn clip_snippet(line: &str) -> String {
    match line.char_indices().nth(140) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_owned(),
    }
}

/// 单个查询概念词项（原词与可选轻量词干归为同一组，避免同一词干重复计分或重复计覆盖数）。
#[derive(Debug, PartialEq, Eq)]
struct QueryTerm {
    exact: String,
    stem: Option<String>,
}

impl QueryTerm {
    fn matches_map(&self, tf: &HashMap<String, usize>) -> bool {
        tf.contains_key(&self.exact) || self.stem.as_deref().is_some_and(|s| tf.contains_key(s))
    }

    fn matches_set(&self, set: &BTreeSet<String>) -> bool {
        set.contains(&self.exact) || self.stem.as_deref().is_some_and(|s| set.contains(s))
    }

    fn tf_in(&self, tf: &HashMap<String, usize>) -> usize {
        let exact_tf = tf.get(&self.exact).copied().unwrap_or(0);
        let stem_tf = self
            .stem
            .as_deref()
            .and_then(|s| tf.get(s).copied())
            .unwrap_or(0);
        exact_tf.max(stem_tf)
    }
}

/// 查询分词：按独立概念词项去重并过滤停用词与语法噪声词。
fn extract_query_groups(query: &str) -> Vec<QueryTerm> {
    let raw = tokenize_base_words(query);
    let mut kept = Vec::new();
    let mut seen = BTreeSet::new();
    for word in &raw {
        if !is_stopword(word) {
            let stem = light_ascii_stem(word).filter(|s| s != word);
            let key = stem.clone().unwrap_or_else(|| word.clone());
            if seen.insert(key) {
                kept.push(QueryTerm {
                    exact: word.clone(),
                    stem,
                });
            }
        }
    }
    if kept.is_empty() {
        for word in raw {
            let stem = light_ascii_stem(&word).filter(|s| s != &word);
            let key = stem.clone().unwrap_or_else(|| word.clone());
            if seen.insert(key) {
                kept.push(QueryTerm { exact: word, stem });
            }
        }
    }
    kept
}

fn tokenize_base_words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut ascii_buf = String::new();
    let mut non_ascii_buf = String::new();

    let flush_ascii = |buf: &mut String, out: &mut Vec<String>| {
        if buf.is_empty() {
            return;
        }
        let parts = split_camel_parts(buf);
        for part in parts {
            if part.len() >= 2 {
                out.push(part);
            }
        }
        buf.clear();
    };

    let flush_non_ascii = |buf: &mut String, out: &mut Vec<String>| {
        if buf.is_empty() {
            return;
        }
        let chars: Vec<char> = buf.chars().collect();
        if chars.len() == 1 {
            out.push(chars[0].to_string());
        } else {
            for win in chars.windows(2) {
                let mut g = String::with_capacity(8);
                g.push(win[0]);
                g.push(win[1]);
                out.push(g);
            }
        }
        buf.clear();
    };

    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            flush_non_ascii(&mut non_ascii_buf, &mut out);
            ascii_buf.push(ch);
        } else if ch.is_alphanumeric() {
            flush_ascii(&mut ascii_buf, &mut out);
            for lc in ch.to_lowercase() {
                non_ascii_buf.push(lc);
            }
        } else {
            flush_ascii(&mut ascii_buf, &mut out);
            flush_non_ascii(&mut non_ascii_buf, &mut out);
        }
    }
    flush_ascii(&mut ascii_buf, &mut out);
    flush_non_ascii(&mut non_ascii_buf, &mut out);
    out
}

fn is_stopword(tok: &str) -> bool {
    matches!(
        tok,
        "a" | "an"
            | "the"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "to"
            | "of"
            | "in"
            | "on"
            | "for"
            | "at"
            | "by"
            | "with"
            | "from"
            | "where"
            | "what"
            | "which"
            | "how"
            | "who"
            | "does"
            | "do"
            | "and"
            | "or"
            | "not"
            | "it"
            | "this"
            | "that"
            // 高频编程语言语法关键词（在存在具体标识符时过滤，避免 `pub fn foo` 误命中全部 `pub fn`）
            | "pub"
            | "fn"
            | "func"
            | "function"
            | "def"
            | "let"
            | "var"
            | "const"
            | "static"
            | "return"
            | "use"
            | "mod"
            | "impl"
            | "struct"
            | "enum"
            | "trait"
            | "class"
            | "interface"
            | "import"
            | "export"
            | "async"
            | "await"
            | "public"
            | "private"
            | "protected"
            | "void"
            | "self"
    )
}

/// 面向代码与中英文混合内容的零依赖分词器：
/// - 切分 `snake_case`、`kebab-case` 与 `camelCase` / `PascalCase`；
/// - 对 ≥ 4 字符的纯 ASCII 词补充轻量词干（如 `issued` -> `issue`、`retries` -> `retri`），
///   使自然语言变位词与代码标识符能直接互配；
/// - 对连续非 ASCII（如中文）切分双字 bigram，兼顾文档与中文注释检索。
pub(super) fn tokenize_text(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut ascii_buf = String::new();
    let mut non_ascii_buf = String::new();

    let flush_ascii = |buf: &mut String, out: &mut Vec<String>| {
        if buf.is_empty() {
            return;
        }
        let whole = buf.to_ascii_lowercase();
        let parts = split_camel_parts(buf);
        if parts.len() > 1 {
            if whole.len() >= 2 {
                push_with_stem(&whole, out);
            }
            for part in parts {
                if part.len() >= 2 {
                    push_with_stem(&part, out);
                }
            }
        } else if whole.len() >= 2 {
            push_with_stem(&whole, out);
        }
        buf.clear();
    };

    let flush_non_ascii = |buf: &mut String, out: &mut Vec<String>| {
        if buf.is_empty() {
            return;
        }
        let chars: Vec<char> = buf.chars().collect();
        if chars.len() == 1 {
            out.push(chars[0].to_string());
        } else {
            for win in chars.windows(2) {
                let mut g = String::with_capacity(8);
                g.push(win[0]);
                g.push(win[1]);
                out.push(g);
            }
        }
        buf.clear();
    };

    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            flush_non_ascii(&mut non_ascii_buf, &mut out);
            ascii_buf.push(ch);
        } else if ch.is_alphanumeric() {
            flush_ascii(&mut ascii_buf, &mut out);
            for lc in ch.to_lowercase() {
                non_ascii_buf.push(lc);
            }
        } else {
            flush_ascii(&mut ascii_buf, &mut out);
            flush_non_ascii(&mut non_ascii_buf, &mut out);
        }
    }
    flush_ascii(&mut ascii_buf, &mut out);
    flush_non_ascii(&mut non_ascii_buf, &mut out);
    out
}

fn split_camel_parts(word: &str) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    let mut start = 0usize;
    for i in 1..chars.len() {
        let prev = chars[i - 1];
        let curr = chars[i];
        let next = chars.get(i + 1).copied();
        let boundary = (prev.is_ascii_lowercase() && curr.is_ascii_uppercase())
            || (prev.is_ascii_uppercase()
                && curr.is_ascii_uppercase()
                && next.is_some_and(|n| n.is_ascii_lowercase()))
            || (prev.is_ascii_alphabetic() != curr.is_ascii_alphabetic());
        if boundary {
            parts.push(
                chars[start..i]
                    .iter()
                    .collect::<String>()
                    .to_ascii_lowercase(),
            );
            start = i;
        }
    }
    parts.push(
        chars[start..]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase(),
    );
    parts
}

fn push_with_stem(word: &str, out: &mut Vec<String>) {
    out.push(word.to_owned());
    if let Some(stem) = light_ascii_stem(word)
        && stem != word
    {
        out.push(stem);
    }
}

fn light_ascii_stem(word: &str) -> Option<String> {
    if word.len() < 4 || !word.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    if let Some(base) = word.strip_suffix("ies")
        && base.len() >= 2
    {
        return Some(format!("{base}y"));
    }
    if let Some(base) = word.strip_suffix("ied")
        && base.len() >= 2
    {
        return Some(format!("{base}y"));
    }
    if let Some(base) = word.strip_suffix("ing")
        && base.len() >= 3
    {
        return Some(base.to_owned());
    }
    if let Some(base) = word.strip_suffix("ed")
        && base.len() >= 3
    {
        // `issued` -> `issu`（若直接切 `d` 则 `issue`！优先保留结尾 `e` 的常见词形 `…ued`/`…ated`/`…ized`）。
        if word.ends_with("ued") || word.ends_with("ated") || word.ends_with("ized") {
            return Some(word[..word.len() - 1].to_owned());
        }
        return Some(base.to_owned());
    }
    if let Some(base) = word.strip_suffix("es")
        && base.len() >= 3
    {
        return Some(base.to_owned());
    }
    if let Some(base) = word.strip_suffix('s')
        && base.len() >= 3
        && !word.ends_with("ss")
    {
        return Some(base.to_owned());
    }
    None
}

#[derive(Default)]
struct GitIgnoreRules {
    rules: Vec<GitIgnoreRule>,
}

struct GitIgnoreRule {
    negated: bool,
    dir_only: bool,
    matcher: glob::GlobMatcher,
}

impl GitIgnoreRules {
    fn load(root: &Path) -> Self {
        let path = root.join(".gitignore");
        let Ok(meta) = fs::metadata(&path) else {
            return Self::default();
        };
        if !meta.is_file() || meta.len() > MAX_GITIGNORE_BYTES {
            return Self::default();
        }
        let Ok(content) = fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse(&content)
    }

    fn parse(content: &str) -> Self {
        let mut rules = Vec::new();
        for raw in content.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (negated, rest) = match line.strip_prefix('!') {
                Some(r) => (true, r),
                None => (false, line),
            };
            let (dir_only, rest) = match rest.strip_suffix('/') {
                Some(r) => (true, r),
                None => (false, rest),
            };
            let (anchored, pat) = match rest.strip_prefix('/') {
                Some(r) => (true, r),
                None => (rest.contains('/'), rest),
            };
            if pat.is_empty() {
                continue;
            }
            let compiled = if dir_only {
                let target = if anchored {
                    format!("{pat}/**")
                } else {
                    format!("**/{pat}/**")
                };
                glob::GlobMatcher::compile(&target)
            } else {
                glob::GlobMatcher::compile(pat)
            };
            if let Ok(matcher) = compiled {
                rules.push(GitIgnoreRule {
                    negated,
                    dir_only,
                    matcher,
                });
            }
        }
        Self { rules }
    }

    fn is_ignored(&self, relative: &str) -> bool {
        let mut ignored = false;
        for rule in &self.rules {
            let matched = if rule.dir_only {
                let direct_prefix = format!("{relative}/");
                rule.matcher.is_match(relative) || rule.matcher.is_match(&direct_prefix)
            } else {
                rule.matcher.is_match(relative)
            };
            if matched {
                ignored = !rule.negated;
            }
        }
        ignored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenize_and_stem_align_english_inflections_and_camel_case() {
        let q = extract_query_groups("where is the login credential issued");
        assert!(q.iter().any(|t| t.exact == "login"), "{q:?}");
        assert!(
            q.iter().any(|t| t.stem.as_deref() == Some("issue")),
            "{q:?}"
        );
        assert!(!q.iter().any(|t| t.exact == "where"), "{q:?}");
        let code = tokenize_text("pub fn issueSessionToken() {}");
        assert!(code.contains(&"issue".to_owned()), "{code:?}");
        assert!(code.contains(&"session".to_owned()), "{code:?}");
        assert!(code.contains(&"token".to_owned()), "{code:?}");
    }

    #[test]
    fn gitignore_rules_honor_files_dirs_and_negation() {
        let rules = GitIgnoreRules::parse("# comment\nsrc/ignored.rs\n*.log\n!keep.log\nbuild/\n");
        assert!(rules.is_ignored("src/ignored.rs"));
        assert!(!rules.is_ignored("src/auth.rs"));
        assert!(rules.is_ignored("a/b/debug.log"));
        assert!(!rules.is_ignored("keep.log"));
        assert!(rules.is_ignored("build/out.txt"));
        assert!(rules.is_ignored("sub/build/out.txt"));
    }
}
