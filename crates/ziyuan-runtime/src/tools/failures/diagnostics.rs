//! 编译与静态检查诊断提取：
//! `rustc`/`cargo`、`tsc`、`mypy`/`pyright`、`golangci-lint`、`go build`/`go vet`、`ruff`/`flake8`、`eslint` 与 `biome`。

use super::{MAX_FAILURES, push_excerpt_line};

fn format_diagnostics(items: &[(String, Option<String>)]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut out = String::from("〔编译诊断〕\n");
    let shown = items.len().min(MAX_FAILURES);
    for (header, detail) in items.iter().take(shown) {
        out.push_str(&format!("- {header}\n"));
        if let Some(detail) = detail {
            for line in detail.lines() {
                out.push_str(&format!("  {line}\n"));
            }
        }
    }
    if items.len() > shown {
        out.push_str(&format!("（其余 {} 条诊断未列出）\n", items.len() - shown));
    }
    Some(out)
}

pub(super) fn compiler_diagnostic_note(log: &str) -> Option<String> {
    rustc_diagnostic_note(log)
        .or_else(|| tsc_diagnostic_note(log))
        .or_else(|| mypy_diagnostic_note(log))
        .or_else(|| golangci_lint_diagnostic_note(log))
        .or_else(|| go_compiler_diagnostic_note(log))
        .or_else(|| ruff_flake8_diagnostic_note(log))
        .or_else(|| biome_diagnostic_note(log))
        .or_else(|| eslint_diagnostic_note(log))
}

/// 解析 `rustc` / `cargo check` / `cargo clippy` 诊断块：
/// 必须带 `--> <文件>:<行>:<列>` 定位，不把末尾的 `error: could not compile` 汇总当成诊断。
fn rustc_diagnostic_note(log: &str) -> Option<String> {
    let lines: Vec<&str> = log.lines().collect();
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim_end();
        let is_err = (line.starts_with("error[") || line.starts_with("error:"))
            && !line.starts_with("error: could not compile")
            && !line.starts_with("error: aborting due to")
            && !line.starts_with("error: test failed");
        if !is_err {
            i += 1;
            continue;
        }
        let mut loc: Option<&str> = None;
        let mut excerpt = String::new();
        let mut excerpt_lines = 0usize;
        let mut j = i + 1;
        while j < lines.len() {
            let cur = lines[j].trim_end();
            if cur.is_empty() {
                // 跳过紧跟在诊断头后的单空行；已有定位后再遇空行则块结束。
                if loc.is_some() {
                    break;
                }
                j += 1;
                continue;
            }
            if cur.starts_with("error[")
                || cur.starts_with("error:")
                || cur.starts_with("warning[")
                || cur.starts_with("warning:")
            {
                break;
            }
            let trimmed = cur.trim_start();
            if let Some(after) = trimmed.strip_prefix("--> ") {
                if loc.is_none() {
                    loc = Some(after.trim());
                } else {
                    push_excerpt_line(&mut excerpt, trimmed, &mut excerpt_lines);
                }
            } else if trimmed.starts_with("help:")
                || trimmed.starts_with("note:")
                || trimmed.contains("^^^")
                || trimmed.contains("expected ")
                || trimmed.contains("found ")
            {
                push_excerpt_line(&mut excerpt, trimmed, &mut excerpt_lines);
            }
            j += 1;
        }
        if let Some(loc) = loc {
            let header = format!("{loc}: {line}");
            let detail = (!excerpt.is_empty()).then_some(excerpt);
            items.push((header, detail));
        }
        i = j.max(i + 1);
    }
    format_diagnostics(&items)
}

