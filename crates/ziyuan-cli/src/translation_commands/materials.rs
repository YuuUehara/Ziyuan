//! 无需朝廷会话的本地译书命令（版本快照、QA、白名单、评论、术语库、记忆与朱批）。
use crate::note_commands::print_json;
use std::error::Error;
use ziyuan_app::translation::Translations;
use ziyuan_storage::{LockScope, Workspace};

use super::{TranslationAction, format_context_diff_header};

/// 处理无须朝廷会话的本地译书子命令；需要朝廷会话的动作原样退回 `Ok(Some(action))`。
pub(super) fn run_offline(
    root: &std::path::Path,
    translations: &Translations,
    action: TranslationAction,
    json: bool,
) -> Result<Option<TranslationAction>, Box<dyn Error>> {
    match action {
        TranslationAction::VersionSave(project, block, label) => {
            let info = translations.snapshot_translation(&project, &block, &label)?;
            if json {
                print_json(
                    serde_json::json!({"project": project, "block": block, "version": info}),
                )?;
            } else {
                println!("已保存快照 {}（{}）。", info.id, info.state.label());
            }
            Ok(None)
        }
        TranslationAction::VersionList(project, block) => {
            let versions = translations.list_translation_versions(&project, &block)?;
            if json {
                print_json(
                    serde_json::json!({"project": project, "block": block, "versions": versions}),
                )?;
            } else if versions.is_empty() {
                println!("尚无快照。");
            } else {
                for info in versions {
                    let label = if info.label.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", info.label)
                    };
                    println!(
                        "{} · {}{} · {} · {}",
                        info.id,
                        info.state.label(),
                        label,
                        info.created_ms,
                        &info.hash[..12.min(info.hash.len())]
                    );
                }
            }
            Ok(None)
        }
        TranslationAction::VersionCompare(project, block, id) => {
            let changes = translations.compare_version(&project, &block, &id, false)?;
            if json {
                print_json(serde_json::json!(changes))?;
            } else if changes.is_empty() {
                println!("现行译稿与此快照一致。");
            } else {
                for change in changes {
                    match change.kind {
                        "markup" => println!("markup {}：译文相同，标记有变", change.paragraph),
                        _ => println!(
                            "{} {}：{:?} -> {:?}",
                            change.kind, change.paragraph, change.old, change.new
                        ),
                    }
                }
            }
            Ok(None)
        }
        TranslationAction::VersionCompareDraft(project, block, id) => {
            let changes = translations.compare_version(&project, &block, &id, true)?;
            if json {
                print_json(serde_json::json!(changes))?;
            } else if changes.is_empty() {
                println!("人工草稿与此快照一致。");
            } else {
                for change in changes {
                    match change.kind {
                        "markup" => println!("markup {}：译文相同，标记有变", change.paragraph),
                        _ => println!(
                            "{} {}：{:?} -> {:?}",
                            change.kind, change.paragraph, change.old, change.new
                        ),
                    }
                }
            }
            Ok(None)
        }
        TranslationAction::VersionPrune {
            project,
            block,
            keep,
            include_manual,
            apply,
        } => {
            let report =
                translations.prune_versions(&project, &block, keep, include_manual, apply)?;
            if json {
                print_json(serde_json::json!(report))?;
            } else if report.candidates.is_empty() {
                println!("没有可清理的快照（每个状态保留最新 {keep} 份）。");
            } else if apply {
                println!(
                    "已删除 {} 份旧快照，保留 {} 份。",
                    report.deleted.len(),
                    report.kept
                );
                for id in &report.deleted {
                    println!("  已删 {id}");
                }
            } else {
                println!(
                    "将删除 {} 份旧快照（预览；加 --yes 才删除）：",
                    report.candidates.len()
                );
                for id in &report.candidates {
                    println!("  {id}");
                }
            }
            Ok(None)
        }
        TranslationAction::Compare(project, block, file) => {
            let old = std::fs::read(&file)?;
            let changes = translations.compare_translation(&project, &block, &old)?;
            if json {
                print_json(serde_json::json!(changes))?;
            } else {
                for change in changes {
                    println!(
                        "{} {}：{:?} -> {:?}",
                        change.kind, change.paragraph, change.old, change.new
                    );
                }
            }
            Ok(None)
        }
        TranslationAction::CommentReply(project, parent, body) => {
            let comment = translations.comment_reply(&project, &parent, &body)?;
            if json {
                print_json(serde_json::json!(comment))?;
            } else {
                println!("已回复评论 {}（父 {}）。", comment.id, parent);
            }
            Ok(None)
        }
        TranslationAction::CommentAssign(project, id, who) => {
            let comment = translations.comment_assign(&project, &id, &who)?;
            if json {
                print_json(serde_json::json!(comment))?;
            } else {
                println!("评论 {} 已指派给 {}。", comment.id, who);
            }
            Ok(None)
        }
        TranslationAction::CommentList(project, block) => {
            let comments = translations.comment_list(&project, block.as_deref())?;
            if json {
                print_json(serde_json::json!(comments))?;
            } else {
                for c in comments {
                    println!(
                        "{}\t{}\t{}\t{}\t{}",
                        c.id,
                        c.block,
                        c.paragraph,
                        if c.resolved { "已解决" } else { "未解决" },
                        c.body
                    );
                }
            }
            Ok(None)
        }
        TranslationAction::CommentAdd(project, block, paragraph, body) => {
            let comment = translations.comment_add(
                &project,
                &block,
                if paragraph == "-" { "" } else { &paragraph },
                &body,
            )?;
            if json {
                print_json(serde_json::json!(comment))?;
            } else {
                println!("已新增评论 {}。", comment.id);
            }
            Ok(None)
        }
        TranslationAction::CommentResolve(project, id, resolved) => {
            let comment = translations.comment_resolve(&project, &id, resolved)?;
            if json {
                print_json(serde_json::json!(comment))?;
            } else {
                println!(
                    "评论 {} 已标记为{}。",
                    comment.id,
                    if resolved { "已解决" } else { "未解决" }
                );
            }
            Ok(None)
        }
        TranslationAction::TbxExport(project, file) => {
            let tbx = translations.export_termbase_tbx(&project)?;
            std::fs::write(&file, tbx.as_bytes())?;
            if json {
                print_json(serde_json::json!({
                    "project": project,
                    "file": file,
                    "bytes": tbx.len(),
                }))?;
            } else {
                println!("已导出 TBX：{}（{} 字节）。", file.display(), tbx.len());
            }
            Ok(None)
        }
        TranslationAction::TbxImport(project, file) => {
            let bytes = std::fs::read(&file)?;
            let receipt = translations.import_termbase_tbx(&project, &bytes)?;
            if json {
                print_json(serde_json::json!(receipt))?;
            } else {
                println!(
                    "已合并 TBX 到本地草稿（未批准）：修订 {}。",
                    receipt.revision
                );
            }
            Ok(None)
        }
        TranslationAction::BundleExport(project, file) => {
            let bundle = translations.export_material_bundle(&project)?;
            let text = serde_json::to_string_pretty(&bundle)?;
            std::fs::write(&file, text.as_bytes())?;
            if json {
                print_json(serde_json::json!({
                    "project": project,
                    "file": file,
                    "bytes": text.len(),
                    "terms": bundle.material.terms.len(),
                    "persons": bundle.material.persons.len(),
                }))?;
            } else {
                println!(
                    "已导出跨卷结构化资料包：{}（术语 {} 条、人物 {} 位，{} 字节；不含译稿与事件簿）。",
                    file.display(),
                    bundle.material.terms.len(),
                    bundle.material.persons.len(),
                    text.len()
                );
            }
            Ok(None)
        }
        TranslationAction::BundleImport(project, file, confirm) => {
            let bytes = std::fs::read(&file)?;
            match confirm {
                None => {
                    let preview = translations.preview_material_bundle(&project, &bytes)?;
                    if json {
                        print_json(serde_json::to_value(&preview)?)?;
                    } else {
                        println!(
                            "资料包导入预览（来源：「{}」 {} → 目标项目 {}）：",
                            preview.source_title, preview.source_language, preview.project
                        );
                        println!(
                            "  术语：共 {} 条（新增 {} · 合并 {} · 未变 {}）",
                            preview.incoming_terms,
                            preview.terms_added,
                            preview.terms_merged,
                            preview.terms_unchanged
                        );
                        println!(
                            "  人物：共 {} 位（新增 {} · 合并 {} · 未变 {}）",
                            preview.incoming_persons,
                            preview.persons_added,
                            preview.persons_merged,
                            preview.persons_unchanged
                        );
                        for w in &preview.warnings {
                            println!("  提示：{w}");
                        }
                        println!("确认指纹：{}", preview.fingerprint);
                        println!(
                            "未写入任何文件；核对无误后加 --confirm {} 合并入本地草稿（不会自动批准上下文）。",
                            preview.fingerprint
                        );
                    }
                }
                Some(fp) => {
                    let imported = translations.import_material_bundle(&project, &bytes, &fp)?;
                    if json {
                        print_json(serde_json::to_value(&imported)?)?;
                    } else {
                        println!(
                            "已将跨卷资料包合并入本地资料草稿（修订 {}，未批准生产上下文）：术语新增 {} 合并 {}，人物新增 {} 合并 {}。",
                            imported.receipt.revision,
                            imported.preview.terms_added,
                            imported.preview.terms_merged,
                            imported.preview.persons_added,
                            imported.preview.persons_merged
                        );
                    }
                }
            }
            Ok(None)
        }
        TranslationAction::TmList(project) => {
            let entries = translations.tm_list(&project)?;
            if json {
                print_json(serde_json::json!(entries))?;
            } else {
                for entry in entries {
                    println!(
                        "{}\t{}\t{}\t采纳 {}",
                        entry.id, entry.source, entry.target, entry.adopted
                    );
                }
            }
            Ok(None)
        }
        TranslationAction::TmAdd(project, source, target) => {
            let entry = translations.tm_add(&project, &source, &target)?;
            if json {
                print_json(serde_json::json!(entry))?;
            } else {
                println!("已新增 {}。", entry.id);
            }
            Ok(None)
        }
        TranslationAction::TmUpdate(project, id, source, target) => {
            let entry = translations.tm_update(&project, &id, &source, &target)?;
            if json {
                print_json(serde_json::json!(entry))?;
            } else {
                println!("已更新 {}。", entry.id);
            }
            Ok(None)
        }
        TranslationAction::TmDelete(project, id) => {
            translations.tm_delete(&project, &id)?;
            if !json {
                println!("已删除 {id}。");
            }
            Ok(None)
        }
        TranslationAction::TmAdopt(project, id) => {
            let entry = translations.tm_adopt(&project, &id)?;
            if json {
                print_json(serde_json::json!(entry))?;
            } else {
                println!("已记录采纳 {}（{} 次）。", entry.id, entry.adopted);
            }
            Ok(None)
        }
        TranslationAction::TmSuggest(project, query, limit) => {
            let root = std::env::current_dir()?;
            let selection = ziyuan_app::memory_provider::selection_from_env(None)?;
            let projects = std::collections::BTreeSet::from([project.clone()]);
            let provider = ziyuan_app::memory_provider::open(&root, &projects, selection)?;
            provider.embed(&[])?;
            let session = ziyuan_app::Session::open(ziyuan_storage::EventLog::new(&root))?;
            let hits = session.memory_search(
                &root,
                &projects,
                &project,
                &query,
                limit,
                provider.as_ref(),
            )?;
            if json {
                let listed: Vec<_> = hits
                    .iter()
                    .map(|hit| {
                        serde_json::json!({
                            "identity": hit.record.identity,
                            "origin": hit.record.origin,
                            "source": hit.record.source,
                            "target": hit.record.target,
                            "selection": {
                                "identity": hit.record.identity,
                                "digests": hit.record.digests,
                                "origin": hit.record.origin,
                            },
                            "score": hit.score,
                            "keyword_score": hit.keyword_score,
                            "cosine_score": hit.cosine_score,
                            "keyword_rank": hit.keyword_rank,
                            "vector_rank": hit.vector_rank,
                        })
                    })
                    .collect();
                print_json(serde_json::json!({
                    "project": project,
                    "hits": listed,
                    "note": "只供参考，不写入本地记忆，也不自动插入或批准"
                }))?;
            } else {
                println!(
                    "参考译法 {} 条。只供核对，不会写入本地记忆，也不会自动插入或批准。",
                    hits.len()
                );
                for hit in &hits {
                    println!(
                        "{} / {}\n原文：{}\n译文：{}",
                        hit.record.identity.block,
                        hit.record.identity.paragraph,
                        hit.record.source.text,
                        hit.record.target.text
                    );
                }
            }
            Ok(None)
        }
        TranslationAction::TmBuild(project) => {
            let added = translations.tm_build(&project)?;
            if json {
                print_json(serde_json::json!({"project": project, "added": added}))?;
            } else {
                println!("从现有译稿新增 {added} 条记忆。");
            }
            Ok(None)
        }
        TranslationAction::Concordance(project, query) => {
            let hits = translations.concordance(&project, &query, 10)?;
            if json {
                print_json(serde_json::json!(hits))?;
            } else if hits.is_empty() {
                println!("没有找到相近的已有译文。");
            } else {
                for hit in &hits {
                    println!(
                        "{:.2}\t{}\t原文：{}\n\t译文：{}",
                        hit.score,
                        hit.paragraph,
                        hit.source.chars().take(60).collect::<String>(),
                        hit.target.chars().take(60).collect::<String>()
                    );
                }
            }
            Ok(None)
        }
        TranslationAction::TermbaseExport(project, file, bom) => {
            let csv = translations.export_termbase_csv_with_bom(&project, bom)?;
            std::fs::write(&file, csv.as_bytes())?;
            if json {
                print_json(serde_json::json!({
                    "project": project,
                    "file": file,
                    "bytes": csv.len(),
                    "bom": bom,
                }))?;
            } else {
                println!(
                    "已导出术语表：{}（{} 字节{}）。",
                    file.display(),
                    csv.len(),
                    if bom { "，含 UTF-8 BOM" } else { "" }
                );
            }
            Ok(None)
        }
        TranslationAction::TermbasePropose(project, block, write) => {
            let report = translations.propose_block_terms(&project, &block, write)?;
            if json {
                print_json(serde_json::to_value(&report)?)?;
            } else {
                println!(
                    "项目 {project} 块 {block}：发现 {} 条候选术语（不自动入库）。",
                    report.candidates.len()
                );
                for c in &report.candidates {
                    println!(
                        "  {}（{} 次 · {} · {}）",
                        c.source,
                        c.count,
                        c.reason,
                        c.paragraphs.join(",")
                    );
                }
                if report.written {
                    println!("已写入提案文件：{}", report.path);
                } else if !report.candidates.is_empty() {
                    println!("仅预览未写入；加 --write 可写入 {}", report.path);
                }
            }
            Ok(None)
        }
        TranslationAction::TermbaseImport(project, file) => {
            let bytes = std::fs::read(&file)?;
            let receipt = translations.import_termbase_csv(&project, &bytes)?;
            if json {
                print_json(serde_json::json!({"project": project, "revision": receipt.revision}))?;
            } else {
                println!(
                    "已合并术语表到本地资料草稿（未批准）：修订 {}。",
                    receipt.revision
                );
            }
            Ok(None)
        }
        TranslationAction::Qa(project, block) => {
            let report = translations.qa(&project, &block)?;
            if json {
                print_json(serde_json::json!(report))?;
            } else {
                println!(
                    "项目 {project} 块 {block}：{} 段，{} 个问题",
                    report.paragraphs,
                    report.issues.len()
                );
                for issue in &report.issues {
                    println!("{} {}：{}", issue.code, issue.paragraph, issue.message);
                }
                if report.issues.is_empty() {
                    println!("未发现确定性检查问题（不代表语义正确）。");
                }
            }
            Ok(None)
        }
        TranslationAction::QaReport(project) => {
            let root = std::env::current_dir()?;
            let statuses = match ziyuan_app::Session::open(ziyuan_storage::EventLog::new(&root)) {
                Ok(session) => Some(session.translation_status(&root, &project)?),
                Err(ziyuan_app::AppError::NotFounded) => None,
                Err(error) => return Err(error.into()),
            };
            let report = translations.project_qa_report(&project, statuses.as_deref())?;
            if json {
                print_json(serde_json::to_value(&report)?)?;
            } else {
                let s = &report.summary;
                println!(
                    "项目 {project} 整书质检总览：共 {} 块（已译 {}、未译 {}、已定稿 {}）；无问题 {} 块，有问题 {} 块，共 {} 个问题",
                    s.total_blocks,
                    s.translated_blocks,
                    s.untranslated_blocks,
                    s.finalized_blocks,
                    s.clean_blocks,
                    s.blocks_with_issues,
                    s.total_issues
                );
                if !report.by_code.is_empty() {
                    let dist = report
                        .by_code
                        .iter()
                        .map(|(code, count)| format!("{code}={count}"))
                        .collect::<Vec<_>>()
                        .join("，");
                    println!("按类型分布：{dist}");
                }
                for issue in &report.issues {
                    let loc = if issue.paragraph.is_empty() {
                        issue.block.clone()
                    } else {
                        format!("{} {}", issue.block, issue.paragraph)
                    };
                    println!("{} [{}] {}", loc, issue.code, issue.message);
                }
                if s.ignored_issues > 0 {
                    println!(
                        "已忽略误报：{} 条（运行 ziyuan text qa-ignore {project} 查看或恢复）。",
                        s.ignored_issues
                    );
                }
                if report.issues.is_empty() {
                    println!("已译块未发现确定性检查问题（不代表语义正确）。");
                }
            }
            Ok(None)
        }
        TranslationAction::ReviewReport {
            project,
            format,
            bom,
            output,
        } => {
            let root = std::env::current_dir()?;
            let statuses = match ziyuan_app::Session::open(ziyuan_storage::EventLog::new(&root)) {
                Ok(session) => Some(session.translation_status(&root, &project)?),
                Err(ziyuan_app::AppError::NotFounded) => None,
                Err(error) => return Err(error.into()),
            };
            if json && output.is_none() {
                let report = translations.project_review_report(&project, statuses.as_deref())?;
                print_json(serde_json::to_value(&report)?)?;
                return Ok(None);
            }
            let body = if format == "csv" {
                translations.render_review_report_csv(&project, statuses.as_deref(), bom)?
            } else {
                translations.render_review_report_markdown(&project, statuses.as_deref())?
            };
            if let Some(path) = output {
                if path
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
                {
                    return Err("输出路径不得包含 `..`".into());
                }
                if path.exists() {
                    return Err(format!("输出文件已存在，拒绝覆盖：{}", path.display()).into());
                }
                std::fs::write(&path, body.as_bytes())?;
                if json {
                    print_json(serde_json::json!({
                        "project": project,
                        "format": format,
                        "output": path.display().to_string(),
                        "bytes": body.len(),
                    }))?;
                } else {
                    println!(
                        "已导出整书审校报告至 {}（{} 字节）",
                        path.display(),
                        body.len()
                    );
                }
            } else {
                print!("{body}");
            }
            Ok(None)
        }
        TranslationAction::QaIgnoreList(project) => {
            let ignores = translations.qa_ignores(&project)?;
            if json {
                print_json(serde_json::json!({
                    "project": project,
                    "ignores": ignores,
                }))?;
            } else if ignores.is_empty() {
                println!("项目 {project} 尚无忽略的 QA 误报记录。");
            } else {
                println!("项目 {project} 已忽略 QA 误报 {} 条：", ignores.len());
                for item in &ignores {
                    let loc = if item.paragraph.is_empty() {
                        item.block.clone()
                    } else {
                        format!("{} {}", item.block, item.paragraph)
                    };
                    if item.note.is_empty() {
                        println!("  {loc} [{}]", item.code);
                    } else {
                        println!("  {loc} [{}] —— {}", item.code, item.note);
                    }
                }
            }
            Ok(None)
        }
        TranslationAction::QaIgnoreEdit {
            project,
            block,
            paragraph,
            code,
            note,
            remove,
        } => {
            let ignores = if remove {
                translations.remove_qa_ignore(&project, &block, &paragraph, &code)?
            } else {
                translations.add_qa_ignore(&project, &block, &paragraph, &code, &note)?
            };
            if json {
                print_json(serde_json::json!({
                    "project": project,
                    "removed": remove,
                    "ignores": ignores,
                }))?;
            } else if remove {
                println!(
                    "已恢复检查 {block} {} [{code}]（剩余忽略 {} 条）。",
                    if paragraph.is_empty() {
                        "-"
                    } else {
                        &paragraph
                    },
                    ignores.len()
                );
            } else {
                println!(
                    "已标记忽略 {block} {} [{code}]（现有忽略 {} 条）。",
                    if paragraph.is_empty() {
                        "-"
                    } else {
                        &paragraph
                    },
                    ignores.len()
                );
            }
            Ok(None)
        }
        TranslationAction::ContextDiff(project) => {
            let diff = translations.material_diff(&project)?;
            if json {
                print_json(serde_json::json!(diff))?;
            } else {
                println!("{}", format_context_diff_header(&diff));
                for change in diff.terms.iter().chain(&diff.persons) {
                    println!(
                        "{} {}：{}",
                        change.kind,
                        change.id,
                        change.fields.join(", ")
                    );
                }
                if diff.terms.is_empty() && diff.persons.is_empty() {
                    println!("草稿与已批准资料一致。");
                }
            }
            Ok(None)
        }
        TranslationAction::ContextPrepare(project) => {
            let workspace = Workspace::open(root).map_err(|e| e.to_string())?;
            let mut guard = workspace
                .lock(LockScope::Workspace)
                .map_err(|e| e.to_string())?;
            guard.upgrade_write_protocol().map_err(|e| e.to_string())?;
            translations
                .texts()
                .upgrade_project_protocol(&project, &guard)?;
            let bytes = translations.prepare_material_production(&guard, &project)?;
            if json {
                print_json(
                    serde_json::json!({"project": project, "prepared": true, "bytes": bytes}),
                )?;
            } else {
                println!(
                    "已准备生产资料（{bytes} 字节）；尚未批准。下一步：ziyuan text context approve {project}"
                );
            }
            Ok(None)
        }
        TranslationAction::ContextApprove(project) => {
            translations.ensure_context_draft(&project)?;
            let version = translations.approve_context(&project)?;
            if json {
                print_json(serde_json::json!({"project":project,"version":version}))?;
            } else {
                println!("项目 {project} 上下文已批准：v{version}。后续下诏使用此快照。");
            }
            Ok(None)
        }
        TranslationAction::Zhupi {
            project,
            block,
            paragraph,
            change,
        } => {
            let p = translations.project(&project)?;
            let prompt = p
                .chapters
                .iter()
                .flat_map(|c| &c.blocks)
                .find(|b| b.block_id == block)
                .ok_or("项目没有此块")?;
            if let Some(para) = &paragraph
                && !prompt.paragraphs.iter().any(|p| &p.id == para)
            {
                return Err("块没有此段号".into());
            }
            if let Some(change) = change {
                let para = paragraph.as_deref().expect("修改时已给段号");
                match change {
                    Some(text) => {
                        translations.set_zhupi(&project, &block, para, &text)?;
                    }
                    None => {
                        translations.clear_zhupi(&project, &block, para)?;
                    }
                }
            }
            let mut z = translations.zhupi(&project, &block)?;
            if let Some(para) = paragraph {
                z.items.retain(|id, _| id == &para);
            }
            if json {
                print_json(serde_json::to_value(&z)?)?;
            } else {
                println!("朱批 v{}（{} 条）：", z.version, z.items.len());
                for (para, note) in z.items {
                    println!("  {para}：{}", note.text);
                }
            }
            Ok(None)
        }
        action => Ok(Some(action)),
    }
}
