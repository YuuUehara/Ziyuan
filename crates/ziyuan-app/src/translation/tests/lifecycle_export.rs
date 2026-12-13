use super::*;

#[test]
fn finalize_refuses_while_a_revise_awaits_approval() {
    let fx = Fx::new("finalize-pending");
    let mut s = fx.session();
    let task = translated(&fx, &mut s, B1);
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    let revise = s.issue_revise(&fx.root, &fx.project, B1).unwrap();
    complete(
        &mut s,
        revise.id,
        vec![fx.zh_change(B1, fx.candidate(B1, |ps| ps[0].text = "改后".into()))],
        "修订毕",
    );
    let err = s
        .finalize_translation(&fx.root, &fx.project, B1)
        .unwrap_err();
    assert!(err.to_string().contains("待准奏"), "{err}");
}

#[test]
fn a_finalized_block_takes_no_new_writer_until_reopened() {
    let fx = Fx::new("finalized-locked");
    let mut s = fx.session();
    let task = translated(&fx, &mut s, B1);
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    s.finalize_translation(&fx.root, &fx.project, B1).unwrap();
    for err in [
        s.issue_revise(&fx.root, &fx.project, B1).unwrap_err(),
        s.issue_translation(&fx.root, &fx.project, B1).unwrap_err(),
    ] {
        assert!(err.to_string().contains("退回"), "{err}");
    }
    s.reopen_translation(&fx.root, &fx.project, B1, "再润色")
        .unwrap();
    let revise = s.issue_revise(&fx.root, &fx.project, B1).unwrap();
    s.cancel(revise.id).unwrap();
}
#[test]
fn finalize_requires_the_applied_translation_and_reopen_returns_it() {
    let fx = Fx::new("finalize");
    let mut s = fx.session();
    assert!(s.finalize_translation(&fx.root, &fx.project, B1).is_err());
    // 朱批须在下诏前写好，才会被初译/修订采纳。
    fx.t()
        .set_zhupi(&fx.project, B1, "c0001-p0001", "好")
        .unwrap();
    let task = translated(&fx, &mut s, B1);
    assert!(
        s.finalize_translation(&fx.root, &fx.project, B1).is_err(),
        "未准奏"
    );
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    let versions = fx.t().list_translation_versions(&fx.project, B1).unwrap();
    assert!(
        versions.iter().any(|v| v.state == VersionState::Draft),
        "准奏前候选应存为草稿快照：{versions:?}"
    );
    assert!(
        versions.iter().any(|v| v.state == VersionState::Approved),
        "准奏后应存准奏快照：{versions:?}"
    );
    let draft = versions
        .iter()
        .find(|v| v.state == VersionState::Draft)
        .unwrap();
    assert!(
        fx.t()
            .compare_version(&fx.project, B1, &draft.id, false)
            .unwrap()
            .is_empty(),
        "整份准奏时候选与准奏译文应无差异"
    );
    let good = fs::read_to_string(fx.zh_path(B1)).unwrap();
    fs::write(
        fx.zh_path(B1),
        fx.candidate(B1, |ps| ps[0].text = "人改".into()),
    )
    .unwrap();
    let err = s
        .finalize_translation(&fx.root, &fx.project, B1)
        .unwrap_err();
    assert!(err.to_string().contains("不同"), "{err}");
    fs::write(fx.zh_path(B1), &good).unwrap();
    // 下诏后才添朱批：御览时拒签，须先修订。
    fx.t()
        .set_zhupi(&fx.project, B1, "c0001-p0002", "再口语些")
        .unwrap();
    let err = s
        .finalize_translation(&fx.root, &fx.project, B1)
        .unwrap_err();
    assert!(err.to_string().contains("朱批"), "{err}");
    fx.t().clear_zhupi(&fx.project, B1, "c0001-p0002").unwrap();
    let hash = s.finalize_translation(&fx.root, &fx.project, B1).unwrap();
    assert_eq!(hash, sha256_hex(good.as_bytes()));
    assert!(
        fx.t()
            .list_translation_versions(&fx.project, B1)
            .unwrap()
            .iter()
            .any(|v| v.state == VersionState::Finalized),
        "定稿后应存定稿快照"
    );
    assert_eq!(
        s.court().translation_signoff(&fx.project, B1),
        Some(&ziyuan_governance::Signoff::Finalized {
            translation_hash: hash.clone(),
            context_version: 0,
            zhupi_version: 3,
        })
    );
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::Finalized {
            task: task.0,
            translation_hash: hash
        }
    );
    // 定稿后人手改稿：定稿失效。
    fs::write(
        fx.zh_path(B1),
        fx.candidate(B1, |ps| ps[0].text = "人改".into()),
    )
    .unwrap();
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::Stale {
            task: task.0,
            reasons: vec![StaleReason::TranslationEdited]
        }
    );
    fs::write(fx.zh_path(B1), &good).unwrap();

    assert!(
        s.reopen_translation(&fx.root, &fx.project, B1, " ")
            .is_err()
    );
    s.reopen_translation(&fx.root, &fx.project, B1, "第二段太硬")
        .unwrap();
    let status = fx.status(&s, B1);
    assert_eq!(
        status.state,
        BlockState::Applied {
            task: task.0,
            next: NextStep::Revise
        }
    );
    assert!(status.note.unwrap().contains("第二段太硬"));
}