/// 解析 TypeScript `tsc` 诊断：
/// 支持 `src/app.ts(12,5): error TS2322: ...` 与 `src/app.ts:12:5 - error TS2322: ...`。
fn tsc_diagnostic_note(log: &str) -> Option<String> {
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    for line in log.lines() {
        let trimmed = line.trim();
        let parsed = if let Some((left, right)) = trimmed.split_once("): error TS") {
            let (path, coords) = left.rsplit_once('(').unwrap_or(("", ""));
            if !path.is_empty()
                && coords
                    .split(',')
                    .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            {
                Some(format!("{path}({coords}): error TS{right}"))
            } else {
                None
            }
        } else if let Some((left, right)) = trimmed.split_once(" - error TS") {
            let parts: Vec<&str> = left.rsplitn(3, ':').collect();
            if parts.len() == 3
                && !parts[2].is_empty()
                && parts[0].bytes().all(|b| b.is_ascii_digit())
                && parts[1].bytes().all(|b| b.is_ascii_digit())
            {
                Some(format!("{left}: error TS{right}"))
            } else {
                None
            }
        } else {
            None
        };
        if let Some(header) = parsed {
            items.push((header, None));
        }
    }
    format_diagnostics(&items)
}

/// 解析 Python `mypy` / `pyright` 诊断：
/// 支持 `path.py:12: error: ...`、`path.py:12:5: error: ...` 与 `path.py:12:5 - error: ...`。
fn mypy_diagnostic_note(log: &str) -> Option<String> {
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    for line in log.lines() {
        let trimmed = line.trim();
        let split = trimmed
            .split_once(": error: ")
            .or_else(|| trimmed.split_once(" - error: "));
        let Some((left, msg)) = split else {
            continue;
        };
        // left 形如 `src/app.py:12` 或 `src/app.py:12:5`。
        let parts: Vec<&str> = left.split(':').collect();
        let valid_loc = match parts.as_slice() {
            [path, ln] => {
                !path.is_empty() && !ln.is_empty() && ln.bytes().all(|b| b.is_ascii_digit())
            }
            [path, ln, col] => {
                !path.is_empty()
                    && !ln.is_empty()
                    && !col.is_empty()
                    && ln.bytes().all(|b| b.is_ascii_digit())
                    && col.bytes().all(|b| b.is_ascii_digit())
            }
            _ => false,
        };
        if valid_loc && !msg.trim().is_empty() {
            items.push((format!("{left}: error: {}", msg.trim()), None));
        }
    }
    format_diagnostics(&items)
}

fn parse_go_file_loc(left: &str) -> bool {
    let Some((before_last, last)) = left.rsplit_once(':') else {
        return false;
    };
    if last.is_empty() || !last.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let path = match before_last.rsplit_once(':') {
        Some((p, ln)) if !ln.is_empty() && ln.bytes().all(|b| b.is_ascii_digit()) => p,
        _ => before_last,
    };
    path.ends_with(".go") && path.len() > 3 && !path.bytes().any(|b| b.is_ascii_whitespace())
}

