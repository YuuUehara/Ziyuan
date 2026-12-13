use super::*;

#[test]
fn delta_probe_rejects_what_is_not_git_delta() {
    let missing = std::env::temp_dir().join("ziyuan-no-such-delta.exe");
    assert!(Delta::probe(&missing).is_none());
}

/// 设了 ZIYUAN_DELTA 时用真的 git-delta 渲染一段；未设则跳过（CI 不装 delta）。
#[test]
fn real_git_delta_renders_hunks_when_configured() {
    let Some(path) = std::env::var_os("ZIYUAN_DELTA").filter(|p| !p.is_empty()) else {
        return;
    };
    let delta = Delta::probe(Path::new(&path)).expect("ZIYUAN_DELTA 应指向 git-delta");
    let files = [FileChange {
        path: "src/x.rs".into(),
        before: Some("fn main() {\n    old();\n}\n".into()),
        after: "fn main() {\n    new();\n}\n".into(),
        deleted: false,
    }];
    let diff = &unified_hunks(&files)[0][0];
    for side_by_side in [false, true] {
        for (theme, light) in [
            (DeltaTheme::Tianqing, true),
            (DeltaTheme::Qinglv, true),
            (DeltaTheme::Mo, true),
            (DeltaTheme::Tianqing, false),
        ] {
            let style = DeltaStyle {
                side_by_side,
                width: 100,
                light,
                theme,
            };
            let lines = ansi_lines(&delta.render(diff, style).unwrap());
            let text: Vec<String> = lines
                .iter()
                .map(|l| l.iter().map(|(t, _)| t.as_str()).collect())
                .collect();
            assert!(text.iter().any(|l| l.contains("new();")), "{text:?}");
            assert!(text.iter().any(|l| l.contains("old();")), "{text:?}");
            // 带行号；并排时新旧在同一行。
            assert!(text.iter().any(|l| l.contains('2')), "{text:?}");
            assert_eq!(
                text.iter()
                    .any(|l| l.contains("old();") && l.contains("new();")),
                side_by_side,
                "{text:?}"
            );
        }
    }
}

#[test]
fn test_evidence_invalidates_after_replace_text() {
    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let seal = Seal {
        capabilities: [
            Capability::ReadFile,
            Capability::WriteFile,
            Capability::RunTests,
        ]
        .into(),
        scope: vec![".".into()],
        mcp: Default::default(),
    };
    let task = session
        .issue(Department::Works, "补丁改文件".into(), seal)
        .unwrap()
        .id;
    let worker = session
        .court()
        .route(&session.court().task(task).unwrap().edict)
        .unwrap()
        .worker;
    let history = vec![
        CourtEvent::TaskAssigned {
            task,
            worker,
            model: None,
        },
        CourtEvent::ToolInvoked {
            task,
            tool: "run_tests".into(),
            args_json: "{}".into(),
            ok: true,
        },
        CourtEvent::ToolInvoked {
            task,
            tool: "replace_text".into(),
            args_json: r#"{"path":"src/lib.rs"}"#.into(),
            ok: true,
        },
    ];
    let ev = test_evidence(session.court().task(task).unwrap(), &history);
    assert_eq!(ev.last_result, Some(true));
    assert!(!ev.applicable, "replace_text 之后应使当次测试失效：{ev}");
    assert!(ev.reason.contains("暂存写入"), "{ev}");
}

#[test]
fn parse_hunk_reviews_handles_verdicts_and_ignores_invalid_hunks() {
    let note = "背书\n总体符合诏令。\n第 1 段：无异议——改动简洁准确\n- 第 2 段：关注——边界条件需复核\n3. 第 3 段：驳回建议——误删了空值校验\n第 99 段：驳回建议——超出总段数应忽略\n正文里提到第 1 段代码很好，这不是逐段意见。";
    let parsed = parse_hunk_reviews(note, 3);
    assert_eq!(parsed.len(), 3, "{parsed:?}");
    assert_eq!(parsed[&1].verdict, HunkVerdict::Ok);
    assert_eq!(parsed[&1].note, "改动简洁准确");
    assert_eq!(parsed[&2].verdict, HunkVerdict::Warn);
    assert_eq!(parsed[&2].note, "边界条件需复核");
    assert_eq!(parsed[&3].verdict, HunkVerdict::Reject);
    assert_eq!(parsed[&3].note, "误删了空值校验");
}

