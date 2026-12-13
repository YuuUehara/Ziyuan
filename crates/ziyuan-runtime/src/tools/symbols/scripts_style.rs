//! SQL、YAML、Shell（Bash/PowerShell）与 CSS/SCSS 轻量符号大纲提取。
//!
//! 仅作纯词法扫描、零外部依赖，复用现有符号类别（`struct`、`fn`、`const`、`var`、`heading`），
//! 与 `.ziyuan/index/symbols-v1.json` 缓存格式完全向后兼容。

use super::{
    BraceLexState, BraceSpanTracker, SpanExpect, Symbol, clip_sig, count_braces, is_ident_cont,
    take_ident,
};

// ---------- SQL ----------

/// 剔除 SQL 行内 `--` 注释、`/* ... */` 块注释与 `'...'` 字符串字面量，供 `find_references` 使用。
pub(super) fn strip_sql_line_with_pad(line: &str, in_block_comment: &mut bool) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    let mut in_quote: Option<u8> = None;

    while i < bytes.len() {
        if *in_block_comment {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                *in_block_comment = false;
                out.push(' ');
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if let Some(q) = in_quote {
            if bytes[i] == q {
                if i + 1 < bytes.len() && bytes[i + 1] == q {
                    i += 2;
                    continue;
                }
                in_quote = None;
                out.push(' ');
            }
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'-' && bytes[i + 1] == b'-' {
            break;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            *in_block_comment = true;
            out.push(' ');
            i += 2;
            continue;
        }
        if bytes[i] == b'\'' {
            in_quote = Some(b'\'');
            out.push(' ');
            i += 1;
            continue;
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub(super) fn extract_sql(text: &str) -> Vec<Symbol> {
    let mut out: Vec<Symbol> = Vec::new();
    let mut in_block_comment = false;
    let mut open_stmt: Option<usize> = None;
    let mut paren_depth = 0isize;

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let code = strip_sql_line_with_pad(raw, &mut in_block_comment);
        let trimmed = code.trim();

        if let Some(sym_idx) = open_stmt {
            for b in trimmed.bytes() {
                match b {
                    b'(' => paren_depth += 1,
                    b')' => paren_depth = (paren_depth - 1).max(0),
                    b';' if paren_depth == 0 => {
                        out[sym_idx].end_line = line_no;
                        open_stmt = None;
                    }
                    _ => {}
                }
            }
            if open_stmt.is_some() {
                continue;
            }
        }

        if trimmed.is_empty() {
            continue;
        }
        if let Some((kind, name)) = parse_sql_create(trimmed) {
            let sym_idx = out.len();
            out.push(Symbol {
                line: line_no,
                end_line: line_no,
                kind,
                name,
                parent: None,
                signature: clip_sig(raw.trim()),
                depth: 0,
            });
            paren_depth = 0;
            let mut closed_here = false;
            for b in trimmed.bytes() {
                match b {
                    b'(' => paren_depth += 1,
                    b')' => paren_depth = (paren_depth - 1).max(0),
                    b';' if paren_depth == 0 => {
                        closed_here = true;
                    }
                    _ => {}
                }
            }
            if !closed_here {
                open_stmt = Some(sym_idx);
            }
        }
    }
    out
}

fn parse_sql_create(line: &str) -> Option<(&'static str, String)> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 3 || !tokens[0].eq_ignore_ascii_case("create") {
        return None;
    }
    let mut i = 1;
    // 跳过可选修饰词：`OR REPLACE`、`TEMP`、`TEMPORARY`、`MATERIALIZED`、`UNIQUE`、`GLOBAL`、`LOCAL`。
    while i < tokens.len() {
        let up = tokens[i].to_ascii_uppercase();
        match up.as_str() {
            "OR" if tokens
                .get(i + 1)
                .is_some_and(|t| t.eq_ignore_ascii_case("replace")) =>
            {
                i += 2;
            }
            "TEMP" | "TEMPORARY" | "MATERIALIZED" | "UNIQUE" | "GLOBAL" | "LOCAL" => {
                i += 1;
            }
            _ => break,
        }
    }
    let obj_kw = tokens.get(i)?.to_ascii_uppercase();
    let kind = match obj_kw.as_str() {
        "TABLE" | "VIEW" => "struct",
        "FUNCTION" | "PROCEDURE" | "TRIGGER" => "fn",
        "INDEX" => "const",
        _ => return None,
    };
    i += 1;
    // 跳过可选 `CONCURRENTLY` 或 `IF NOT EXISTS`。
    if tokens
        .get(i)
        .is_some_and(|t| t.eq_ignore_ascii_case("concurrently"))
    {
        i += 1;
    }
    if tokens.get(i).is_some_and(|t| t.eq_ignore_ascii_case("if"))
        && tokens
            .get(i + 1)
            .is_some_and(|t| t.eq_ignore_ascii_case("not"))
        && tokens
            .get(i + 2)
            .is_some_and(|t| t.eq_ignore_ascii_case("exists"))
    {
        i += 3;
    }
    let raw_name = *tokens.get(i)?;
    let name = raw_name
        .split('(')
        .next()
        .unwrap_or(raw_name)
        .trim_end_matches(';')
        .trim_matches(|c| matches!(c, '"' | '`' | '[' | ']'));
    if name.is_empty() {
        return None;
    }
    Some((kind, name.to_owned()))
}

// ---------- YAML ----------

pub(super) fn extract_yaml(text: &str) -> Vec<Symbol> {
    let mut out: Vec<Symbol> = Vec::new();
    let mut stack: Vec<(usize, usize, String)> = Vec::new(); // (indent, sym_idx, key)
    let mut block_scalar_indent: Option<usize> = None;
    let mut last_content_line = 0usize;

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "---" || trimmed == "..." {
            continue;
        }
        let indent = raw.bytes().take_while(|&b| b == b' ').count();

        if let Some(scalar_indent) = block_scalar_indent {
            if indent > scalar_indent {
                last_content_line = line_no;
                continue;
            }
            block_scalar_indent = None;
        }

        // 关闭缩进不大于当前行的外层节。
        while let Some(&(top_indent, sym_idx, _)) = stack.last() {
            if indent <= top_indent {
                if last_content_line >= out[sym_idx].line {
                    out[sym_idx].end_line = last_content_line;
                }
                stack.pop();
            } else {
                break;
            }
        }
        last_content_line = line_no;

        // 忽略列表项（`- ...`），只提取结构化映射节键（顶层与二级）。
        if trimmed.starts_with("- ") || trimmed == "-" {
            if trimmed.ends_with('|')
                || trimmed.ends_with("|-")
                || trimmed.ends_with(">")
                || trimmed.ends_with(">-")
            {
                block_scalar_indent = Some(indent);
            }
            continue;
        }

        let Some((key, val_part)) = parse_yaml_key(trimmed) else {
            continue;
        };
        let val_trimmed = strip_yaml_inline_comment(val_part).trim();
        let is_block_scalar = matches!(val_trimmed, "|" | "|-" | "|+" | ">" | ">-" | ">+");

        // 仅收录顶层键（depth 0）与二级嵌套节（depth 1，且为对象/块键或容器父节点下成员）。
        let depth = stack.len();
        if depth <= 1 {
            let parent = stack.last().map(|(_, _, k)| k.clone());
            let sym_idx = out.len();
            out.push(Symbol {
                line: line_no,
                end_line: line_no,
                kind: "heading",
                name: key.clone(),
                parent,
                signature: clip_sig(trimmed),
                depth,
            });
            if val_trimmed.is_empty() || is_block_scalar {
                stack.push((indent, sym_idx, key));
            }
        }
        if is_block_scalar {
            block_scalar_indent = Some(indent);
        }
    }

    while let Some((_, sym_idx, _)) = stack.pop() {
        if last_content_line >= out[sym_idx].line {
            out[sym_idx].end_line = last_content_line;
        }
    }
    out
}

fn parse_yaml_key(trimmed: &str) -> Option<(String, &str)> {
    let colon = trimmed.find(':')?;
    let after = &trimmed[colon + 1..];
    // YAML 映射冒号后必须是行尾或空白（防止 URL `https://` 误识别）。
    if !after.is_empty() && !after.starts_with([' ', '\t']) {
        return None;
    }
    let key = trimmed[..colon]
        .trim()
        .trim_matches(|c| matches!(c, '"' | '\''));
    if key.is_empty() || key.len() > 80 || key.contains(['{', '}', '[', ']']) {
        return None;
    }
    Some((key.to_owned(), after))
}

fn strip_yaml_inline_comment(s: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = s.as_bytes();
    for i in 0..bytes.len() {
        match bytes[i] {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b'#' if !in_single && !in_double && (i == 0 || bytes[i - 1].is_ascii_whitespace()) => {
                return &s[..i];
            }
            _ => {}
        }
    }
    s
}

// ---------- Shell (Bash / POSIX sh / PowerShell) ----------

pub(super) fn extract_shell(text: &str) -> Vec<Symbol> {
    let mut out: Vec<Symbol> = Vec::new();
    let mut depth = 0usize;
    let mut spans = BraceSpanTracker::default();

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let code = strip_shell_comment(raw);
        let trimmed = code.trim();
        let entry_depth = depth;

        if entry_depth == 0 && !trimmed.is_empty() {
            if let Some(name) = parse_shell_function(trimmed) {
                let sym_idx = out.len();
                out.push(Symbol {
                    line: line_no,
                    end_line: line_no,
                    kind: "fn",
                    name,
                    parent: None,
                    signature: clip_sig(raw.trim()),
                    depth: 0,
                });
                spans.register(sym_idx, entry_depth, SpanExpect::BlockOrSemi);
            } else if let Some(var_name) = parse_shell_exported_var(trimmed) {
                out.push(Symbol {
                    line: line_no,
                    end_line: line_no,
                    kind: "var",
                    name: var_name,
                    parent: None,
                    signature: clip_sig(raw.trim()),
                    depth: 0,
                });
            }
        }

        depth = spans.advance(&mut out, trimmed, entry_depth, line_no);
    }
    out
}