fn is_golangci_linter_tag(msg: &str) -> bool {
    let Some(open) = msg.rfind(" (") else {
        return false;
    };
    let Some(tag) = msg[open + 2..].strip_suffix(')') else {
        return false;
    };
    !tag.is_empty()
        && tag.len() <= 32
        && tag
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// 解析 `golangci-lint run` 输出：
/// 匹配 `pkg/srv.go:42:12: Error return value ... (errcheck)`，并忽略 `level=warning` 日志与源码指示行。
fn golangci_lint_diagnostic_note(log: &str) -> Option<String> {
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    for raw in log.lines() {
        let line = raw.trim_end();
        if line.is_empty()
            || line.starts_with(' ')
            || line.starts_with('\t')
            || line.starts_with("level=")
        {
            continue;
        }
        let Some((left, msg)) = line.split_once(": ") else {
            continue;
        };
        let msg = msg.trim();
        if parse_go_file_loc(left) && is_golangci_linter_tag(msg) {
            items.push((format!("{left}: {msg}"), None));
        }
    }
    format_diagnostics(&items)
}

/// 解析 `go build` / `go vet` 诊断：
/// 支持 `./pkg/foo.go:12:5: undefined: bar`、`main.go:8: syntax error: ...`；跳过 `# <pkg>` 头与缩进堆栈行。
fn go_compiler_diagnostic_note(log: &str) -> Option<String> {
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    for raw in log.lines() {
        let line = raw.trim_end();
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with(' ')
            || line.starts_with('\t')
        {
            continue;
        }
        let Some((left, msg)) = line.split_once(": ") else {
            continue;
        };
        let msg = msg.trim();
        if !msg.is_empty() && parse_go_file_loc(left) {
            items.push((format!("{left}: {msg}"), None));
        }
    }
    format_diagnostics(&items)
}

fn is_python_lint_code(token: &str) -> bool {
    let bytes = token.as_bytes();
    if !(4..=8).contains(&bytes.len()) {
        return false;
    }
    let letters = bytes.iter().take_while(|b| b.is_ascii_uppercase()).count();
    let digits = bytes.len() - letters;
    (1..=4).contains(&letters)
        && (3..=4).contains(&digits)
        && bytes[letters..].iter().all(|b| b.is_ascii_digit())
}

fn is_python_file_loc(left: &str) -> bool {
    let Some((before_col, col)) = left.rsplit_once(':') else {
        return false;
    };
    let Some((path, ln)) = before_col.rsplit_once(':') else {
        return false;
    };
    !path.is_empty()
        && !path.bytes().any(|b| b.is_ascii_whitespace())
        && (path.ends_with(".py") || path.ends_with(".pyi"))
        && !ln.is_empty()
        && ln.bytes().all(|b| b.is_ascii_digit())
        && !col.is_empty()
        && col.bytes().all(|b| b.is_ascii_digit())
}

/// 解析 Python `ruff check` 与 `flake8` 诊断：
/// 支持 concise／flake8 单行格式（`src/app.py:12:5: F401 ...`）以及 ruff 默认块格式（`F401 ...` + `--> src/app.py:12:5`）。
fn ruff_flake8_diagnostic_note(log: &str) -> Option<String> {
    let lines: Vec<&str> = log.lines().collect();
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some((left, rest)) = trimmed.split_once(": ")
            && is_python_file_loc(left)
        {
            let rest = rest.trim();
            let first_tok = rest.split_whitespace().next().unwrap_or("");
            if is_python_lint_code(first_tok) {
                items.push((format!("{left}: {rest}"), None));
                i += 1;
                continue;
            }
        }
        // ruff 默认多行格式：`<CODE> ...` 后跟 ` --> path.py:line:col`。
        let first_tok = trimmed.split_whitespace().next().unwrap_or("");
        if is_python_lint_code(first_tok)
            && !trimmed.starts_with("-->")
            && let Some(next_line) = lines.get(i + 1)
            && let Some(loc) = next_line.trim().strip_prefix("--> ")
            && is_python_file_loc(loc.trim())
        {
            items.push((format!("{}: {trimmed}", loc.trim()), None));
            i += 2;
            continue;
        }
        i += 1;
    }
    format_diagnostics(&items)
}

fn is_biome_loc_header(line: &str) -> Option<(&str, &str)> {
    // 形如 `src/app.ts:12:5 lint/style/noVar ━━━━━━` 或 `src/app.ts:12:5 format ━━━`
    let (loc, rest) = line.split_once(' ')?;
    let (before_col, col) = loc.rsplit_once(':')?;
    let (path, ln) = before_col.rsplit_once(':')?;
    if path.is_empty()
        || path.bytes().any(|b| b.is_ascii_whitespace())
        || ln.is_empty()
        || !ln.bytes().all(|b| b.is_ascii_digit())
        || col.is_empty()
        || !col.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let rest = rest.trim_start();
    let rule = rest.split_whitespace().next()?;
    let is_rule = rule.starts_with("lint/")
        || rule == "format"
        || rule == "parse"
        || rule == "organizeImports"
        || rule.starts_with("assist/");
    if !is_rule {
        return None;
    }
    // 要求同一行带有 Biome 分隔符 `━` 或 `=` 或下一块标志，避免误伤普通日志
    if !rest.contains('━') && !rest.contains("===") {
        return None;
    }
    Some((loc, rule))
}