#[test]
fn censor_fences_diff_and_prompts_hunk_reviews() {
    struct HunkCensorBackend(std::sync::Mutex<(String, String)>);
    impl WorkerBackend for HunkCensorBackend {
        fn execute(&self, _: &Job, _: &dyn ExecutionHooks) -> Result<String, BoxError> {
            unreachable!()
        }
        fn complete(
            &self,
            _model: Option<&str>,
            system: &str,
            user: &str,
        ) -> Result<(String, TokenUsage), BoxError> {
            *self.0.lock().unwrap() = (system.to_owned(), user.to_owned());
            Ok((
                "背书\n总评：第一段可准，第二段有风险。\n第 1 段：无异议——补齐导入\n第 2 段：驳回建议——未处理空输入".into(),
                TokenUsage::default(),
            ))
        }
    }

    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let censor = session.recruit(None, Department::Justice).unwrap();
    session.appoint(censor, Office::Censor).unwrap();
    let seal = Seal {
        capabilities: [Capability::ReadFile, Capability::WriteFile].into(),
        scope: vec![".".into()],
        mcp: Default::default(),
    };
    let task = session
        .issue(Department::Works, "修改 src/a.rs".into(), seal)
        .unwrap()
        .id;
    let worker = session
        .court()
        .route(&session.court().task(task).unwrap().edict)
        .unwrap()
        .worker;
    let before = (1..=30)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let mut lines: Vec<String> = (1..=30).map(|i| format!("line {i}")).collect();
    lines[1] = "line 2 edited".into();
    lines[27] = "line 28 edited".into();
    let after = lines.join("\n") + "\n";
    session
        .commit(|_| {
            Ok(vec![
                CourtEvent::TaskAssigned {
                    task,
                    worker,
                    model: None,
                },
                CourtEvent::ChangesProposed {
                    task,
                    changes: vec![FileChange {
                        path: "src/a.rs".into(),
                        before: Some(before.clone()),
                        after: after.clone(),
                        deleted: false,
                    }],
                },
                CourtEvent::TaskCompleted {
                    task,
                    worker,
                    summary: "已修改 src/a.rs 两处。".into(),
                },
            ])
        })
        .unwrap();

    let backend = HunkCensorBackend(std::sync::Mutex::new((String::new(), String::new())));
    let verdict = session
        .censor(task, &std::env::temp_dir(), &backend)
        .unwrap();
    assert_eq!(verdict, CensorVerdict::Endorsed);
    let (system, user) = backend.0.lock().unwrap().clone();
    assert!(system.contains("replace_text"), "{system}");
    assert!(system.contains("第 n 段：驳回建议"), "{system}");
    assert!(user.contains("改动概览（共 1 个文件，2 段）"), "{user}");
    assert!(user.contains("回奏与呈报改动"), "{user}");
    assert!(
        user.contains("@@ 第 1 段") && user.contains("@@ 第 2 段"),
        "{user}"
    );
    let note = &session
        .court()
        .task(task)
        .unwrap()
        .censure
        .as_ref()
        .unwrap()
        .note;
    let reviews = parse_hunk_reviews(note, 2);
    assert_eq!(reviews[&1].verdict, HunkVerdict::Ok);
    assert_eq!(reviews[&2].verdict, HunkVerdict::Reject);
}