#[test]
fn status_reports_each_state() {
    let fx = Fx::new("status");
    let mut s = fx.session();
    let all = s.translation_status(&fx.root, &fx.project).unwrap();
    assert_eq!(
        all.iter().map(|b| b.block.as_str()).collect::<Vec<_>>(),
        [B1, B2, B3]
    );
    assert!(all.iter().all(|b| b.state == BlockState::NotStarted));

    let running = s.issue_translation(&fx.root, &fx.project, B1).unwrap();
    let awaiting = translated(&fx, &mut s, B2);
    fs::create_dir_all(fx.t().block_dir(&fx.project, B3)).unwrap();
    fs::write(fx.zh_path(B3), "手写").unwrap();
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::Running {
            tasks: vec![running.id.0]
        }
    );
    assert_eq!(fx.status(&s, B1).tasks, [running.id.0]);
    assert_eq!(
        fx.status(&s, B2).state,
        BlockState::AwaitingApproval { task: awaiting.0 }
    );
    assert!(matches!(
        fx.status(&s, B3).state,
        BlockState::Uncertain { .. }
    ));

    s.cancel(running.id).unwrap();
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::Cancelled { task: running.id.0 }
    );
    s.discard_changes(awaiting).unwrap();
    assert!(matches!(
        fx.status(&s, B2).state,
        BlockState::Failed { ref reason, .. } if reason.contains("驳回")
    ));
    let failing = s.issue_translation(&fx.root, &fx.project, B2).unwrap();
    s.commit(|_| {
        Ok(vec![CourtEvent::TaskFailed {
            task: failing.id,
            reason: "模型不可用".into(),
        }])
    })
    .unwrap();
    assert_eq!(
        fx.status(&s, B2).state,
        BlockState::Failed {
            task: failing.id.0,
            reason: "模型不可用".into()
        }
    );
}

