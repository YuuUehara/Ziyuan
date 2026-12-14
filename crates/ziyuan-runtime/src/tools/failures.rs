//! 从常见测试框架的输出里抽出失败测试名和断言摘录。
//!
//! 目前识别 `cargo test`、`cargo nextest`、`pytest`、`node --test`、`go test` 与 `jest`/`vitest` 测试失败，
//! 以及 `rustc`/`cargo`、`tsc`、`mypy`/`pyright`、`golangci-lint`、`go build`/`go vet`、`ruff`/`flake8`、`biome`、`eslint` 的结构化编译／静态检查诊断。
//! 认不出时返回 `None`，调用方继续只给出输出末尾，绝不凭空猜测失败原因。

mod diagnostics;
#[cfg(test)]
mod tests;

/// 单次附在测试结果里的失败条数上限。
pub(super) const MAX_FAILURES: usize = 8;
/// 单次附在失败摘录里的建议定向复测过滤词上限。
const MAX_SUGGESTED_FILTERS: usize = 5;
/// 每条断言摘录的字数上限。
const MAX_EXCERPT_CHARS: usize = 400;
/// 每条摘录最多保留的行数。
const MAX_EXCERPT_LINES: usize = 8;

/// 测试命令未通过时的失败名单与断言摘录。不是已知测试框架输出时为 `None`。
#[cfg(test)]
pub(super) fn failure_note(log: &str) -> Option<String> {
    extract_failure_items(log)
        .and_then(|items| format_failures(&items, None))
        .or_else(|| diagnostics::compiler_diagnostic_note(log))
}

/// 在 [`failure_note`] 基础上，若 `base_command` 支持 `run_tests(filter)`，
/// 从失败测试名中抽取经与 `build_filtered_test_command` 同源白名单校验的建议过滤词。
pub(super) fn failure_note_with_filters(log: &str, base_command: &str) -> Option<String> {
    if let Some(items) = extract_failure_items(log) {
        return format_failures(&items, Some(base_command));
    }
    diagnostics::compiler_diagnostic_note(log)
}

fn extract_failure_items(log: &str) -> Option<Vec<(String, Option<String>)>> {
    cargo_nextest_failure_items(log)
        .or_else(|| cargo_failure_items(log))
        .or_else(|| pytest_failure_items(log))
        .or_else(|| node_test_failure_items(log))
        .or_else(|| go_test_failure_items(log))
        .or_else(|| jest_vitest_failure_items(log))
}

/// 从失败测试显示名规范化出一个可供 `run_tests(filter)` 复用的候选词（再经白名单终审）。
fn candidate_filter_from_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // pytest 参数化节点 `tests/test_a.py::test_x[case-1]` 去掉 `[...]`，保留可安全传入的节点名。
    let without_param = match trimmed.split_once('[') {
        Some((head, _)) if !head.is_empty() => head.trim(),
        _ => trimmed,
    };
    // cargo nextest 格式 `<crate::bin> <module::test_fn>`：取末尾测试路径。
    let direct = if without_param.contains(' ') {
        let last = without_param.split_whitespace().last().unwrap_or("");
        if last.contains("::") || last.starts_with("test_") || last.ends_with(".mjs") {
            last
        } else {
            // 自然语言测试标题（如 node --test / jest）：提取最长的 ASCII 标识符（至少 4 字符）。
            without_param
                .split(|c: char| {
                    !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':'))
                })
                .filter(|tok| {
                    tok.len() >= 4
                        && !tok.starts_with('-')
                        && !tok.contains("..")
                        && tok.bytes().any(|b| b.is_ascii_alphabetic())
                })
                .max_by_key(|tok| tok.len())
                .unwrap_or("")
        }
    } else {
        without_param
    };
    let cand = direct.trim_matches(|c: char| matches!(c, '.' | ':' | '/'));
    (!cand.is_empty()).then(|| cand.to_owned())
}

