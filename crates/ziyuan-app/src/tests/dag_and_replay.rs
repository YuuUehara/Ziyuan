use super::works_review::Planner;
use super::*;

#[tokio::test]
async fn minister_splits_an_edict_and_summarizes_the_subtasks() {
    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let clerk = session.recruit(None, Department::Works).unwrap();
    session
        .appoint(clerk, Office::Clerk(Department::Works))
        .unwrap();
    assert_eq!(clerk, AgentId(11));
    let seal = Seal {
        capabilities: [Capability::ReadFile, Capability::WriteFile].into(),
        scope: vec![".".into()],
        mcp: Default::default(),
    };
    let parent = session
        .issue(Department::Works, "查全库".into(), seal)
        .unwrap()
        .id;

    // 演示后端不调用模型：拆不了，也不留记录。
    let before = session.history().unwrap().len();
    assert!(matches!(
        session.plan_split(parent, &DemoBackend),
        Err(AppError::Governance(GovernanceError::InvalidSplit(_)))
    ));
    assert_eq!(session.history().unwrap().len(), before);
    let planner = Planner::default();
    assert_eq!(
        session.plan_split(parent, &planner).unwrap(),
        [TaskId(2), TaskId(3)]
    );
    let split = session.court().task(parent).unwrap().split.clone().unwrap();
    assert_eq!(
        (split.note.as_str(), split.usage.total()),
        ("按 crate 分", 7)
    );

    session
        .run_open(&scheduler(planner.clone()), &CancelToken::new(), |_| {})
        .await
        .unwrap();
    let court = session.court();
    let handler = |id: u64| court.task(TaskId(id)).unwrap().handler();
    assert_eq!(
        [handler(1), handler(2), handler(3)],
        [Some(AgentId(2)), Some(AgentId(4)), Some(AgentId(11))]
    );
    // 子诏令照常持写权；汇总在子诏令之后，内容附各份回奏，且只留只读工具。
    let jobs = planner.0.lock().unwrap().clone();
    assert_eq!(jobs.len(), 3);
    assert!(
        jobs[..2]
            .iter()
            .all(|(_, tools)| tools.contains(&Capability::WriteFile))
    );
    let (summary, tools) = &jobs[2];
    assert!(summary.starts_with("原诏令：查全库"), "{summary}");
    assert!(
        summary.contains("子诏令 #3（") && summary.contains("办妥：查 runtime"),
        "{summary}"
    );
    assert_eq!(tools, &[Capability::ReadFile]);
    assert_eq!(execution_usage(court.task(parent).unwrap()).total(), 0);

    // 御定分办，撤销原诏令时子诏令一并撤销。
    let next = session
        .issue(Department::Works, "再查".into(), Seal::default())
        .unwrap()
        .id;
    let plan = vec![(AgentId(4), "甲".into()), (AgentId(4), "乙".into())];
    let subs = session.split(next, plan).unwrap();
    assert_eq!(
        session
            .court()
            .task(next)
            .unwrap()
            .split
            .as_ref()
            .unwrap()
            .note,
        "御定分办"
    );
    session.cancel(next).unwrap();
    for id in [next].iter().chain(&subs) {
        assert_eq!(
            session.court().task(*id).unwrap().status,
            TaskStatus::Cancelled
        );
    }
}