fn strip_shell_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    let bytes = line.as_bytes();
    for i in 0..bytes.len() {
        if escape {
            escape = false;
            continue;
        }
        match bytes[i] {
            b'\\' if !in_single => escape = true,
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b'#' if !in_single && !in_double && (i == 0 || bytes[i - 1].is_ascii_whitespace()) => {
                return &line[..i];
            }
            _ => {}
        }
    }
    line
}

fn parse_shell_function(trimmed: &str) -> Option<String> {
    let lower = trimmed.to_ascii_lowercase();
    // Bash `function foo` / `function foo()` 或 PowerShell `function Verb-Noun` / `filter Name`。
    for kw in ["function ", "filter "] {
        if lower.starts_with(kw) {
            let rest = trimmed[kw.len()..].trim_start();
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':'))
                .collect();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    // POSIX `foo() {`
    if let Some((name, after)) = take_ident(trimmed) {
        let after = after.trim_start();
        if after.starts_with("()") {
            return Some(name.to_owned());
        }
    }
    None
}

fn parse_shell_exported_var(trimmed: &str) -> Option<String> {
    let rest = trimmed
        .strip_prefix("export ")
        .or_else(|| trimmed.strip_prefix("readonly "))?
        .trim_start();
    let (name, after) = take_ident(rest)?;
    if after.trim_start().starts_with('=') && name.len() >= 2 {
        Some(name.to_owned())
    } else {
        None
    }
}