#[test]
fn plan_workflow_extracts_paths_rolls_up_new_files_and_issues_works_edict() {
    let root = std::env::temp_dir().join(format!("ziyuan-plan-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "pub fn hi() {}\n").unwrap();

    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let tpl = session
        .court()
        .template(ziyuan_governance::PLAN_TEMPLATE)
        .expect("内置条陈模板");
    assert!(!tpl.seal.capabilities.contains(&Capability::WriteFile));

    let plan_task = session
        .issue_templated(
            ziyuan_governance::PLAN_TEMPLATE,
            tpl.department,
            format!("{}新增计划模块", tpl.text),
            tpl.seal,
        )
        .unwrap()
        .id;
    // 未完成时拒绝转写诏令。
    assert!(
        session
            .issue_from_plan(plan_task, &root, None, true, String::new())
            .is_err()
    );

    let worker = session
        .court()
        .route(&session.court().task(plan_task).unwrap().edict)
        .unwrap()
        .worker;
    let plan_summary = "拟改路径：\n- `src/lib.rs`（导出新模块）\n- `src/plan.rs`（新建模块）\n- `../secret.txt`（越界，应忽略）\n- `.env.local`（禁区，应忽略）\n\n改动方案：\n1. 在 src/lib.rs:1 导出模块。\n验证方案：cargo test";
    session
        .commit(|_| {
            Ok(vec![
                CourtEvent::TaskAssigned {
                    task: plan_task,
                    worker,
                    model: None,
                },
                CourtEvent::TaskCompleted {
                    task: plan_task,
                    worker,
                    summary: plan_summary.into(),
                },
            ])
        })
        .unwrap();

    let entry = session.court().task(plan_task).unwrap();
    assert!(can_execute_from_plan(entry));
    let draft = draft_plan_execution(entry, &root).unwrap();
    assert!(draft.is_plan_template);
    assert!(!draft.fallback_scope);
    assert_eq!(draft.mentioned_paths, ["src/lib.rs", "src/plan.rs"]);
    assert_eq!(draft.new_paths, ["src/plan.rs"]);
    // src/plan.rs 收拢到父目录 src，从而涵盖了 src/lib.rs。
    assert_eq!(draft.scope, ["src"]);

    let (edict, used) = session
        .issue_from_plan(plan_task, &root, None, false, "只改核心逻辑".into())
        .unwrap();
    assert_eq!(edict.department, Department::Works);
    assert_eq!(edict.seal.scope, ["src"]);
    assert!(edict.seal.capabilities.contains(&Capability::WriteFile));
    assert!(!edict.seal.capabilities.contains(&Capability::RunTests));
    assert!(edict.text.contains("依条陈诏令 #1"));
    assert!(edict.text.contains("皇帝补充指示：只改核心逻辑"));
    assert_eq!(used.scope, ["src"]);

    // 已有写权的诏令不能再作为条陈。
    let write_task = edict.id;
    session
        .commit(|_| {
            Ok(vec![
                CourtEvent::TaskAssigned {
                    task: write_task,
                    worker,
                    model: None,
                },
                CourtEvent::TaskCompleted {
                    task: write_task,
                    worker,
                    summary: "done".into(),
                },
            ])
        })
        .unwrap();
    assert!(!can_execute_from_plan(
        session.court().task(write_task).unwrap()
    ));
    assert!(
        session
            .issue_from_plan(write_task, &root, None, true, String::new())
            .is_err()
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn deleted_file_changes_persist_support_skip_and_invalidate_test_evidence() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("ziyuan-delete-e2e-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/keep.rs"), "pub fn keep() {}\n").unwrap();
    fs::write(dir.join("src/drop.rs"), "pub fn drop_me() {}\n").unwrap();

    let mut s = Session::found(EventLog::new(&dir)).unwrap();
    let task = s
        .issue(
            Department::Works,
            "清理无用文件".into(),
            Seal {
                capabilities: [Capability::ReadFile, Capability::WriteFile].into(),
                scope: vec!["src".into()],
                mcp: Default::default(),
            },
        )
        .unwrap()
        .id;
    let worker = s
        .court()
        .route(&s.court().task(task).unwrap().edict)
        .unwrap()
        .worker;
    s.commit(|_| {
        Ok(vec![
            CourtEvent::TaskAssigned {
                task,
                worker,
                model: None,
            },
            CourtEvent::ToolInvoked {
                task,
                tool: "run_tests".into(),
                args_json: "{}".into(),
                ok: true,
            },
            CourtEvent::ToolInvoked {
                task,
                tool: "delete_file".into(),
                args_json: r#"{"path":"src/drop.rs"}"#.into(),
                ok: true,
            },
            CourtEvent::ChangesProposed {
                task,
                changes: vec![
                    FileChange {
                        path: "src/drop.rs".into(),
                        before: Some("pub fn drop_me() {}\n".into()),
                        after: String::new(),
                        deleted: true,
                    },
                    FileChange {
                        path: "src/keep.rs".into(),
                        before: Some("pub fn keep() {}\n".into()),
                        after: String::new(),
                        deleted: true,
                    },
                ],
            },
            CourtEvent::TaskCompleted {
                task,
                worker,
                summary: "已暂存删除".into(),
            },
        ])
    })
    .unwrap();

    // delete_file 之后先前的测试验功失效。
    let history = s.history().unwrap();
    let ev = test_evidence(s.court().task(task).unwrap(), history);
    assert!(!ev.applicable, "delete_file 之后应使测试验功失效：{ev}");

    // 预览与 diff 标注删除。
    let files = &s
        .court()
        .task(task)
        .unwrap()
        .changes
        .as_ref()
        .unwrap()
        .files;
    let diffs = render_diffs(files);
    assert!(diffs[0].contains("+++ /dev/null"), "{}", diffs[0]);
    let preview = crate::preview_changes(files);
    assert!(preview[0].deleted && preview[1].deleted);

    // 驳回第 2 段（src/keep.rs），准奏第 1 段（src/drop.rs）。
    s.apply_changes(task, &dir, vec![2]).unwrap();
    assert!(!dir.join("src/drop.rs").exists(), "准奏的删除应已落盘");
    assert!(dir.join("src/keep.rs").exists(), "被驳回的删除应保留原文件");

    // 重开事件簿完整回放，且最低读取版本升至 1.23.0。
    let log = EventLog::new(&dir);
    let inspected = log.inspect().unwrap();
    assert_eq!(
        ziyuan_storage::release_name(inspected.readable_since),
        "1.23.0"
    );
    let reopened = Session::open(log).unwrap();
    let replayed = reopened
        .court()
        .task(task)
        .unwrap()
        .changes
        .as_ref()
        .unwrap();
    assert_eq!(replayed.files.len(), 2);
    assert!(replayed.files[0].deleted && replayed.files[1].deleted);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn revise_edict_carries_diff_censure_review_and_note_and_preserves_seal() {
    let root =
        std::env::temp_dir().join(format!("ziyuan-revise-edict-loop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.rs"), "fn old() {}\n").unwrap();

    let mut session = Session::found(MemoryEventLog::default()).unwrap();
    let censor = session.recruit(None, Department::Justice).unwrap();
    session.appoint(censor, Office::Censor).unwrap();

    // 只读条陈不能用 --revise。
    let readonly = session
        .issue(Department::Works, "先看代码".into(), Seal::default())
        .unwrap()
        .id;
    let worker = session
        .court()
        .route(&session.court().task(readonly).unwrap().edict)
        .unwrap()
        .worker;
    session
        .commit(|_| {
            Ok(vec![
                CourtEvent::TaskAssigned {
                    task: readonly,
                    worker,
                    model: None,
                },
                CourtEvent::TaskCompleted {
                    task: readonly,
                    worker,
                    summary: "已阅".into(),
                },
            ])
        })
        .unwrap();
    assert!(!can_revise_task(session.court().task(readonly).unwrap()));
    assert!(
        session
            .issue_revision(readonly, &root, None, None, String::new())
            .is_err()
    );

    // 建一件工部写诏令（带 run_tests），呈报改动 + 都察院逐段驳回 + 皇帝驳回批语。
    let write_seal = Seal {
        capabilities: [
            Capability::ReadFile,
            Capability::SearchCode,
            Capability::WriteFile,
            Capability::RunTests,
        ]
        .into(),
        scope: vec!["src/a.rs".into(), "src/gone.rs".into()],
        mcp: std::collections::BTreeSet::new(),
    };
    let task_id = session
        .issue(Department::Works, "重命名 old 为 new".into(), write_seal)
        .unwrap()
        .id;
    let w = session
        .court()
        .route(&session.court().task(task_id).unwrap().edict)
        .unwrap()
        .worker;
    session
        .commit(|_| {
            Ok(vec![
                CourtEvent::TaskAssigned {
                    task: task_id,
                    worker: w,
                    model: None,
                },
                CourtEvent::ChangesProposed {
                    task: task_id,
                    changes: vec![FileChange {
                        path: "src/a.rs".into(),
                        before: Some("fn old() {}\n".into()),
                        after: "fn new() {}\n".into(),
                        deleted: false,
                    }],
                },
                CourtEvent::TaskCompleted {
                    task: task_id,
                    worker: w,
                    summary: "已修改 src/a.rs:1".into(),
                },
                CourtEvent::CensorReported {
                    task: task_id,
                    censor,
                    verdict: CensorVerdict::Impeached,
                    note: "弹劾\n第 1 段：驳回建议——未保留旧签名兼容".into(),
                    evidence: Default::default(),
                    model: None,
                    usage: Default::default(),
                },
            ])
        })
        .unwrap();
    session.discard_changes(task_id).unwrap();
    session
        .review(task_id, Verdict::Rejected, "请保留旧签名包装".into())
        .unwrap();

    assert!(can_revise_task(session.court().task(task_id).unwrap()));
    let (revised, draft) = session
        .issue_revision(
            task_id,
            &root,
            None,
            None,
            "保留 old() 转发到 new() 并补单测".into(),
        )
        .unwrap();
    assert_eq!(revised.department, Department::Works);
    // src/gone.rs 已不存在，收拢至 src，因而整个范围去重收拢为 ["src"]。
    assert_eq!(draft.scope, vec!["src"]);
    assert_eq!(draft.rejected_hunks, vec![1]);
    assert!(draft.run_tests);
    assert!(revised.seal.capabilities.contains(&Capability::WriteFile));
    assert!(revised.seal.capabilities.contains(&Capability::RunTests));
    assert!(revised.text.contains("打回修订诏令 #"));
    assert!(revised.text.contains("已驳回（未落盘）"));
    assert!(revised.text.contains("-fn old() {}"));
    assert!(revised.text.contains("+fn new() {}"));
    assert!(revised.text.contains("未保留旧签名兼容"));
    assert!(revised.text.contains("请保留旧签名包装"));
    assert!(revised.text.contains("保留 old() 转发到 new() 并补单测"));

    // 显式关闭 run_tests 并收窄范围。
    let (revised2, draft2) = session
        .issue_revision(
            task_id,
            &root,
            Some(vec!["src/a.rs".into()]),
            Some(false),
            String::new(),
        )
        .unwrap();
    assert_eq!(draft2.scope, vec!["src/a.rs"]);
    assert!(!draft2.run_tests);
    assert!(!revised2.seal.capabilities.contains(&Capability::RunTests));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn staged_diff_preserves_and_revert_staged_invalidates_test_evidence() {
    let dir = temp_root("censor-staged-tools");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), "pub fn ok() -> bool { true }\n").unwrap();

    let mut s = Session::found(EventLog::new(&dir)).unwrap();
    let task = s
        .issue(
            Department::Works,
            "试改并自审".into(),
            Seal {
                capabilities: [
                    Capability::ReadFile,
                    Capability::WriteFile,
                    Capability::RunTests,
                ]
                .into(),
                scope: vec!["src".into()],
                mcp: Default::default(),
            },
        )
        .unwrap()
        .id;
    let worker = s
        .court()
        .route(&s.court().task(task).unwrap().edict)
        .unwrap()
        .worker;

    s.commit(|_| {
        Ok(vec![
            CourtEvent::TaskAssigned {
                task,
                worker,
                model: None,
            },
            CourtEvent::ToolInvoked {
                task,
                tool: "write_file".into(),
                args_json: r#"{"path":"src/lib.rs"}"#.into(),
                ok: true,
            },
            CourtEvent::ToolInvoked {
                task,
                tool: "run_tests".into(),
                args_json: "{}".into(),
                ok: true,
            },
            CourtEvent::ToolInvoked {
                task,
                tool: "staged_diff".into(),
                args_json: "{}".into(),
                ok: true,
            },
        ])
    })
    .unwrap();

    let ev_after_diff = test_evidence(s.court().task(task).unwrap(), s.history().unwrap());
    assert!(
        ev_after_diff.applicable,
        "只读 staged_diff 不得使先前通过的测试验功失效：{ev_after_diff}"
    );

    s.commit(|_| {
        Ok(vec![CourtEvent::ToolInvoked {
            task,
            tool: "revert_staged".into(),
            args_json: r#"{"path":"src/lib.rs"}"#.into(),
            ok: true,
        }])
    })
    .unwrap();

    let ev_after_revert = test_evidence(s.court().task(task).unwrap(), s.history().unwrap());
    assert!(
        !ev_after_revert.applicable,
        "revert_staged 变更了暂存区，先前测试验功必须失效：{ev_after_revert}"
    );

    let _ = std::fs::remove_dir_all(dir);
}