/// 解析 Biome (`biome check` / `biome lint` / `biome ci`) 诊断块：
/// 提取 `<path>:<line>:<col> <rule>` 头行与首条 `×`/`✖`/`!` 说明行。
fn biome_diagnostic_note(log: &str) -> Option<String> {
    let lines: Vec<&str> = log.lines().collect();
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some((loc, rule)) = is_biome_loc_header(trimmed) {
            let mut excerpt = String::new();
            let mut count = 0usize;
            let mut j = i + 1;
            while j < lines.len() {
                let cur = lines[j].trim();
                if is_biome_loc_header(cur).is_some()
                    || cur.starts_with("Checked ")
                    || cur.starts_with("Found ")
                {
                    break;
                }
                if let Some(msg) = cur
                    .strip_prefix("× ")
                    .or_else(|| cur.strip_prefix("✖ "))
                    .or_else(|| cur.strip_prefix("! "))
                {
                    let _ = push_excerpt_line(&mut excerpt, msg.trim(), &mut count);
                }
                j += 1;
            }
            let header = format!("{loc}: {rule}");
            items.push((header, (!excerpt.is_empty()).then_some(excerpt)));
            i = j.max(i + 1);
            continue;
        }
        i += 1;
    }
    format_diagnostics(&items)
}

fn is_eslint_file_header(line: &str) -> bool {
    if line.is_empty() || line.starts_with(' ') || line.starts_with('\t') || line.contains("  ") {
        return false;
    }
    const EXTS: &[&str] = &[
        ".js", ".mjs", ".cjs", ".jsx", ".ts", ".mts", ".cts", ".tsx", ".vue", ".svelte",
    ];
    EXTS.iter()
        .any(|ext| line.ends_with(ext) && line.len() > ext.len())
}

/// 解析 ESLint 默认 `stylish` 诊断：文件路径头行后跟随缩进的 `<行>:<列>  error|warning  <说明>  [规则]`。
/// 有 `error` 时优先只收 `error`，无 `error` 时再收 `warning`（适配 `--max-warnings 0`）。
fn eslint_diagnostic_note(log: &str) -> Option<String> {
    let mut errors: Vec<(String, Option<String>)> = Vec::new();
    let mut warnings: Vec<(String, Option<String>)> = Vec::new();
    let mut current_file: Option<&str> = None;

    for raw in log.lines() {
        let trimmed_end = raw.trim_end();
        if trimmed_end.is_empty() {
            current_file = None;
            continue;
        }
        if is_eslint_file_header(trimmed_end) {
            current_file = Some(trimmed_end);
            continue;
        }
        let Some(file) = current_file else {
            continue;
        };
        if !raw.starts_with(' ') && !raw.starts_with('\t') {
            current_file = None;
            continue;
        }
        let trimmed = trimmed_end.trim_start();
        let mut parts = trimmed.split_whitespace();
        let Some(pos) = parts.next() else {
            continue;
        };
        let Some((ln, col)) = pos.split_once(':') else {
            continue;
        };
        if ln.is_empty()
            || col.is_empty()
            || !ln.bytes().all(|b| b.is_ascii_digit())
            || !col.bytes().all(|b| b.is_ascii_digit())
        {
            continue;
        }
        let Some(severity) = parts.next() else {
            continue;
        };
        if severity != "error" && severity != "warning" {
            continue;
        }
        let detail: Vec<&str> = parts.collect();
        if detail.is_empty() {
            continue;
        }
        let header = format!("{file}:{ln}:{col}: {severity}: {}", detail.join(" "));
        if severity == "error" {
            errors.push((header, None));
        } else {
            warnings.push((header, None));
        }
    }
    if !errors.is_empty() {
        format_diagnostics(&errors)
    } else {
        format_diagnostics(&warnings)
    }
}