#[tokio::test]
async fn write_splits_run_serially_and_upstream_failure_blocks_the_rest() {
    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let seal = Seal {
        capabilities: [Capability::ReadFile, Capability::WriteFile].into(),
        scope: vec![".".into()],
        mcp: Default::default(),
    };
    let parent = session
        .issue(Department::Works, "改全库".into(), seal.clone())
        .unwrap()
        .id;
    let subs = session
        .split(
            parent,
            vec![(AgentId(4), "改甲".into()), (AgentId(4), "改乙".into())],
        )
        .unwrap();
    // 写子诏令查阅范围重叠：自动串行，后一件待前一件。
    let court = session.court();
    let second = court.task(subs[1]).unwrap();
    assert_eq!(second.dag.as_ref().unwrap().dependencies, [subs[0]]);
    assert_eq!(court.blocked_by(second), Some(subs[0]));

    let planner = Planner::default();
    session
        .run_open(&scheduler(planner.clone()), &CancelToken::new(), |_| {})
        .await
        .unwrap();
    let jobs = planner.0.lock().unwrap().clone();
    assert_eq!(jobs.len(), 3, "两件子诏令依序承办，末了尚书汇总");
    assert!(
        jobs[1].0.contains("上游子诏令的回奏") && jobs[1].0.contains("办妥：改甲"),
        "{}",
        jobs[1].0
    );
    for id in [parent].into_iter().chain(subs.iter().copied()) {
        assert!(matches!(
            session.court().task(id).unwrap().status,
            TaskStatus::Completed { .. }
        ));
    }

    // 上游失败：下游受阻不调度；撤销后尚书照旧汇总。
    let next = session
        .issue(Department::Works, "再改".into(), seal)
        .unwrap()
        .id;
    let subs = session
        .split(
            next,
            vec![(AgentId(4), "改丙".into()), (AgentId(4), "改丁".into())],
        )
        .unwrap();
    session
        .run_open(&scheduler(Broken), &CancelToken::new(), |_| {})
        .await
        .unwrap();
    let court = session.court();
    assert!(matches!(
        court.task(subs[0]).unwrap().status,
        TaskStatus::Failed { .. }
    ));
    let blocked = court.task(subs[1]).unwrap();
    assert_eq!(blocked.status, TaskStatus::Pending);
    assert_eq!(court.blocked_by(blocked), Some(subs[0]));
    assert!(court.runnable_tasks().is_empty());
    let direct_planner = Planner::default();
    session
        .run(
            &[subs[1]],
            &scheduler(direct_planner.clone()),
            &CancelToken::new(),
            |_| {},
        )
        .await
        .unwrap();
    assert!(direct_planner.0.lock().unwrap().is_empty());
    assert_eq!(
        session.court().task(subs[1]).unwrap().status,
        TaskStatus::Pending
    );
    session.cancel(subs[1]).unwrap();
    let summary_planner = Planner::default();
    session
        .run_open(
            &scheduler(summary_planner.clone()),
            &CancelToken::new(),
            |_| {},
        )
        .await
        .unwrap();
    let summary = summary_planner.0.lock().unwrap().clone();
    assert_eq!(summary.len(), 1, "只余尚书汇总一件");
    assert!(
        summary[0].0.contains("失败：模型不可用") && summary[0].0.contains("已撤销"),
        "{}",
        summary[0].0
    );
    assert!(matches!(
        session.court().task(next).unwrap().status,
        TaskStatus::Completed { .. }
    ));
}

#[tokio::test]
async fn dag_artifacts_are_included_in_downstream_and_summary_prompts() {
    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let parent = session
        .issue(Department::Works, "汇总产出".into(), Seal::default())
        .unwrap()
        .id;
    let node = |task, dependencies, artifact: &str| DagNode {
        task: TaskId(task),
        dependencies,
        attempts: None,
        deadline: None,
        budget: None,
        artifact: Some(artifact.into()),
        approval_required: false,
        idempotency_key: None,
    };
    session
        .commit(|court| {
            court.propose_split_dag(
                parent,
                vec![(AgentId(4), "先盘点".into()), (AgentId(4), "再复核".into())],
                "御定分办".into(),
                None,
                TokenUsage::default(),
                vec![
                    node(TaskId(2).0, Vec::new(), "storage-report.json"),
                    node(TaskId(3).0, vec![TaskId(2)], "verification.txt"),
                ],
            )
        })
        .unwrap();

    let planner = Planner::default();
    session
        .run_open(&scheduler(planner.clone()), &CancelToken::new(), |_| {})
        .await
        .unwrap();
    let jobs = planner.0.lock().unwrap().clone();
    assert_eq!(jobs.len(), 3);
    assert!(
        jobs[0].0.contains("约定产出：storage-report.json"),
        "{}",
        jobs[0].0
    );
    assert!(
        jobs[1].0.contains("上游子诏令的回奏")
            && jobs[1].0.contains("办妥：先盘点")
            && jobs[1].0.contains("约定产出：verification.txt"),
        "{}",
        jobs[1].0
    );
    assert!(
        jobs[2].0.contains("子诏令 #2")
            && jobs[2].0.contains("storage-report.json")
            && jobs[2].0.contains("子诏令 #3")
            && jobs[2].0.contains("verification.txt"),
        "{}",
        jobs[2].0
    );
}

