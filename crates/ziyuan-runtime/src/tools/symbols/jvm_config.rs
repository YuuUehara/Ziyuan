//! Java、C# 与 TOML 轻量符号大纲提取。
//!
//! 仅作纯词法扫描、零外部依赖，供 `file_outline`、`find_symbols` 与 `symbol_impact` 使用。

use super::{
    BraceLexState, BraceSpanTracker, SpanExpect, Symbol, clip_sig, count_braces,
    has_unclosed_paren, is_ident_cont, skip_generics, strip_word, take_ident,
};

const CONTROL_WORDS: &[&str] = &[
    "if",
    "else",
    "for",
    "foreach",
    "while",
    "switch",
    "catch",
    "finally",
    "try",
    "synchronized",
    "lock",
    "using",
    "fixed",
    "checked",
    "unchecked",
    "return",
    "throw",
    "new",
    "yield",
    "case",
    "default",
    "when",
];

// ---------- Java ----------

const JAVA_MODIFIERS: &[&str] = &[
    "public",
    "private",
    "protected",
    "static",
    "final",
    "abstract",
    "synchronized",
    "native",
    "strictfp",
    "default",
    "sealed",
    "non-sealed",
    "transient",
    "volatile",
];

pub(super) fn extract_java(text: &str) -> Vec<Symbol> {
    extract_jvm_or_dotnet(text, JAVA_MODIFIERS, false)
}

// ---------- C# ----------

const CSHARP_MODIFIERS: &[&str] = &[
    "public",
    "private",
    "protected",
    "internal",
    "static",
    "readonly",
    "sealed",
    "abstract",
    "virtual",
    "override",
    "extern",
    "async",
    "unsafe",
    "partial",
    "new",
    "file",
    "ref",
    "required",
];

pub(super) fn extract_csharp(text: &str) -> Vec<Symbol> {
    extract_jvm_or_dotnet(text, CSHARP_MODIFIERS, true)
}

