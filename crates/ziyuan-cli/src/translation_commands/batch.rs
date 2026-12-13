//! `ziyuan text batch-preview` / `ziyuan text batch-issue` 受控批量推演预览与确认入队。

use crate::note_commands::print_json;
use std::error::Error;
use std::path::Path;
use ziyuan_app::Session;
use ziyuan_app::translation::{BatchKind, BatchRequest};
use ziyuan_storage::EventLog;

const PREVIEW_USAGE: &str = "用法: ziyuan text batch-preview <项目ID> [--kind translate|review] [--chapter <章ID>] [--state <状态码>]... [--limit <N>] [--json]";
const ISSUE_USAGE: &str = "用法: ziyuan text batch-issue <项目ID> --confirm <预览指纹> [--kind translate|review] [--chapter <章ID>] [--state <状态码>]... [--limit <N>] [--json]";

pub(super) fn parse_batch_args(
    is_issue: bool,
    project: &str,
    rest: &[&str],
) -> Result<(String, BatchRequest, Option<String>), Box<dyn Error>> {
    let usage = if is_issue { ISSUE_USAGE } else { PREVIEW_USAGE };
    if project.starts_with("--") || project.trim().is_empty() {
        return Err(usage.into());
    }
    let mut req = BatchRequest::default();
    let mut confirm: Option<String> = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "--kind" => {
                let Some(val) = rest.get(i + 1) else {
                    return Err(usage.into());
                };
                req.kind = Some(BatchKind::parse(val)?);
                i += 2;
            }
            "--chapter" => {
                let Some(val) = rest.get(i + 1) else {
                    return Err(usage.into());
                };
                if val.starts_with("--") || val.trim().is_empty() {
                    return Err(usage.into());
                }
                req.chapter = Some((*val).to_owned());
                i += 2;
            }
            "--state" => {
                let Some(val) = rest.get(i + 1) else {
                    return Err(usage.into());
                };
                if val.starts_with("--") || val.trim().is_empty() {
                    return Err(usage.into());
                }
                req.states.push((*val).to_owned());
                i += 2;
            }
            "--limit" => {
                let Some(val) = rest.get(i + 1) else {
                    return Err(usage.into());
                };
                let parsed: usize = val.parse().map_err(|_| usage)?;
                req.limit = Some(parsed);
                i += 2;
            }
            "--confirm" if is_issue => {
                let Some(val) = rest.get(i + 1) else {
                    return Err(usage.into());
                };
                if val.starts_with("--") || val.trim().is_empty() {
                    return Err(usage.into());
                }
                confirm = Some((*val).to_owned());
                i += 2;
            }
            _ => return Err(usage.into()),
        }
    }
    if is_issue && confirm.is_none() {
        return Err(ISSUE_USAGE.into());
    }
    Ok((project.to_owned(), req, confirm))
}

pub(super) fn run_batch_preview(
    session: &Session<EventLog>,
    root: &Path,
    project: &str,
    req: &BatchRequest,
    json: bool,
) -> Result<(), Box<dyn Error>> {
    let preview = session.preview_translation_batch(root, project, req)?;
    if json {
        print_json(serde_json::to_value(&preview)?)?;
        return Ok(());
    }
    println!(
        "{} 预览：项目 {}（选中 {} / 符合 {} 块{}，预计 {} 件诏令）",
        preview.kind_label,
        preview.project,
        preview.selected_count,
        preview.total_matching,
        if preview.truncated {
            format!("，按上限 {} 截断", preview.limit)
        } else {
            String::new()
        },
        preview.estimated_tasks
    );
    println!(
        "原文总字数：{}；粗略估算：输入约 {} tokens，输出约 {} tokens（非精确账单）",
        preview.total_source_chars, preview.estimated_input_tokens, preview.estimated_output_tokens
    );
    println!("确认指纹：{}", preview.fingerprint);
    if !preview.skipped_by_state.is_empty() {
        let skipped = preview
            .skipped_by_state
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("、");
        println!("已跳过状态：{skipped}");
    }
    for c in &preview.candidates {
        println!(
            "  - {} / {}（{}，{} 段，{} 字，约 {}+{} tokens）",
            c.chapter_id,
            c.block,
            c.state_label,
            c.paragraphs,
            c.source_chars,
            c.estimated_input_tokens,
            c.estimated_output_tokens
        );
    }
    println!("{}", preview.notice);
    if preview.selected_count > 0 {
        println!(
            "确认入队：ziyuan text batch-issue {} --kind {} --confirm {}",
            preview.project,
            preview.kind.code(),
            preview.fingerprint
        );
    }
    Ok(())
}

pub(super) fn run_batch_issue(
    session: &mut Session<EventLog>,
    root: &Path,
    project: &str,
    req: &BatchRequest,
    confirm: &str,
    json: bool,
) -> Result<(), Box<dyn Error>> {
    let outcome = session.issue_translation_batch(root, project, req, confirm)?;
    if json {
        print_json(serde_json::to_value(&outcome)?)?;
        return Ok(());
    }
    println!(
        "{} 已入队：成功 {} 块，失败 {} 块（项目 {}）",
        outcome.kind_label,
        outcome.issued.len(),
        outcome.errors.len(),
        outcome.project
    );
    for (block, tasks) in &outcome.issued {
        let ids = tasks
            .iter()
            .map(|id| format!("#{id}"))
            .collect::<Vec<_>>()
            .join("、");
        println!("  ✓ {block} -> 诏令 {ids}");
    }
    for (block, err) in &outcome.errors {
        println!("  ✗ {block}：{err}");
    }
    if !outcome.issued.is_empty() {
        println!("下一步：ziyuan run 执行；完成后仍须人工核对并 ziyuan apply 准奏。");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_batch_preview_and_issue_flags_strictly() {
        let (p, req, confirm) = parse_batch_args(
            false,
            "proj1",
            &["--kind", "review", "--chapter", "c0001", "--limit", "10"],
        )
        .unwrap();
        assert_eq!(p, "proj1");
        assert_eq!(req.kind, Some(BatchKind::Review));
        assert_eq!(req.chapter.as_deref(), Some("c0001"));
        assert_eq!(req.limit, Some(10));
        assert!(confirm.is_none());

        assert!(parse_batch_args(true, "proj1", &["--kind", "translate"]).is_err());
        let (_, req2, c2) =
            parse_batch_args(true, "proj1", &["--confirm", "0123456789abcdef"]).unwrap();
        assert_eq!(c2.as_deref(), Some("0123456789abcdef"));
        assert_eq!(req2.kind, None);
    }
}