#[tokio::test]
async fn dag_deadline_and_attempt_limits_fail_instead_of_assigning() {
    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let parent = session
        .issue(Department::Works, "限时办".into(), Seal::default())
        .unwrap()
        .id;
    let node = |task: u64, attempts: Option<u32>, deadline: Option<u64>| DagNode {
        task: TaskId(task),
        dependencies: Vec::new(),
        attempts,
        deadline,
        budget: None,
        artifact: None,
        approval_required: false,
        idempotency_key: None,
    };
    // 皇帝排程：#2 限期已过；#3 只许一次尝试，且已用于中断前的一回。
    session
        .commit(|court| {
            court.propose_split_dag(
                parent,
                vec![(AgentId(4), "甲".into()), (AgentId(4), "乙".into())],
                "御定分办".into(),
                None,
                TokenUsage::default(),
                vec![node(2, None, Some(now() - 1)), node(3, Some(1), None)],
            )
        })
        .unwrap();
    session
        .commit(|_| {
            Ok(vec![CourtEvent::TaskAssigned {
                task: TaskId(3),
                worker: AgentId(4),
                model: None,
            }])
        })
        .unwrap();
    session
        .run_open(&scheduler(Planner::default()), &CancelToken::new(), |_| {})
        .await
        .unwrap();
    let reason = |id: u64| match &session.court().task(TaskId(id)).unwrap().status {
        TaskStatus::Failed { reason, .. } => reason.clone(),
        other => panic!("#{id} 应失败，实为 {other:?}"),
    };
    assert!(reason(2).contains("期限已过"), "{}", reason(2));
    assert!(reason(3).contains("尝试次数已尽"), "{}", reason(3));
    // 两件子诏令既结，尚书照旧汇总。
    assert!(matches!(
        session.court().task(parent).unwrap().status,
        TaskStatus::Completed { .. }
    ));
}
/// 调用一次工具后失败。
struct Broken;
impl WorkerBackend for Broken {
    fn execute(&self, _job: &Job, hooks: &dyn ExecutionHooks) -> Result<String, BoxError> {
        hooks.tool_invoked("read_file", r#"{"path":"x"}"#, false);
        Err("模型不可用".into())
    }
}

#[tokio::test]
async fn failures_cancellations_and_tool_audit_are_recorded() {
    let mut store = MemoryEventLog::default();
    let mut session = Session::found(&mut store).unwrap();
    let failing = session
        .issue(Department::Works, "会失败".into(), Seal::default())
        .unwrap();
    let cancelled = session
        .issue(Department::Works, "撤销".into(), Seal::default())
        .unwrap();
    session.cancel(cancelled.id).unwrap();
    assert!(session.cancel(cancelled.id).is_err(), "不能重复撤销");

    let reports = run_all(&mut session, &scheduler(Broken)).await;
    assert_eq!(reports.len(), 1, "已撤销的诏令不再运行");
    assert_eq!(reports[0].outcome, Outcome::Failed("模型不可用".into()));
    drop(session);

    let reopened = Session::open(&mut store).unwrap();
    let court = reopened.court();
    assert_eq!(
        court.task(failing.id).unwrap().status,
        TaskStatus::Failed {
            worker: Some(AgentId(4)),
            reason: "模型不可用".into()
        }
    );
    assert_eq!(
        court.task(cancelled.id).unwrap().status,
        TaskStatus::Cancelled
    );
    let tail: Vec<_> = reopened
        .history()
        .unwrap()
        .iter()
        .rev()
        .take(3)
        .rev()
        .cloned()
        .collect();
    assert_eq!(
        tail,
        [
            CourtEvent::TaskAssigned {
                task: failing.id,
                worker: AgentId(4),
                model: None,
            },
            CourtEvent::ToolInvoked {
                task: failing.id,
                tool: "read_file".into(),
                args_json: r#"{"path":"x"}"#.into(),
                ok: false
            },
            CourtEvent::TaskFailed {
                task: failing.id,
                reason: "模型不可用".into()
            },
        ]
    );
}

#[test]
fn huidian_resumes_replay_and_is_rebuilt_when_unusable() {
    let root = temp_root("huidian");
    let mut session = Session::found(EventLog::new(&root)).unwrap();
    let before = session
        .issue(Department::Works, "修会典前".into(), Seal::default())
        .unwrap();
    // 时辰不改变朝廷状态，用来凑够条数。
    let mut log = EventLog::new(&root);
    let len = log.load().unwrap().len();
    log.append(len, &vec![CourtEvent::Clock(7); HUIDIAN_EVERY])
        .unwrap();
    let huidian = root.join(".ziyuan/huidian");
    assert!(!huidian.exists());

    // 够数即修：打开时修成，史官记之。
    let mut opened = Session::open(EventLog::new(&root)).unwrap();
    let note = opened.take_chronicle().unwrap();
    assert!(note.contains("大明会典") && note.contains(&(len + HUIDIAN_EVERY).to_string()));
    assert!(huidian.exists());
    let after = opened
        .issue(Department::Works, "修会典后".into(), Seal::default())
        .unwrap();
    assert_eq!(opened.take_chronicle(), None, "未满 HUIDIAN_EVERY 条不重修");

    // 从会典接着回放：与从头回放的状态相同，会典之后写的事件都在。
    let resumed = Session::open(EventLog::new(&root)).unwrap();
    let full = EventLog::new(&root).load().unwrap();
    assert_eq!(resumed.event_count(), full.len());
    assert_eq!(
        state(resumed.court()),
        state(&Court::replay(&full).unwrap())
    );
    assert!(resumed.court().task(before.id).is_some() && resumed.court().task(after.id).is_some());
    assert!(
        resumed.history.get().is_none(),
        "从会典打开，未读整本事件簿"
    );
    // 复核只读该件诏令的事件，也不读入整本事件簿。
    assert_eq!(resumed.task_events(before.id).unwrap(), []);
    assert!(resumed.history.get().is_none());
    // 起居注按需读入整本事件簿。
    assert_eq!(resumed.history().unwrap(), full.as_slice());

    // 他版所修、内容损坏：都不沿用，以事件簿为准，并重修。
    let text = std::fs::read_to_string(&huidian).unwrap();
    let (header, body) = text.split_once('\n').unwrap();
    let tag = huidian_tag();
    for (case, content) in [
        (
            "他版",
            format!("{}\n{body}", header.replacen(&tag, "v0.0.1", 1)),
        ),
        ("损坏", format!("{header}\n{{\"clock\":null}}")),
    ] {
        std::fs::write(&huidian, content).unwrap();
        let mut reopened = Session::open(EventLog::new(&root)).unwrap();
        let note = reopened.take_chronicle().unwrap();
        assert!(
            note.contains("会典与祖制不符") && note.contains("敕修"),
            "{case}: {note}"
        );
        assert_eq!(
            state(reopened.court()),
            state(&Court::replay(&full).unwrap()),
            "{case}"
        );
        let mut again = Session::open(EventLog::new(&root)).unwrap();
        assert_eq!(again.take_chronicle(), None, "{case}：已重修，下次直接用");
    }

    // 事件簿换了一本（删去重建）：旧会典对不上，不得拿来冒充新朝廷。
    std::fs::remove_file(root.join(".ziyuan/court.log")).unwrap();
    let founded = Session::found(EventLog::new(&root)).unwrap();
    let mut reopened = Session::open(EventLog::new(&root)).unwrap();
    assert!(
        reopened
            .take_chronicle()
            .unwrap()
            .contains("会典与祖制不符")
    );
    assert_eq!(state(reopened.court()), state(founded.court()));
    assert!(reopened.court().task(before.id).is_none());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn stale_session_reproposes_on_fresh_state() {
    let root = temp_root("stale");
    let mut a = Session::found(EventLog::new(&root)).unwrap();
    let mut b = Session::open(EventLog::new(&root)).unwrap();
    let first = a
        .issue(Department::Works, "甲".into(), Seal::default())
        .unwrap();
    // b 尚未看到 #1；若不重新提议，会再次分配 #1 并写坏事件簿。
    let second = b
        .issue(Department::Works, "乙".into(), Seal::default())
        .unwrap();
    assert_eq!((first.id, second.id), (TaskId(1), TaskId(2)));
    let recruited = a.recruit(Some("新工".into()), Department::Works).unwrap();
    assert_eq!(recruited, AgentId(11));

    let reopened = Session::open(EventLog::new(&root)).unwrap();
    assert_eq!(reopened.court().open_tasks(), [TaskId(1), TaskId(2)]);
    assert!(reopened.court().agent(recruited).is_some());
    assert!(matches!(
        Session::found(EventLog::new(&root)),
        Err(AppError::AlreadyFounded)
    ));
    // 增量刷新得到与重新打开相同的状态。
    b.reload().unwrap();
    assert_eq!(b.history().unwrap(), reopened.history().unwrap());
    assert!(b.court().agent(recruited).is_some());
    // 事件簿被删掉重建：刷新时从头重放。
    std::fs::remove_dir_all(root.join(".ziyuan")).unwrap();
    let mut fresh = Session::found(EventLog::new(&root)).unwrap();
    fresh.reform(GovernanceMode::Cabinet).unwrap();
    b.reload().unwrap();
    assert_eq!(b.history().unwrap(), fresh.history().unwrap());
    assert_eq!(b.court().mode(), GovernanceMode::Cabinet);
    std::fs::remove_dir_all(root).unwrap();
}

/// 执行期间，另一个进程（此处为另一个 Session）撤销了这件诏令。
struct CancelledElsewhere(std::path::PathBuf);
impl WorkerBackend for CancelledElsewhere {
    fn execute(&self, job: &Job, _: &dyn ExecutionHooks) -> Result<String, BoxError> {
        let (_, edict) = (&job.actor, &job.edict);
        let mut other = Session::open(EventLog::new(&self.0))?;
        other.cancel(edict.id)?;
        Ok("本不该被记录".into())
    }
}

#[tokio::test]
async fn result_of_task_cancelled_elsewhere_is_discarded() {
    let root = temp_root("cancel");
    let mut session = Session::found(EventLog::new(&root)).unwrap();
    let edict = session
        .issue(Department::Works, "查".into(), Seal::default())
        .unwrap();
    let reports = run_all(&mut session, &scheduler(CancelledElsewhere(root.clone()))).await;
    assert_eq!(reports[0].outcome, Outcome::Cancelled);

    let reopened = Session::open(EventLog::new(&root)).unwrap();
    assert_eq!(
        reopened.court().task(edict.id).unwrap().status,
        TaskStatus::Cancelled
    );
    assert!(
        !reopened
            .history()
            .unwrap()
            .iter()
            .any(|e| matches!(e, CourtEvent::TaskCompleted { .. }))
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn delta_input_carries_standard_hunk_headers_and_hunk_numbers() {
    // 第一段在开头多出一行，第二段的新起始行号因此加 1。
    let before: String = (1..=20).map(|i| format!("l{i}\n")).collect();
    let after = before
        .replacen("l1\n", "l0\nl1\n", 1)
        .replace("l15\n", "L15\n");
    let files = [
        FileChange {
            path: "src/a.rs".into(),
            before: Some(before),
            after,
            deleted: false,
        },
        FileChange {
            path: "docs/新.md".into(),
            before: None,
            after: "甲\n乙\n".into(),
            deleted: false,
        },
    ];
    let hunks = unified_hunks(&files);
    assert_eq!(hunks.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1]);
    assert!(hunks[0][0].starts_with("diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,3 +1,4 @@\n+l0\n l1\n"), "{}", hunks[0][0]);
    assert!(
        hunks[0][1].contains("@@ -12,7 +13,7 @@\n"),
        "{}",
        hunks[0][1]
    );
    assert!(hunks[1][0].starts_with("diff --git a/docs/新.md b/docs/新.md\n--- /dev/null\n+++ b/docs/新.md\n@@ -0,0 +1,2 @@\n+甲\n+乙\n"), "{}", hunks[1][0]);
    // 整份给终端看的：每个文件头只一次，段头后附与逐段准奏一致的段号。
    let all = unified_diff(&files);
    assert_eq!(all.matches("diff --git a/src/a.rs").count(), 1);
    for n in 1..=3 {
        assert!(all.contains(&format!(" @@ 第 {n} 段\n")), "{all}");
    }
    assert!(all.contains("@@ -12,7 +13,7 @@ 第 2 段\n"), "{all}");
}

#[test]
fn ansi_output_parses_into_styled_spans_and_escaped_html() {
    let text = "\n\x1b[34m│\x1b[38;2;1;2;3mfn\x1b[0m <b>\x1b[48;2;0;40;0;38;5;196mx\x1b[0m\x1b[0K\n\x1b]8;;http://x\x1b\\链接\x1b]8;;\x1b\\\x1b[1;3mY\x1b[22;23mZ\n\n";
    let lines = ansi_lines(text);
    assert_eq!(lines.len(), 2, "首尾空行去掉：{lines:?}");
    let blue = AnsiStyle {
        fg: Some((36, 114, 200)),
        ..Default::default()
    };
    assert_eq!(lines[0][0], ("│".into(), blue));
    assert_eq!(lines[0][1].1.fg, Some((1, 2, 3)));
    assert_eq!(lines[0][2], (" <b>".into(), AnsiStyle::default()));
    assert_eq!(lines[0][3].1.bg, Some((0, 40, 0)));
    assert_eq!(lines[0][3].1.fg, Some((255, 0, 0)));
    // OSC 链接只留文字；粗斜体可分别关掉。
    let second: Vec<_> = lines[1]
        .iter()
        .map(|(t, s)| (t.as_str(), s.bold, s.italic))
        .collect();
    assert_eq!(
        second,
        [
            ("链接", false, false),
            ("Y", true, true),
            ("Z", false, false)
        ]
    );
    let html = ansi_html(text);
    assert!(html[0].contains(" &lt;b&gt;"), "{}", html[0]);
    assert!(
        html[0].contains("<span style=\"color:#010203\">fn</span>"),
        "{}",
        html[0]
    );
    assert!(
        html[0].contains("background:#002800;color:#ff0000")
            || html[0].contains("color:#ff0000;background:#002800"),
        "{}",
        html[0]
    );
}