fn strip_leading_annotations(mut s: &str, is_csharp: bool) -> &str {
    loop {
        s = s.trim_start();
        if is_csharp {
            if let Some(rest) = s.strip_prefix('[')
                && let Some(end) = rest.find(']')
            {
                s = &rest[end + 1..];
                continue;
            }
        } else if let Some(rest) = s.strip_prefix('@') {
            if rest.starts_with("interface")
                && rest.as_bytes().get(9).is_none_or(|b| !is_ident_cont(*b))
            {
                break;
            }
            if let Some((_, after_name)) = take_qualified_ident(rest) {
                let mut next = after_name.trim_start();
                if next.starts_with('(') {
                    let mut depth = 0usize;
                    let mut closed = None;
                    for (idx, b) in next.bytes().enumerate() {
                        match b {
                            b'(' => depth += 1,
                            b')' => {
                                depth = depth.saturating_sub(1);
                                if depth == 0 {
                                    closed = Some(idx);
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    if let Some(end) = closed {
                        next = &next[end + 1..];
                    } else {
                        return "";
                    }
                }
                s = next;
                continue;
            }
        }
        break;
    }
    s.trim_start()
}

fn strip_modifiers<'a>(mut s: &'a str, modifiers: &[&str], is_csharp: bool) -> &'a str {
    loop {
        s = strip_leading_annotations(s, is_csharp);
        let mut matched = false;
        for kw in modifiers {
            if let Some(rest) = strip_word(s, kw) {
                s = rest;
                matched = true;
                break;
            }
        }
        if !matched {
            break;
        }
    }
    s.trim_start()
}

fn take_qualified_ident(s: &str) -> Option<(&str, &str)> {
    let (_, mut rest) = take_ident(s)?;
    let mut end = s.len() - rest.len();
    while let Some(after_dot) = rest.strip_prefix('.') {
        let Some((seg, tail)) = take_ident(after_dot) else {
            break;
        };
        end += 1 + seg.len();
        rest = tail;
    }
    Some((&s[..end], rest))
}

fn extract_jvm_or_dotnet(text: &str, modifiers: &[&str], is_csharp: bool) -> Vec<Symbol> {
    let mut symbols = Vec::new();
    let mut lex = BraceLexState::default();
    let mut spans = BraceSpanTracker::default();
    let mut depth: usize = 0;
    // (容器标签, 进入容器时的花括号深度, 是否为类型容器)
    let mut containers: Vec<(String, usize, bool)> = Vec::new();

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let code = lex.strip_line(raw_line, false, false);
        let trimmed = code.trim();
        let (opens, _) = count_braces(&code);

        let leading_closes = trimmed.bytes().take_while(|&b| b == b'}').count();
        let effective_depth = depth.saturating_sub(leading_closes);
        while containers.last().is_some_and(|c| c.1 >= effective_depth) {
            containers.pop();
        }
        spans.close_leading(&mut symbols, effective_depth, line_no);

        if trimmed.is_empty() {
            depth = spans.advance(&mut symbols, &code, depth, line_no);
            continue;
        }

        let clean = strip_modifiers(trimmed, modifiers, is_csharp);
        let mut added: Option<(usize, SpanExpect)> = None;

        // C# namespace（支持块级与文件级 `namespace Foo.Bar;`）
        if is_csharp
            && let Some(rest) = strip_word(clean, "namespace")
            && let Some((ns_name, tail)) = take_qualified_ident(rest)
        {
            let sym_idx = symbols.len();
            let parent = containers.last().map(|c| c.0.clone());
            let sym_depth = containers.len();
            symbols.push(Symbol {
                line: line_no,
                end_line: line_no,
                kind: "namespace",
                name: ns_name.to_owned(),
                parent,
                signature: clip_sig(trimmed),
                depth: sym_depth,
            });
            let expect = if tail.trim_start().starts_with(';') {
                SpanExpect::SingleLine
            } else {
                if opens > 0 {
                    containers.push((format!("namespace {ns_name}"), effective_depth, false));
                }
                SpanExpect::BlockOrSemi
            };
            added = Some((sym_idx, expect));
        }

        // 类型声明：class / interface / enum / struct / record / @interface
        if added.is_none()
            && let Some((kind, name)) = parse_type_decl(clean, is_csharp)
        {
            let sym_idx = symbols.len();
            let parent = containers.last().map(|c| c.0.clone());
            let sym_depth = containers.len();
            symbols.push(Symbol {
                line: line_no,
                end_line: line_no,
                kind,
                name: name.to_owned(),
                parent,
                signature: clip_sig(trimmed),
                depth: sym_depth,
            });
            if opens > 0 || !trimmed.ends_with(';') {
                containers.push((format!("{kind} {name}"), effective_depth, true));
            }
            added = Some((sym_idx, SpanExpect::BlockOrSemi));
        }

        // 类型成员方法：仅在类型容器内最外一层提取，跳过控制流关键字与字段赋值。
        if added.is_none()
            && let Some((parent_label, container_depth, true)) = containers.last()
            && effective_depth == container_depth + 1
            && let Some(method_name) = parse_member_method(clean)
        {
            let sym_idx = symbols.len();
            let expect = if trimmed.ends_with(';') {
                SpanExpect::SingleLine
            } else {
                SpanExpect::BlockOrSemi
            };
            symbols.push(Symbol {
                line: line_no,
                end_line: line_no,
                kind: "fn",
                name: method_name.to_owned(),
                parent: Some(parent_label.clone()),
                signature: clip_sig(trimmed),
                depth: containers.len(),
            });
            added = Some((sym_idx, expect));
        }

        if let Some((sym_idx, expect)) = added {
            spans.register(sym_idx, effective_depth, expect);
        }
        depth = spans.advance(
            &mut symbols,
            &trimmed[leading_closes..],
            effective_depth,
            line_no,
        );
    }

    symbols
}

fn parse_type_decl(clean: &str, is_csharp: bool) -> Option<(&'static str, &str)> {
    if !is_csharp && let Some(rest) = clean.strip_prefix("@interface") {
        let rest = rest.trim_start();
        if let Some((name, _)) = take_ident(rest) {
            return Some(("interface", name));
        }
    }
    if let Some(rest) = strip_word(clean, "record") {
        // C# 支持 `record class Foo` / `record struct Foo`；Java 为 `record Foo(...)`
        let rest = strip_word(rest, "class")
            .or_else(|| strip_word(rest, "struct"))
            .unwrap_or(rest);
        if let Some((name, _)) = take_ident(rest) {
            return Some(("struct", name));
        }
    }
    let pairs: &[(&str, &'static str)] = if is_csharp {
        &[
            ("class", "class"),
            ("interface", "interface"),
            ("struct", "struct"),
            ("enum", "enum"),
        ]
    } else {
        &[
            ("class", "class"),
            ("interface", "interface"),
            ("enum", "enum"),
        ]
    };
    for &(kw, kind) in pairs {
        if let Some(rest) = strip_word(clean, kw)
            && let Some((name, _)) = take_ident(rest)
        {
            return Some((kind, name));
        }
    }
    None
}

fn parse_member_method(clean: &str) -> Option<&str> {
    if clean.starts_with(['{', '}', ')', '.', ',', ';', '#']) {
        return None;
    }
    // 排除明显赋值/声明语句（`Foo x = bar(...)`）但允许默认参数或表达式体 `=>`
    let before_paren = clean.split('(').next()?;
    if before_paren.len() == clean.len() || before_paren.contains('=') {
        return None;
    }
    // 跳过泛型声明头（如 `<T> T load(...)`）
    let header = skip_generics(before_paren).trim_end();
    if header.is_empty() {
        return None;
    }
    // 取 `(` 之前最后一个标识符（允许紧接 `<T>` 泛型参数，如 `Map<T>(`）
    let header = strip_trailing_generics(header);
    let name_start = header
        .bytes()
        .rposition(|b| !is_ident_cont(b))
        .map_or(0, |idx| idx + 1);
    let name = &header[name_start..];
    if name.is_empty() || CONTROL_WORDS.contains(&name) {
        return None;
    }
    if !name
        .as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
    {
        return None;
    }
    // 若方法头在同一行闭合了 `)`，检查其后是否有合理的续尾（`{`、`;`、`throws`、`where`、`=>`、`:`）或无尾
    let after_first_paren = &clean[before_paren.len()..];
    if !has_unclosed_paren(after_first_paren)
        && let Some(close_idx) = after_first_paren.rfind(')')
    {
        let tail = after_first_paren[close_idx + 1..].trim();
        let valid_tail = tail.is_empty()
            || tail.starts_with('{')
            || tail.starts_with(';')
            || tail.starts_with("=>")
            || tail.starts_with(':')
            || strip_word(tail, "throws").is_some()
            || strip_word(tail, "where").is_some();
        if !valid_tail {
            return None;
        }
    }
    Some(name)
}

fn strip_trailing_generics(s: &str) -> &str {
    let trimmed = s.trim_end();
    if !trimmed.ends_with('>') {
        return trimmed;
    }
    let mut depth = 0usize;
    for (idx, b) in trimmed.bytes().enumerate().rev() {
        match b {
            b'>' => depth += 1,
            b'<' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return trimmed[..idx].trim_end();
                }
            }
            _ => {}
        }
    }
    trimmed
}