fn suggest_filters(items: &[(String, Option<String>)], base_command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (name, _) in items {
        let Some(cand) = candidate_filter_from_name(name) else {
            continue;
        };
        if super::exec::build_filtered_test_command(base_command, Some(&cand)).is_ok()
            && seen.insert(cand.clone())
        {
            out.push(cand);
            if out.len() >= MAX_SUGGESTED_FILTERS {
                break;
            }
        }
    }
    out
}

fn format_failures(
    items: &[(String, Option<String>)],
    base_command: Option<&str>,
) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut out = String::from("〔失败测试〕\n");
    let shown = items.len().min(MAX_FAILURES);
    for (name, excerpt) in items.iter().take(shown) {
        out.push_str(&format!("- {name}\n"));
        if let Some(excerpt) = excerpt {
            for line in excerpt.lines() {
                out.push_str(&format!("  {line}\n"));
            }
        }
    }
    if items.len() > shown {
        out.push_str(&format!("（其余 {} 个失败未列出）\n", items.len() - shown));
    }
    if let Some(cmd) = base_command {
        let filters = suggest_filters(items, cmd);
        if !filters.is_empty() {
            out.push_str(&format!(
                "〔建议定向复测〕可传 run_tests(filter=\"...\") 快速复测：{}\n",
                filters.join("、")
            ));
        }
    }
    Some(out)
}

pub(super) fn push_excerpt_line(out: &mut String, line: &str, count: &mut usize) -> bool {
    if *count >= MAX_EXCERPT_LINES || out.chars().count() >= MAX_EXCERPT_CHARS {
        return false;
    }
    let trimmed = line.trim_end();
    if trimmed.is_empty() {
        return true;
    }
    if !out.is_empty() {
        out.push('\n');
    }
    let remaining = MAX_EXCERPT_CHARS.saturating_sub(out.chars().count());
    let clipped = match trimmed.char_indices().nth(remaining) {
        Some((at, _)) => &trimmed[..at],
        None => trimmed,
    };
    out.push_str(clipped);
    *count += 1;
    true
}

// ---------- cargo nextest ----------