// ---------- CSS / SCSS ----------

pub(super) fn extract_css(text: &str) -> Vec<Symbol> {
    let mut lex = BraceLexState::default();
    let mut out: Vec<Symbol> = Vec::new();
    let mut depth = 0usize;
    let mut spans = BraceSpanTracker::default();
    let mut scope_stack: Vec<(usize, String)> = Vec::new();

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let code = lex.strip_line(raw, false, false);
        let trimmed = code.trim();
        let (opens, closes) = count_braces(trimmed);
        let entry_depth = depth;

        if !trimmed.is_empty() {
            let parent = scope_stack.last().map(|(_, p)| p.clone());
            let sym_depth = scope_stack.len();

            if let Some(name) = parse_scss_mixin_or_fn(trimmed) {
                let sym_idx = out.len();
                out.push(Symbol {
                    line: line_no,
                    end_line: line_no,
                    kind: "fn",
                    name,
                    parent,
                    signature: clip_sig(raw.trim()),
                    depth: sym_depth,
                });
                spans.register(sym_idx, entry_depth, SpanExpect::BlockOrSemi);
            } else if let Some(at_name) = parse_css_at_rule(trimmed) {
                let sym_idx = out.len();
                out.push(Symbol {
                    line: line_no,
                    end_line: line_no,
                    kind: "heading",
                    name: at_name.clone(),
                    parent,
                    signature: clip_sig(raw.trim()),
                    depth: sym_depth,
                });
                spans.register(sym_idx, entry_depth, SpanExpect::BlockOrSemi);
                if opens > closes {
                    scope_stack.push((entry_depth, at_name));
                }
            } else if let Some(var_name) = parse_css_custom_prop(trimmed) {
                out.push(Symbol {
                    line: line_no,
                    end_line: line_no,
                    kind: "var",
                    name: var_name,
                    parent,
                    signature: clip_sig(raw.trim()),
                    depth: sym_depth,
                });
            } else if entry_depth == 0
                && opens > 0
                && let Some(sel) = parse_css_selector(trimmed)
            {
                let sym_idx = out.len();
                out.push(Symbol {
                    line: line_no,
                    end_line: line_no,
                    kind: "heading",
                    name: sel.clone(),
                    parent: None,
                    signature: clip_sig(raw.trim()),
                    depth: 0,
                });
                spans.register(sym_idx, entry_depth, SpanExpect::BlockOrSemi);
                if opens > closes {
                    scope_stack.push((entry_depth, sel));
                }
            }
        }

        let after_depth = spans.advance(&mut out, trimmed, entry_depth, line_no);
        while let Some(&(open_depth, _)) = scope_stack.last() {
            if after_depth <= open_depth {
                scope_stack.pop();
            } else {
                break;
            }
        }
        depth = after_depth;
    }
    out
}