#[test]
fn status_marks_stale_after_context_summary_and_disk_changes() {
    let fx = Fx::new("stale");
    let mut s = fx.session();
    fx.write_summary("c0001", "前情甲");
    assert_eq!(fx.t().approve_context(&fx.project).unwrap(), 1);
    for block in [B1, B2] {
        let task = translated(&fx, &mut s, block);
        s.apply_changes(task, &fx.root, vec![]).unwrap();
    }
    assert!(matches!(
        fx.status(&s, B2).state,
        BlockState::Applied { .. }
    ));

    fx.write_summary("c0001", "前情乙");
    assert_eq!(fx.t().approve_context(&fx.project).unwrap(), 2);
    let BlockState::Stale { reasons, .. } = fx.status(&s, B2).state else {
        panic!("应失效")
    };
    assert_eq!(
        reasons,
        [
            StaleReason::ContextChanged {
                used: 1,
                current: 2
            },
            StaleReason::SummaryChanged {
                chapters: vec!["c0001".into()]
            }
        ]
    );
    let BlockState::Stale { reasons, .. } = fx.status(&s, B1).state else {
        panic!("应失效")
    };
    assert_eq!(
        reasons,
        [StaleReason::ContextChanged {
            used: 1,
            current: 2
        }]
    );

    // 磁盘上的译稿被改或删。
    let fx = Fx::new("stale-disk");
    let mut s = fx.session();
    let task = translated(&fx, &mut s, B1);
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    fs::write(fx.zh_path(B1), "人改").unwrap();
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::Stale {
            task: task.0,
            reasons: vec![StaleReason::TranslationEdited]
        }
    );
    fs::remove_file(fx.zh_path(B1)).unwrap();
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::Stale {
            task: task.0,
            reasons: vec![StaleReason::TranslationMissing]
        }
    );
}

#[test]
fn resume_skips_running_and_awaiting_and_never_duplicates() {
    let fx = Fx::new("resume");
    let mut s = fx.session();
    let running = s.issue_translation(&fx.root, &fx.project, B1).unwrap();
    let awaiting = translated(&fx, &mut s, B2);
    let outcome = s
        .resume_translation(&fx.root, &fx.project, ResumeOptions::default())
        .unwrap();
    assert_eq!(outcome.errors, []);
    assert_eq!(outcome.issued.len(), 1);
    assert_eq!(outcome.issued[0].0, B3);
    let again = s
        .resume_translation(&fx.root, &fx.project, ResumeOptions::default())
        .unwrap();
    assert_eq!(again, ResumeOutcome::default(), "不重复下诏");
    assert_eq!(s.court().translation_tasks(&fx.project, B1).count(), 1);
    assert_eq!(s.court().translation_tasks(&fx.project, B2).count(), 1);

    s.cancel(TaskId(outcome.issued[0].1)).unwrap();
    let skipped = s
        .resume_translation(&fx.root, &fx.project, ResumeOptions::default())
        .unwrap();
    assert!(skipped.issued.is_empty(), "撤销的须明示才重做");
    let retried = s
        .resume_translation(
            &fx.root,
            &fx.project,
            ResumeOptions {
                include_failed: true,
                include_stale: false,
            },
        )
        .unwrap();
    assert_eq!(
        retried
            .issued
            .iter()
            .map(|(b, _)| b.as_str())
            .collect::<Vec<_>>(),
        [B3]
    );
    assert!(s.court().task(running.id).unwrap().status.is_open());
    assert!(matches!(
        s.court().task(awaiting).unwrap().status,
        TaskStatus::Completed { .. }
    ));
}

#[test]
fn resume_plan_only_takes_flagged_states() {
    let status = |block: &str, state| BlockStatus {
        block: block.into(),
        chapter: "c0001".into(),
        state,
        tasks: vec![],
        note: None,
    };
    let all = [
        status("a", BlockState::NotStarted),
        status("b", BlockState::Running { tasks: vec![1] }),
        status("c", BlockState::AwaitingApproval { task: 2 }),
        status(
            "d",
            BlockState::Failed {
                task: 3,
                reason: "x".into(),
            },
        ),
        status("e", BlockState::Cancelled { task: 4 }),
        status(
            "f",
            BlockState::Stale {
                task: 5,
                reasons: vec![StaleReason::SourceChanged],
            },
        ),
        status("g", BlockState::Uncertain { reason: "?".into() }),
        status("h", BlockState::AwaitingYulan { task: 6 }),
        status(
            "i",
            BlockState::Finalized {
                task: 7,
                translation_hash: "h".into(),
            },
        ),
    ];
    assert_eq!(resume_plan(&all, ResumeOptions::default()), ["a"]);
    assert_eq!(
        resume_plan(
            &all,
            ResumeOptions {
                include_failed: true,
                include_stale: true
            }
        ),
        ["a", "d", "e", "f"]
    );
    assert_eq!(
        resume_plan(
            &all,
            ResumeOptions {
                include_failed: false,
                include_stale: true
            }
        ),
        ["a", "f"]
    );
}

