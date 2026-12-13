use super::censor_debate::{TwoFiles, Writer};
use super::*;

#[test]
fn history_filters_by_task_official_kind_and_time() {
    assert_eq!(parse_time("2026-10-25", 0, 0), Ok(1_792_886_400));
    assert_eq!(
        parse_time("2026-10-25 14:30", 0, 8 * 3600),
        Ok(1_792_909_800)
    );
    assert_eq!(parse_time("2000-02-29T23:59", 0, 0), Ok(951_868_740));
    assert_eq!(parse_time("2h", 10_000, 0), Ok(10_000 - 7200));
    for bad in ["2026-13-01", "昨天", "2026-10", "5x", "-3h"] {
        assert!(parse_time(bad, 10_000, 0).is_err(), "{bad}");
    }
    assert_eq!(format_time(1_792_909_102, 8 * 3600), "2026-10-25 14:18");
    assert_eq!(parse_offset("-05:30"), Some(-(5 * 3600 + 1800)));
    assert_eq!(parse_offset("8"), None);

    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let first = session
        .issue(Department::Works, "一".into(), Seal::default())
        .unwrap()
        .id;
    let mut history = session.history().unwrap().to_vec();
    // 时辰由写入者记；内存事件簿不记，这里手工插入：开国无时辰，第一件在 1000 秒，第二件在 5000 秒。
    history.insert(history.len() - 1, CourtEvent::Clock(1000));
    history.push(CourtEvent::Clock(5000));
    history.push(CourtEvent::TaskAssigned {
        task: first,
        worker: AgentId(4),
        model: None,
    });
    history.push(CourtEvent::ModelUsage {
        task: first,
        usage: TokenUsage {
            input: 3,
            output: 4,
            cache_read: 0,
            cache_write: 0,
        },
        trace: Some("zy-abc".into()),
    });
    let entries = |filter: HistoryFilter| history_entries(&history, &filter).unwrap();
    let task = entries(HistoryFilter {
        task: Some(first),
        ..Default::default()
    });
    assert_eq!(
        task.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
        ["edict", "assigned", "usage"]
    );
    assert!(task[2].text.contains("trace zy-abc"), "{}", task[2].text);
    assert_eq!(task[0].seq + 2, task[1].seq, "时辰不单列，序号跳过");
    // 只取最后两条：序号与时辰照旧。
    let tail = entries(HistoryFilter {
        task: Some(first),
        limit: Some(2),
        ..Default::default()
    });
    assert_eq!(
        tail.iter().map(|e| (e.seq, e.at)).collect::<Vec<_>>(),
        task[1..].iter().map(|e| (e.seq, e.at)).collect::<Vec<_>>()
    );
    let worker = entries(HistoryFilter {
        agent: Some(AgentId(4)),
        ..Default::default()
    });
    assert!(
        worker.iter().any(|e| e.kind == "assigned") && worker.iter().all(|e| e.kind != "edict")
    );
    let since = entries(HistoryFilter {
        since: Some(2000),
        ..Default::default()
    });
    assert_eq!(since.len(), 2);
    let until = entries(HistoryFilter {
        until: Some(2000),
        ..Default::default()
    });
    assert_eq!(
        until.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
        ["edict"],
        "开国无时辰，按时间筛选不列出"
    );
    let err = history_entries(
        &history,
        &HistoryFilter {
            kind: Some("bogus".into()),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(err.contains("usage") && !err.contains("clock"), "{err}");
}

/// 常朝一轮，见史官记即退朝；返回复核与提示。
async fn watch_once<S: EventStore>(
    session: &mut Session<S>,
    scheduler: &Scheduler,
    options: &WatchOptions,
) -> Vec<String> {
    let cancel = CancelToken::new();
    let mut seen = Vec::new();
    let run = session.watch(
        scheduler,
        &DemoBackend,
        &cancel,
        options,
        |update| match update {
            WatchUpdate::Run(_) => {}
            WatchUpdate::Censured { task, .. } => seen.push(format!("复核#{}", task.0)),
            WatchUpdate::Notice(n) => seen.push(n),
            WatchUpdate::Neglect(n) => {
                seen.push(n);
                cancel.cancel();
            }
        },
    );
    tokio::time::timeout(Duration::from_secs(10), run)
        .await
        .expect("常朝应在史官记后退朝")
        .unwrap();
    seen
}

#[tokio::test]
async fn watch_runs_the_queue_censors_and_notes_a_neglectful_emperor() {
    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    for i in 0..NEGLECT_THRESHOLD {
        session
            .issue(Department::Works, format!("第{i}件"), Seal::default())
            .unwrap();
    }
    let scheduler = scheduler(ziyuan_runtime::DemoBackend);
    let options = WatchOptions {
        poll: Duration::from_millis(10),
        censor: Some(std::env::temp_dir()),
    };
    // 一轮常朝：御史空缺只提示一次；十件都办完、无人评定，史官记万历故事后退朝。
    let seen = watch_once(&mut session, &scheduler, &options).await;
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(
        seen[0].contains("左都御史空缺") && seen[1].contains("10 件留中"),
        "{seen:?}"
    );
    assert!(session.court().open_tasks().is_empty());

    // 任命御史后，新入队的一件办完即自动复核。
    let censor = session
        .recruit(Some("御史".into()), Department::Justice)
        .unwrap();
    session.appoint(censor, Office::Censor).unwrap();
    let task = session
        .issue(Department::Works, "再一件".into(), Seal::default())
        .unwrap()
        .id;
    let seen = watch_once(&mut session, &scheduler, &options).await;
    assert_eq!(seen[0], format!("复核#{}", task.0), "{seen:?}");
    assert!(seen[1].contains("11 件留中"), "{seen:?}");
    assert!(session.court().task(task).unwrap().censure.is_some());
}

#[tokio::test]
async fn hunks_are_numbered_across_files_and_can_be_rejected_one_by_one() {
    let root = std::env::temp_dir().join(format!(
        "ziyuan-app-hunks-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let original: String = (1..=20).map(|i| format!("l{i}\n")).collect();
    std::fs::write(root.join("a.txt"), &original).unwrap();
    // 落盘后进 git：工作区里另有一处无关的改动。没装 git 的环境跳过提交这一段。
    let has_git = std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    if has_git {
        git(&["init", "-q"]);
        git(&["config", "user.name", "紫垣测试"]);
        git(&["config", "user.email", "test@ziyuan.invalid"]);
        git(&["config", "commit.gpgsign", "false"]);
        std::fs::write(root.join("c.txt"), "c\n").unwrap();
        git(&["add", "a.txt", "c.txt"]);
        git(&["commit", "-q", "-m", "init"]);
        std::fs::write(root.join("c.txt"), "皇帝自己改的\n").unwrap();
    }
    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let write = Seal {
        capabilities: [Capability::WriteFile].into(),
        scope: vec![".".into()],
        mcp: Default::default(),
    };
    let task = session
        .issue(Department::Works, "改两处".into(), write)
        .unwrap()
        .id;
    run_all(&mut session, &scheduler(TwoFiles(original.clone()))).await;

    // 审计只记摘要，全文只在奏本里。
    let audit = session
        .history()
        .unwrap()
        .iter()
        .find_map(|e| match e {
            CourtEvent::ToolInvoked { args_json, .. } => Some(args_json.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        audit.contains("20 行") && audit.contains("全文见奏本") && !audit.contains("L18"),
        "{audit}"
    );
    let files = session
        .court()
        .task(task)
        .unwrap()
        .changes
        .clone()
        .unwrap()
        .files;
    let diffs = render_diffs(&files);
    assert!(
        diffs[0].contains("@@ 第 1 段 · 原第 1 行 @@\n l1\n-l2\n+L2\n"),
        "{}",
        diffs[0]
    );
    assert!(
        diffs[0].contains("@@ 第 2 段 · 原第 15 行 @@"),
        "{}",
        diffs[0]
    );
    assert!(
        diffs[1].contains("@@ 第 3 段 · 原第 1 行 @@\n+b\n"),
        "{}",
        diffs[1]
    );

    let err = |skipped: Vec<u32>, session: &mut Session<&mut MemoryEventLog>| {
        session
            .apply_changes(task, &root, skipped)
            .unwrap_err()
            .to_string()
    };
    assert!(err(vec![4], &mut session).contains("没有第 4 段"));
    assert!(err(vec![3, 1, 2], &mut session).contains("请直接驳回"));
    // 驳回第 1 段（a.txt 前一处）与第 3 段（新建 b.txt）：只写入 a.txt 后一处。
    session.apply_changes(task, &root, vec![3, 1, 3]).unwrap();
    let expected = original.replace("l18\n", "L18\n");
    assert_eq!(
        std::fs::read_to_string(root.join("a.txt")).unwrap(),
        expected
    );
    assert!(!root.join("b.txt").exists());
    let changes = session.court().task(task).unwrap().changes.clone().unwrap();
    assert_eq!(changes.skipped, [1, 3]);
    let last = session.history().unwrap().last().unwrap().clone();
    assert!(
        describe_event(&last).contains("驳回第 1、3 段"),
        "{}",
        describe_event(&last)
    );

    // 只提交本诏令落盘的 a.txt；c.txt 的改动留在工作区。
    if !has_git {
        std::fs::remove_dir_all(root).unwrap();
        return;
    }
    let made = session.commit_applied(task, &root).unwrap();
    assert_eq!(made.vcs, "git");
    assert_eq!(
        git(&["show", "--name-only", "--format=", "HEAD"]),
        "a.txt\n"
    );
    // 受管写入在项目里建了 `.ziyuan`（世代号、写锁与恢复记录），与 git 无关，不算工作区改动。
    assert_eq!(
        git(&["status", "--porcelain"]).replace("?? .ziyuan/\n", ""),
        " M c.txt\n"
    );
    let message = git(&["log", "-1", "--format=%B"]);
    assert!(
        message.starts_with("紫垣诏令 #1：改两处\n")
            && message.contains("经皇帝准奏：1 个文件，驳回第 1、3 段")
            && message.contains("Ziyuan-Edict: 1"),
        "{message}"
    );
    assert!(
        made.id
            .starts_with(git(&["rev-parse", "--short=12", "HEAD"]).trim())
    );
    // 提交后中断、重试：认出已有提交，不再提交一次。
    let head = git(&["rev-parse", "HEAD"]);
    assert_eq!(session.commit_applied(task, &root).unwrap(), made);
    assert_eq!(git(&["rev-parse", "HEAD"]), head);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn works_changes_are_proposed_then_applied_or_discarded_by_the_emperor() {
    // 与其他测试共用同一个临时目录时，别的测试进程留下的受管写入记录会让本测试写不进去：
    // 用只属于本次调用的目录名，并清掉上次（多半是失败时）留下的残骸。
    static NEXT_TEMP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "ziyuan-app-changes-{}-{}",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("README.md"), "old\nkeep\n").unwrap();
    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let write = Seal {
        capabilities: [Capability::ReadFile, Capability::WriteFile].into(),
        scope: vec![".".into()],
        mcp: Default::default(),
    };
    // 动土木之权唯工部可授。
    assert!(matches!(
        session.issue(Department::Revenue, "README.md".into(), write.clone()),
        Err(AppError::Governance(GovernanceError::WorksOnly(
            Capability::WriteFile
        )))
    ));
    let edit = session
        .issue(Department::Works, "README.md".into(), write.clone())
        .unwrap()
        .id;
    let create = session
        .issue(Department::Works, "docs/新.md".into(), write)
        .unwrap()
        .id;
    let backend = ziyuan_runtime::AgentBackend::new(Box::new(Writer), root.clone(), 4);
    run_all(&mut session, &scheduler(backend)).await;

    // 执行后项目不变；改动在回奏之前呈报。
    assert_eq!(
        std::fs::read_to_string(root.join("README.md")).unwrap(),
        "old\nkeep\n"
    );
    let history = session.history().unwrap();
    let position = |f: &dyn Fn(&CourtEvent) -> bool| history.iter().position(f).unwrap();
    assert!(
        position(&|e| matches!(e, CourtEvent::ChangesProposed { task, .. } if *task == edit))
            < position(&|e| matches!(e, CourtEvent::TaskCompleted { task, .. } if *task == edit))
    );
    let changes = session.court().task(edit).unwrap().changes.clone().unwrap();
    assert_eq!(changes.state, ziyuan_governance::ChangeState::Proposed);
    let diff = render_diffs(&changes.files).remove(0);
    assert!(
        diff.contains("-old\n+new\n") && diff.contains("--- a/README.md"),
        "{diff}"
    );
    assert!(diff.ends_with("+new\n keep\n"), "{diff}");

    // 审阅的版本须与记下的改动相符：页面来自别处（版本不符）则一处也不写。
    let version = crate::changes_version(&changes.files);
    assert!(version.starts_with("sha256:") && version.len() == 7 + 64);
    assert_eq!(
        crate::base_hash(&changes.files[0]).unwrap(),
        // printf 'old\nkeep\n' | sha256sum
        "sha256:93862b8f30e3b375e8a4ebfc514bab781f8e817fb28cc8e6774c4d116e73f0cd"
    );
    // 改后内容不同，版本也不同；只看原文的 base_hash 不变。
    let mut other = changes.files.clone();
    other[0].after.push('!');
    assert_ne!(crate::changes_version(&other), version);
    assert_eq!(
        crate::base_hash(&other[0]),
        crate::base_hash(&changes.files[0])
    );
    let err = session
        .apply_reviewed(edit, &root, Vec::new(), Some("sha256:00"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("版本不符"), "{err}");
    assert_eq!(
        std::fs::read_to_string(root.join("README.md")).unwrap(),
        "old\nkeep\n"
    );
    // 预览后原文被别处改动：标为原文已变，准奏被拒；改回后照常。
    assert_eq!(crate::stale_files(&root, &changes.files), [false]);
    std::fs::write(root.join("README.md"), "他人改动\n").unwrap();
    assert_eq!(crate::stale_files(&root, &changes.files), [true]);
    let err = session
        .apply_reviewed(edit, &root, Vec::new(), Some(&version))
        .unwrap_err()
        .to_string();
    assert!(err.contains("已被改动"), "{err}");
    // 被拒时一处也不写，也不留恢复记录（工作区此后仍可写）。
    assert_eq!(
        std::fs::read_to_string(root.join("README.md")).unwrap(),
        "他人改动\n"
    );
    let workspace = ziyuan_storage::Workspace::open(&root).unwrap();
    assert!(workspace.pending_record().unwrap().is_none());
    assert!(workspace.ensure_writable().is_ok());
    assert_eq!(workspace.generation().unwrap(), 0);
    std::fs::write(root.join("README.md"), "old\nkeep\n").unwrap();

    session
        .apply_reviewed(edit, &root, Vec::new(), Some(&version))
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("README.md")).unwrap(),
        "new\nkeep\n"
    );
    assert!(matches!(
        session.apply_changes(edit, &root, Vec::new()),
        Err(AppError::Governance(GovernanceError::NoPendingChanges(_)))
    ));
    session.discard_changes(create).unwrap();
    assert!(!root.join("docs").exists());
    let state = session
        .court()
        .task(create)
        .unwrap()
        .changes
        .as_ref()
        .unwrap()
        .state;
    assert_eq!(state, ziyuan_governance::ChangeState::Discarded);
    std::fs::remove_dir_all(root).unwrap();
}

/// 回奏引用若干文件位置并报告测试通过；复核时以 `censor_reply` 作答（`None` 则不可用）。
struct Cited {
    censor_reply: Option<&'static str>,
}
impl WorkerBackend for Cited {
    fn execute(&self, _job: &Job, hooks: &dyn ExecutionHooks) -> Result<String, BoxError> {
        hooks.tool_invoked("run_tests", "{}", false);
        hooks.tool_invoked("run_tests", "{}", true);
        Ok(
                "见 `src/lib.rs:2`、src/lib.rs:9 与 ./missing.rs，通读 src/lib.rs；和/或 e.g. v0.2.0、std::fs、.env"
                    .into(),
            )
    }
    fn complete(
        &self,
        _model: Option<&str>,
        _system: &str,
        user: &str,
    ) -> Result<(String, TokenUsage), BoxError> {
        assert!(user.contains("src/lib.rs:9 查无实据（行号越界）"), "{user}");
        let reply = self.censor_reply.ok_or("无模型")?;
        Ok((
            reply.into(),
            TokenUsage {
                input: 10,
                output: 2,
                cache_read: 0,
                cache_write: 0,
            },
        ))
    }
}

#[tokio::test]
async fn test_evidence_keeps_history_but_refuses_stale_success() {
    struct Sequence(&'static [(&'static str, bool)]);
    impl WorkerBackend for Sequence {
        fn execute(&self, _: &Job, hooks: &dyn ExecutionHooks) -> Result<String, BoxError> {
            for (tool, ok) in self.0 {
                hooks.tool_invoked(tool, "{}", *ok);
            }
            hooks.changes_proposed(vec![
                FileChange {
                    path: "a.txt".into(),
                    before: Some("old\n".into()),
                    after: "new\n".into(),
                    deleted: false,
                },
                FileChange {
                    path: "b.txt".into(),
                    before: Some("old\n".into()),
                    after: "new\n".into(),
                    deleted: false,
                },
            ]);
            Ok("改毕".into())
        }
    }
    let root =
        std::env::temp_dir().join(format!("ziyuan-evidence-freshness-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for name in ["a.txt", "b.txt"] {
        std::fs::write(root.join(name), "old\n").unwrap();
    }
    for (calls, last, applicable) in [
        (
            &[("write_file", true), ("run_tests", true)][..],
            Some(true),
            true,
        ),
        (
            &[("run_tests", true), ("write_file", true)][..],
            Some(true),
            false,
        ),
        (
            &[("run_tests", true), ("write_file", false)][..],
            Some(true),
            true,
        ),
        (
            &[("run_tests", true), ("run_tests", false)][..],
            Some(false),
            true,
        ),
        (&[("write_file", true)][..], None, false),
    ] {
        let mut store = MemoryEventLog::default();
        let mut session = Session::found(&mut store).unwrap();
        let censor = session.recruit(None, Department::Justice).unwrap();
        session.appoint(censor, Office::Censor).unwrap();
        let task = session
            .issue(
                Department::Works,
                "修改".into(),
                Seal {
                    capabilities: [Capability::WriteFile, Capability::RunTests].into(),
                    ..Seal::default()
                },
            )
            .unwrap()
            .id;
        // 上次执行在测试成功后中断；重新指派不能借用上一尝试的通过记录。
        let worker = session
            .court()
            .route(&session.court().task(task).unwrap().edict)
            .unwrap()
            .worker;
        drop(session);
        let count = store.load().unwrap().len();
        store
            .append(
                count,
                &[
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
                ],
            )
            .unwrap();
        let mut session = Session::open(&mut store).unwrap();
        run_all(&mut session, &scheduler(Sequence(calls))).await;
        let tests = test_evidence(
            session.court().task(task).unwrap(),
            session.history().unwrap(),
        );
        assert_eq!((tests.last_result, tests.applicable), (last, applicable));
        let verdict = session.censor(task, &root, &DemoBackend).unwrap();
        assert_eq!(
            verdict == CensorVerdict::Endorsed,
            last == Some(true) && applicable
        );
        assert_eq!(
            session
                .court()
                .task(task)
                .unwrap()
                .censure
                .as_ref()
                .unwrap()
                .evidence
                .tests,
            last
        );
        if applicable && last == Some(true) {
            session.apply_changes(task, &root, vec![2]).unwrap();
            let tests = test_evidence(
                session.court().task(task).unwrap(),
                session.history().unwrap(),
            );
            assert_eq!((tests.last_result, tests.applicable), (Some(true), false));
            assert!(tests.to_string().contains("逐段准奏"));
            assert_eq!(
                std::fs::read_to_string(root.join("a.txt")).unwrap(),
                "new\n"
            );
            assert_eq!(
                std::fs::read_to_string(root.join("b.txt")).unwrap(),
                "old\n"
            );
            for name in ["a.txt", "b.txt"] {
                std::fs::write(root.join(name), "old\n").unwrap();
            }
        }
        drop(session);
        let reopened = Session::open(&mut store).unwrap();
        let tests = test_evidence(
            reopened.court().task(task).unwrap(),
            reopened.history().unwrap(),
        );
        assert_eq!(tests.last_result, last);
        assert_eq!(tests.applicable, applicable && last != Some(true));
        let selected = reopened.test_evidence_for(&[task]).unwrap();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[&task], tests);
        assert!(reopened.test_evidence_for(&[]).unwrap().is_empty());
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn censorate_checks_evidence_and_kaocheng_grades_officials() {
    let root = std::env::temp_dir().join(format!("ziyuan-app-censor-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "a\nb\nc\n").unwrap();
    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    for text in ["一", "二"] {
        session
            .issue(Department::Works, text.into(), Seal::default())
            .unwrap();
    }
    let endorse = Cited {
        censor_reply: Some("经查属实，予以背书。\n然 missing.rs 并不存在，不宜弹劾。"),
    };
    run_all(&mut session, &scheduler(Cited { censor_reply: None })).await;
    let handler = session.court().task(TaskId(1)).unwrap().handler().unwrap();

    assert!(matches!(
        session.censor(TaskId(1), &root, &endorse),
        Err(AppError::Governance(GovernanceError::Vacant(
            Office::Censor
        )))
    ));
    let censor = session.recruit(None, Department::Justice).unwrap();
    session.appoint(censor, Office::Censor).unwrap();
    // 计入三处（越界的行号与不存在的文件各一处查无实据；只提文件名不计），最近一次测试通过。
    assert_eq!(
        session.censor(TaskId(1), &root, &endorse).unwrap(),
        CensorVerdict::Endorsed
    );
    let censure = session
        .court()
        .task(TaskId(1))
        .unwrap()
        .censure
        .clone()
        .unwrap();
    let expected = Evidence {
        cited: 3,
        missing: 2,
        tests: Some(true),
    };
    assert_eq!((censure.evidence, censure.usage.total()), (expected, 12));
    // 模型不可用：按证据例——引用有查无实据者，弹劾。
    let unavailable = Cited { censor_reply: None };
    assert_eq!(
        session.censor(TaskId(2), &root, &unavailable).unwrap(),
        CensorVerdict::Impeached
    );
    assert!(
        session
            .court()
            .task(TaskId(2))
            .unwrap()
            .censure
            .as_ref()
            .unwrap()
            .note
            .contains("按证据例弹劾")
    );
    assert!(matches!(
        session.censor(TaskId(2), &root, &unavailable),
        Err(AppError::Governance(GovernanceError::AlreadyCensured(_)))
    ));
    let record = session.court().service_record(handler);
    assert_eq!(
        (record.endorsed, record.impeached, record.verified),
        (1, 1, 0)
    );
    // 背书 1 − 弹劾 1，两件待评定：平常。复核的 token 不算承办用量。
    assert_eq!(kaocheng_grade(&record), "平常");
    assert_eq!(
        execution_usage(session.court().task(TaskId(1)).unwrap()).total(),
        0
    );
    let report = kaocheng_report(session.court());
    assert!(
        report.contains("谁来考丞相") && report.contains("—— 平常"),
        "{report}"
    );
    assert!(
        report.contains("左都御史") && report.contains("—— 无事可考"),
        "{report}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn citation_parsing_and_censure_verdicts() {
    let found = citations(
        "改了 crates/a/lib.rs:12-20，见 README.md；Cargo.toml:3，和/或 e.g. 0.3.0 v0.2 https://x.io/a lib.rs:0 ../x.rs /etc/passwd .git/config",
    );
    let paths: Vec<_> = found.iter().map(|(p, l)| (p.as_str(), *l)).collect();
    assert_eq!(
        paths,
        [
            ("crates/a/lib.rs", Some((12, 20))),
            ("README.md", None),
            ("Cargo.toml", Some((3, 3))),
            ("../x.rs", None),
        ]
    );
    assert_eq!(
        parse_censure("背书。此前有人欲弹劾"),
        Some(CensorVerdict::Endorsed)
    );
    assert_eq!(
        parse_censure("臣以为当弹劾，不当背书"),
        Some(CensorVerdict::Impeached)
    );
    assert_eq!(parse_censure("待查"), None);
}

/// 记下每件作业的诏令内容与工具；拆分时给出固定方案。
#[derive(Clone, Default)]
pub(super) struct Planner(pub(super) Arc<std::sync::Mutex<Vec<Recorded>>>);
/// 一件作业的诏令内容与所授工具。
pub(super) type Recorded = (String, Vec<Capability>);
impl WorkerBackend for Planner {
    fn execute(&self, job: &Job, _hooks: &dyn ExecutionHooks) -> Result<String, BoxError> {
        let tools = job.edict.seal.capabilities.iter().copied().collect();
        self.0.lock().unwrap().push((job.edict.text.clone(), tools));
        Ok(format!(
            "{}办妥：{}",
            job.actor.name,
            job.edict.text.lines().next().unwrap()
        ))
    }
    fn complete(
        &self,
        _model: Option<&str>,
        _system: &str,
        user: &str,
    ) -> Result<(String, TokenUsage), BoxError> {
        // 尚书不在候选之列；即便模型把汇总派给尚书 #2，也会被略去。
        assert!(
            user.contains("#11 ") && !user.contains("工部尚书"),
            "{user}"
        );
        let plan =
            "拟分两件：\n1. #4：查 storage\n- ＃11：查 runtime\n#2：汇总\n#9\n说明：按 crate 分";
        Ok((
            plan.into(),
            TokenUsage {
                input: 5,
                output: 2,
                cache_read: 0,
                cache_write: 0,
            },
        ))
    }
}