fn parse_scss_mixin_or_fn(trimmed: &str) -> Option<String> {
    let rest = trimmed
        .strip_prefix("@mixin ")
        .or_else(|| trimmed.strip_prefix("@function "))?
        .trim_start();
    let name: String = rest
        .bytes()
        .take_while(|&b| is_ident_cont(b) || b == b'-')
        .map(|b| b as char)
        .collect();
    (!name.is_empty()).then_some(name)
}

fn parse_css_at_rule(trimmed: &str) -> Option<String> {
    for prefix in ["@media", "@keyframes", "@layer", "@supports", "@container"] {
        if let Some(rest) = trimmed.strip_prefix(prefix)
            && (rest.is_empty() || rest.starts_with([' ', '\t', '(']))
        {
            let head = trimmed.split('{').next().unwrap_or(trimmed).trim();
            return Some(clip_sig(head));
        }
    }
    None
}

fn parse_css_custom_prop(trimmed: &str) -> Option<String> {
    let rest = trimmed.strip_prefix("--")?;
    let colon = rest.find(':')?;
    let name = &rest[..colon];
    if !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Some(format!("--{name}"))
    } else {
        None
    }
}

fn parse_css_selector(trimmed: &str) -> Option<String> {
    let head = trimmed.split('{').next()?.trim();
    if head.is_empty() || head.starts_with('@') || head.contains(';') {
        return None;
    }
    Some(clip_sig(head))
}