/// 块的「撤销」与诏令状态同名：Web、CLI 的诏令都说「已撤销」。
#[test]
fn cancelled_block_label_matches_task_status() {
    assert_eq!(BlockState::Cancelled { task: 1 }.label(), "已撤销");
}

#[test]
fn finished_export_requires_effective_signoffs_and_preserves_project_order() {
    let fx = Fx::new("finished-export");
    let mut s = fx.session();
    let options = ExportOptions {
        chapters: vec!["c0003".into(), "c0001".into()],
        ..Default::default()
    };
    let err = s
        .export_finished(&fx.root, &fx.project, &options)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains(B1) && err.contains(B3) && !err.contains(B2),
        "{err}"
    );
    for block in [B1, B3] {
        let task = translated(&fx, &mut s, block);
        s.apply_changes(task, &fx.root, vec![]).unwrap();
        // Approved is not finalized.
        assert!(s.export_finished(&fx.root, &fx.project, &options).is_err());
        s.finalize_translation(&fx.root, &fx.project, block)
            .unwrap();
    }
    let events = s.history().unwrap().to_vec();
    let first = s.export_finished(&fx.root, &fx.project, &options).unwrap();
    assert_eq!(
        first
            .files
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        ["c0001.txt", "c0003.txt"]
    );
    assert_eq!(
        String::from_utf8(first.files[1].bytes.clone()).unwrap(),
        "c3.txt\n\n译：三章。\n\n"
    );
    assert_eq!(first.manifest["chapters"][0]["blocks"][0]["task"], 1);
    assert_eq!(s.history().unwrap(), events);
    let merged = s
        .export_finished(
            &fx.root,
            &fx.project,
            &ExportOptions {
                layout: ExportLayout::Book,
                ..options.clone()
            },
        )
        .unwrap();
    assert_eq!(merged.files[0].name, "book.txt");
    assert_eq!(
        merged.files[0].bytes,
        [
            first.files[0].bytes.as_slice(),
            b"\n",
            first.files[1].bytes.as_slice()
        ]
        .concat()
    );
    let hash = first.manifest["files"][0]["sha256"].as_str().unwrap();
    assert_eq!(hash, sha256_hex(&first.files[0].bytes));

    // A still-finalized event cannot override a later annotation, context or disk edit.
    fx.t()
        .set_zhupi(&fx.project, B1, "c0001-p0001", "新要求")
        .unwrap();
    let err = s
        .export_finished(&fx.root, &fx.project, &options)
        .unwrap_err()
        .to_string();
    assert!(err.contains("朱批"), "{err}");
    fx.t().clear_zhupi(&fx.project, B1, "c0001-p0001").unwrap();
    assert!(s.export_finished(&fx.root, &fx.project, &options).is_ok());
    let good = fs::read(fx.zh_path(B1)).unwrap();
    fs::write(
        fx.zh_path(B1),
        fx.candidate(B1, |ps| ps[0].text = "改稿".into()),
    )
    .unwrap();
    assert!(
        s.export_finished(&fx.root, &fx.project, &options)
            .unwrap_err()
            .to_string()
            .contains("版本失效")
    );
    fs::write(fx.zh_path(B1), good).unwrap();
    s.reopen_translation(&fx.root, &fx.project, B3, "重审")
        .unwrap();
    assert!(s.export_finished(&fx.root, &fx.project, &options).is_err());
    fx.t().ensure_context_draft(&fx.project).unwrap();
    fx.t().approve_context(&fx.project).unwrap();
    assert!(
        s.export_finished(
            &fx.root,
            &fx.project,
            &ExportOptions {
                chapters: vec!["c0001".into()],
                ..Default::default()
            }
        )
        .unwrap_err()
        .to_string()
        .contains("版本失效")
    );
}