fn parse_nextest_fail_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("FAIL [")?;
    let (_, after_bracket) = rest.split_once(']')?;
    let test_id = after_bracket.trim();
    if test_id.is_empty() || !test_id.contains(' ') {
        return None;
    }
    Some(test_id.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn cargo_nextest_failure_items(log: &str) -> Option<Vec<(String, Option<String>)>> {
    let has_marker = log.contains("Summary [")
        || log.contains("--- STDERR:")
        || log.contains("--- STDOUT:")
        || log.contains("Nextest run ID")
        || log.contains("Cancelling due to");
    if !has_marker {
        return None;
    }
    let mut names: Vec<String> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for line in log.lines() {
        if let Some(name) = parse_nextest_fail_line(line)
            && seen.insert(name.clone())
        {
            names.push(name);
        }
    }
    if names.is_empty() {
        return None;
    }
    let items: Vec<_> = names
        .into_iter()
        .map(|name| {
            let excerpt = nextest_excerpt_for(log, &name);
            (name, excerpt)
        })
        .collect();
    Some(items)
}

fn nextest_excerpt_for(log: &str, name: &str) -> Option<String> {
    let test_fn = name.split_whitespace().last().unwrap_or(name);
    if let Some(excerpt) = cargo_excerpt_for(log, test_fn) {
        return Some(excerpt);
    }
    // 回退扫描对应 `--- STDERR: ... <name> ---` 区块。
    let lines: Vec<&str> = log.lines().collect();
    let header_idx = lines.iter().position(|line| {
        let t = line.trim();
        t.starts_with("--- STDERR:") && t.contains(test_fn) && t.ends_with("---")
    })?;
    let mut out = String::new();
    let mut count = 0;
    for line in &lines[header_idx + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("---")
            || trimmed.starts_with("note: run with")
            || parse_nextest_fail_line(line).is_some()
        {
            if !out.is_empty() || trimmed.starts_with("---") {
                break;
            }
            continue;
        }
        if !push_excerpt_line(&mut out, trimmed, &mut count) {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

// ---------- cargo test ----------

/// cargo test 未通过时的失败名单与断言摘录。不是这种输出时为 `None`。
fn cargo_failure_items(log: &str) -> Option<Vec<(String, Option<String>)>> {
    if !log.contains("test result: FAILED") {
        return None;
    }
    let names = cargo_failure_names(log);
    if names.is_empty() {
        return None;
    }
    let items: Vec<_> = names
        .into_iter()
        .map(|name| {
            let excerpt = cargo_excerpt_for(log, &name);
            (name, excerpt)
        })
        .collect();
    Some(items)
}

/// 取最后一块「failures:」下面缩进的测试名。前面那块通常是各测试的 stdout，不是名单。
fn cargo_failure_names(log: &str) -> Vec<String> {
    let mut last = Vec::new();
    let mut current = Vec::new();
    let mut in_block = false;
    for line in log.lines() {
        if line.trim() == "failures:" {
            if !current.is_empty() {
                last = std::mem::take(&mut current);
            }
            in_block = true;
            continue;
        }
        if !in_block {
            continue;
        }
        if let Some(rest) = line.strip_prefix("    ") {
            let name = rest.trim();
            if !name.is_empty() {
                current.push(name.to_owned());
            }
            continue;
        }
        if line.trim().is_empty() {
            if !current.is_empty() {
                last = std::mem::take(&mut current);
                in_block = false;
            }
            continue;
        }
        in_block = false;
        current.clear();
    }
    if !current.is_empty() {
        last = current;
    }
    last
}

/// 兼容 Rust 旧版 `thread 'name' panicked at` 与 1.89+ `thread 'name' (12345) panicked at`。
fn find_cargo_panic_start(log: &str, name: &str) -> Option<usize> {
    let prefix = format!("thread '{name}'");
    let mut search_from = 0;
    while let Some(rel) = log[search_from..].find(&prefix) {
        let start = search_from + rel;
        let after = &log[start + prefix.len()..];
        let after_tid = if let Some(rest) = after.strip_prefix(" (") {
            rest.split_once(')').map(|(_, tail)| tail).unwrap_or(after)
        } else {
            after
        };
        if after_tid.starts_with(" panicked at") {
            return Some(start);
        }
        search_from = start + prefix.len();
    }
    None
}

fn cargo_excerpt_for(log: &str, name: &str) -> Option<String> {
    let start = find_cargo_panic_start(log, name)?;
    let mut out = String::new();
    let mut count = 0;
    for (index, line) in log[start..].lines().enumerate() {
        if index > 0
            && (line.trim().is_empty()
                || line.starts_with("note: run with")
                || line.trim() == "failures:")
        {
            break;
        }
        if !push_excerpt_line(&mut out, line, &mut count) {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

// ---------- pytest ----------

fn pytest_failure_items(log: &str) -> Option<Vec<(String, Option<String>)>> {
    // 须见到 pytest 的 summary 或 FAILURES 标头，避免把随意一行 `FAILED foo` 误认作 pytest。
    let has_marker = log.contains("short test summary info")
        || log.contains("= FAILURES =")
        || log.contains("=== FAILURES ===");
    if !has_marker {
        return None;
    }

    let mut items: Vec<(String, Option<String>)> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();

    // 优先读 `short test summary info` 中的 `FAILED <nodeid> - <reason>`。
    if let Some(pos) = log.rfind("short test summary info") {
        for line in log[pos..].lines().skip(1) {
            let trimmed = line.trim();
            if trimmed.starts_with('=') {
                break;
            }
            if let Some(rest) = trimmed
                .strip_prefix("FAILED ")
                .or_else(|| trimmed.strip_prefix("ERROR "))
            {
                let (node, inline_reason) = match rest.split_once(" - ") {
                    Some((n, r)) => (n.trim(), Some(r.trim())),
                    None => (rest.trim(), None),
                };
                if node.is_empty() || !seen.insert(node.to_owned()) {
                    continue;
                }
                let excerpt = pytest_excerpt_for(log, node)
                    .or_else(|| inline_reason.filter(|r| !r.is_empty()).map(str::to_owned));
                items.push((node.to_owned(), excerpt));
            }
        }
    }

    // 若未开 short summary（例如 `-q --tb=short` 且只有 FAILURES 区块），回退扫描 `___ name ___`。
    if items.is_empty()
        && let Some(pos) = log.find("= FAILURES =")
    {
        for line in log[pos..].lines().skip(1) {
            let trimmed = line.trim();
            if trimmed.starts_with('=') && trimmed.contains("failed") {
                break;
            }
            if let Some(name) = parse_pytest_section_header(trimmed)
                && seen.insert(name.to_owned())
            {
                let excerpt = pytest_excerpt_for(log, name);
                items.push((name.to_owned(), excerpt));
            }
        }
    }

    (!items.is_empty()).then_some(items)
}

fn parse_pytest_section_header(trimmed: &str) -> Option<&str> {
    if !trimmed.starts_with("___") || !trimmed.ends_with("___") {
        return None;
    }
    let inner = trimmed.trim_matches('_').trim();
    (!inner.is_empty()).then_some(inner)
}

fn pytest_excerpt_for(log: &str, node: &str) -> Option<String> {
    let short_name = node.rsplit("::").next().unwrap_or(node).replace("::", ".");
    let lines: Vec<&str> = log.lines().collect();
    let header_idx = lines.iter().position(|line| {
        parse_pytest_section_header(line.trim())
            .is_some_and(|h| h == short_name || h == node || h.ends_with(&format!(".{short_name}")))
    })?;
    let mut out = String::new();
    let mut count = 0;
    for line in &lines[header_idx + 1..] {
        let trimmed = line.trim();
        if trimmed.starts_with("___") || trimmed.starts_with("===") {
            break;
        }
        let keep = trimmed.starts_with("E   ")
            || trimmed.starts_with("E\t")
            || trimmed.starts_with('>')
            || (trimmed.contains(".py:") && trimmed.contains(": "));
        if keep && !push_excerpt_line(&mut out, trimmed, &mut count) {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

// ---------- node --test ----------

fn node_test_failure_items(log: &str) -> Option<Vec<(String, Option<String>)>> {
    let is_node_spec = log.contains("✖ failing tests:")
        || log.contains("ℹ fail ")
        || (log.contains("# fail ") && log.contains("TAP version"));
    if !is_node_spec {
        return None;
    }

    let mut items: Vec<(String, Option<String>)> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();

    // Node spec reporter：`✖ failing tests:` 块列出所有失败测试与错误详情。
    if let Some(pos) = log.rfind("✖ failing tests:") {
        let lines: Vec<&str> = log[pos..].lines().skip(1).collect();
        let mut i = 0;
        while i < lines.len() {
            let trimmed = lines[i].trim();
            if let Some(rest) = trimmed.strip_prefix("✖ ") {
                let name = strip_trailing_duration(rest).trim().to_owned();
                i += 1;
                let mut excerpt = String::new();
                let mut count = 0;
                while i < lines.len() {
                    let cur = lines[i].trim();
                    if cur.starts_with("✖ ") || cur.starts_with("test at ") || cur.starts_with("ℹ ")
                    {
                        break;
                    }
                    if !cur.is_empty() && !cur.starts_with("at ") && !cur.starts_with("node:") {
                        let _ = push_excerpt_line(&mut excerpt, cur, &mut count);
                    }
                    i += 1;
                }
                if !name.is_empty() && seen.insert(name.clone()) {
                    items.push((name, (!excerpt.is_empty()).then_some(excerpt)));
                }
                continue;
            }
            i += 1;
        }
    }

    // TAP reporter：`not ok <n> - <name>` 后跟 YAML 块 `--- ... ...`。
    if items.is_empty() {
        let lines: Vec<&str> = log.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            let trimmed = lines[i].trim_start();
            if let Some(rest) = trimmed.strip_prefix("not ok ") {
                let name = rest
                    .split_once(" - ")
                    .map(|(_, n)| n)
                    .unwrap_or(rest)
                    .trim()
                    .to_owned();
                i += 1;
                let mut excerpt = String::new();
                let mut count = 0;
                if i < lines.len() && lines[i].trim() == "---" {
                    i += 1;
                    while i < lines.len() && lines[i].trim() != "..." {
                        let cur = lines[i].trim();
                        if cur.starts_with("error:")
                            || cur.starts_with("expected:")
                            || cur.starts_with("actual:")
                            || cur.starts_with("operator:")
                            || cur.starts_with("code:")
                        {
                            let _ = push_excerpt_line(&mut excerpt, cur, &mut count);
                        }
                        i += 1;
                    }
                }
                if !name.is_empty() && seen.insert(name.clone()) {
                    items.push((name, (!excerpt.is_empty()).then_some(excerpt)));
                }
                continue;
            }
            i += 1;
        }
    }

    (!items.is_empty()).then_some(items)
}

fn strip_trailing_duration(s: &str) -> &str {
    if let Some(open) = s.rfind(" (")
        && s.ends_with(')')
        && (s[open..].contains("ms") || s[open..].contains('s'))
    {
        return &s[..open];
    }
    s
}

// ---------- go test ----------

fn go_test_failure_items(log: &str) -> Option<Vec<(String, Option<String>)>> {
    if !log.contains("--- FAIL: ") {
        return None;
    }
    let lines: Vec<&str> = log.lines().collect();
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim_start();
        if let Some(rest) = trimmed.strip_prefix("--- FAIL: ") {
            let name = rest.split_whitespace().next().unwrap_or("").to_owned();
            i += 1;
            let mut excerpt = String::new();
            let mut count = 0;
            while i < lines.len() {
                let raw = lines[i];
                let t = raw.trim_start();
                if t.starts_with("=== RUN")
                    || t.starts_with("--- ")
                    || t.starts_with("FAIL")
                    || t.starts_with("PASS")
                {
                    break;
                }
                if !t.is_empty() {
                    let _ = push_excerpt_line(&mut excerpt, t, &mut count);
                }
                i += 1;
            }
            if !name.is_empty() && seen.insert(name.clone()) {
                items.push((name, (!excerpt.is_empty()).then_some(excerpt)));
            }
            continue;
        }
        i += 1;
    }
    (!items.is_empty()).then_some(items)
}

// ---------- jest / vitest ----------

fn jest_vitest_failure_items(log: &str) -> Option<Vec<(String, Option<String>)>> {
    let has_jest_vitest =
        log.contains("FAIL ") && (log.contains("● ") || log.contains("AssertionError"));
    if !has_jest_vitest {
        return None;
    }
    let lines: Vec<&str> = log.lines().collect();
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        let name = trimmed
            .strip_prefix("● ")
            .or_else(|| trimmed.strip_prefix("FAIL  "))
            .map(str::trim);
        if let Some(name) = name
            && !name.is_empty()
            && !name.ends_with(".ts")
            && !name.ends_with(".js")
            && !name.ends_with(".tsx")
            && !name.ends_with(".jsx")
        {
            let name = name.to_owned();
            i += 1;
            let mut excerpt = String::new();
            let mut count = 0;
            while i < lines.len() {
                let cur = lines[i].trim();
                if cur.starts_with("● ")
                    || cur.starts_with("FAIL ")
                    || cur.starts_with("Test Suites:")
                    || cur.starts_with("Test Files")
                {
                    break;
                }
                if !cur.is_empty()
                    && !cur.starts_with("at ")
                    && (cur.contains("Expected")
                        || cur.contains("Received")
                        || cur.contains("AssertionError")
                        || cur.starts_with("expect(")
                        || cur.starts_with("Error:")
                        || cur.starts_with('-')
                        || cur.starts_with('+'))
                {
                    let _ = push_excerpt_line(&mut excerpt, cur, &mut count);
                }
                i += 1;
            }
            if seen.insert(name.clone()) {
                items.push((name, (!excerpt.is_empty()).then_some(excerpt)));
            }
            continue;
        }
        i += 1;
    }
    (!items.is_empty()).then_some(items)
}