// ---------- TOML ----------

pub(super) fn extract_toml(text: &str) -> Vec<Symbol> {
    let mut symbols: Vec<Symbol> = Vec::new();
    let mut open_sections: Vec<(usize, usize, usize)> = Vec::new(); // (sym_idx, depth, last_non_empty_line)
    let mut triple: Option<&'static str> = None;

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let code = super::other_langs::strip_python_line_with_pad(raw_line, &mut triple, false);
        let trimmed = code.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some((name, is_array)) = parse_toml_header(trimmed) {
            let depth = name.matches('.').count();
            while let Some(&(sym_idx, sec_depth, last_line)) = open_sections.last() {
                if sec_depth >= depth {
                    symbols[sym_idx].end_line = last_line;
                    open_sections.pop();
                } else {
                    break;
                }
            }
            let parent = name
                .rsplit_once('.')
                .map(|(prefix, _)| format!("[{prefix}]"));
            let sym_idx = symbols.len();
            let display_sig = if is_array {
                format!("[[{name}]]")
            } else {
                format!("[{name}]")
            };
            symbols.push(Symbol {
                line: line_no,
                end_line: line_no,
                kind: "heading",
                name,
                parent,
                signature: clip_sig(&display_sig),
                depth,
            });
            open_sections.push((sym_idx, depth, line_no));
            continue;
        }

        for &mut (_, _, ref mut last_line) in &mut open_sections {
            *last_line = line_no;
        }
    }

    for (sym_idx, _, last_line) in open_sections {
        symbols[sym_idx].end_line = last_line;
    }
    symbols
}

fn parse_toml_header(trimmed: &str) -> Option<(String, bool)> {
    let (inner, is_array) = if let Some(rest) = trimmed.strip_prefix("[[") {
        let end = rest.strip_suffix("]]")?;
        (end.trim(), true)
    } else {
        let rest = trimmed.strip_prefix('[')?;
        let end = rest.strip_suffix(']')?;
        (end.trim(), false)
    };
    if inner.is_empty() || inner.contains(['[', ']', '=']) {
        return None;
    }
    Some((inner.to_owned(), is_array))
}