#[test]
fn finished_markdown_reinserts_approved_text_without_activating_markup() {
    use crate::text_project::{ImportOptions, ImportSource, ParseOptions};
    let mut fx = Fx::new("markdown-export");
    let t = fx.t();
    let project = t
        .texts()
        .create(t.project(&fx.project).unwrap().metadata)
        .unwrap();
    fx.project = project.id;
    let source = "\u{feff}序文。\r\n\r\n## 二章\r\n\r\n｜紫垣《しえん》の文。\r\n\r\n```js\r\nalert('not translated');\r\n```\r\n\r\n---\r\n\r\n### 小節\r\n\r\n- 項目一\r\n- 項目二\r\n\r\n> 引用\r\n\r\n## 一章\r\n\r\n終 `tail` の文。\r\n";
    let sources = [ImportSource::Text {
        name: "ordered.md".into(),
        text: source.into(),
    }];
    let opts = ImportOptions {
        parsing: ParseOptions {
            ruby: true,
            heading_level: Some(2),
            ..Default::default()
        },
        ..Default::default()
    };
    let preview = t
        .texts()
        .preview_import(&fx.project, &sources, &opts)
        .unwrap();
    let project = t
        .texts()
        .import_prepared(&fx.project, &sources, &opts, &preview.fingerprint)
        .unwrap();
    let mut s = fx.session();
    let attack = "![画](https://invalid.example) <script>alert(1)</script> &copy;\n    # 不是代码";
    for c in &project.chapters {
        for b in &c.blocks {
            let e = s
                .issue_translation(&fx.root, &fx.project, &b.block_id)
                .unwrap();
            let mut candidate = b.clone();
            for p in &mut candidate.paragraphs {
                p.text = attack.into();
                p.inlines.clear();
            }
            let change = fx.zh_change(
                &b.block_id,
                String::from_utf8(candidate.serialized().unwrap()).unwrap(),
            );
            complete(&mut s, e.id, vec![change], "完成");
            s.apply_changes(e.id, &fx.root, vec![]).unwrap();
            s.finalize_translation(&fx.root, &fx.project, &b.block_id)
                .unwrap();
        }
    }
    let originals = t
        .export_originals(&fx.project, &["c0003".into(), "c0002".into()])
        .unwrap();
    assert_eq!(originals.files.len(), 1);
    assert_eq!(originals.files[0].bytes, source.as_bytes());
    assert_eq!(originals.manifest["chapters"][0]["chapter"], "c0002");
    let exported = s
        .export_finished(
            &fx.root,
            &fx.project,
            &ExportOptions {
                chapters: vec!["c0002".into(), "c0001".into()],
                format: ExportFormat::Markdown,
                ..Default::default()
            },
        )
        .unwrap();
    let md = String::from_utf8(exported.files[1].bytes.clone()).unwrap();
    assert!(md.starts_with("# 二章\n\n"), "{md}");
    assert!(md.contains("```js\nalert('not translated');\n```"), "{md}");
    assert!(md.contains("\n---\n"), "{md}");
    assert!(md.contains("### "), "{md}");
    assert!(!md.contains("しえん") && !md.contains("<ruby>"), "{md}");
    let mut code_blocks = 0;
    for e in pulldown_cmark::Parser::new(&md) {
        use pulldown_cmark::{Event, Tag};
        match e {
            Event::Start(Tag::Link { .. } | Tag::Image { .. })
            | Event::Html(_)
            | Event::InlineHtml(_) => panic!("activated translated markup: {e:?}\n{md}"),
            Event::Start(Tag::CodeBlock(_)) => code_blocks += 1,
            _ => {}
        }
    }
    assert_eq!(code_blocks, 1, "{md}");
    let txt = s
        .export_finished(&fx.root, &fx.project, &ExportOptions::default())
        .unwrap();
    assert!(
        !String::from_utf8(txt.files[1].bytes.clone())
            .unwrap()
            .contains("not translated")
    );
    assert!(txt.warnings.iter().any(|w| w.contains("TXT")));
    let err = s
        .export_finished(
            &fx.root,
            &fx.project,
            &ExportOptions {
                format: ExportFormat::Markdown,
                ..Default::default()
            },
        )
        .unwrap_err();
    assert!(err.to_string().contains("行内代码"), "{err}");
}

#[test]
fn finished_export_uses_only_approved_target_annotations() {
    use crate::text_project::Inline;
    let fx = Fx::new("target-ruby");
    let mut s = fx.session();
    let task = s.issue_translation(&fx.root, &fx.project, B3).unwrap();
    let candidate = fx.candidate(B3, |ps| {
        ps[0].text = "甲<乙（保留）".into();
        ps[0].inlines = vec![
            Inline::Ruby {
                base: "甲<乙".into(),
                reading: "a&b[link](x)".into(),
                byte_start: 0,
                byte_end: 0,
            },
            Inline::Text {
                text: "（保留）".into(),
            },
        ];
    });
    complete(&mut s, task.id, vec![fx.zh_change(B3, candidate)], "注音");
    s.apply_changes(task.id, &fx.root, vec![]).unwrap();
    s.finalize_translation(&fx.root, &fx.project, B3).unwrap();
    let opts = ExportOptions {
        chapters: vec!["c0003".into()],
        ..Default::default()
    };
    let txt = s.export_finished(&fx.root, &fx.project, &opts).unwrap();
    assert_eq!(
        String::from_utf8(txt.files[0].bytes.clone()).unwrap(),
        "c3.txt\n\n｜甲<乙《a&b[link](x)》（保留）\n\n"
    );
    let md = s
        .export_finished(
            &fx.root,
            &fx.project,
            &ExportOptions {
                format: ExportFormat::Markdown,
                ..opts
            },
        )
        .unwrap();
    assert!(
        String::from_utf8(md.files[0].bytes.clone())
            .unwrap()
            .contains("<ruby>甲&lt;乙<rt>a&amp;b&#91;link&#93;&#40;x&#41;</rt></ruby>（保留）")
    );
}

#[test]
fn finished_export_refuses_a_change_during_collection() {
    use std::cell::Cell;
    use ziyuan_storage::{EventStore, StorageError};
    struct ChangingStore {
        events: Vec<CourtEvent>,
        reads: Cell<usize>,
        path: PathBuf,
    }
    impl EventStore for ChangingStore {
        fn load(&self) -> std::result::Result<Vec<CourtEvent>, StorageError> {
            self.reads.set(self.reads.get() + 1);
            if self.reads.get() == 2 {
                fs::write(&self.path, b"changed during export").unwrap();
            }
            Ok(self.events.clone())
        }
        fn append(&mut self, _: usize, _: &[CourtEvent]) -> std::result::Result<(), StorageError> {
            panic!("export must not write events")
        }
    }
    let fx = Fx::new("export-snapshot-race");
    let mut s = fx.session();
    let task = translated(&fx, &mut s, B3);
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    s.finalize_translation(&fx.root, &fx.project, B3).unwrap();
    let history = s.history().unwrap().to_vec();
    let store = ChangingStore {
        events: history.clone(),
        reads: Cell::new(0),
        path: fx.zh_path(B3),
    };
    let mut changing = Session::replayed(store, s.court().clone(), history);
    let error = changing
        .export_finished(
            &fx.root,
            &fx.project,
            &ExportOptions {
                chapters: vec!["c0003".into()],
                ..Default::default()
            },
        )
        .unwrap_err();
    assert!(error.to_string().contains("版本失效"), "{error}");
}
