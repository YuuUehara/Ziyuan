use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn edict_form_sets_scope_and_tools_like_the_cli() {
    let (mut app, _messages, root) = temp_app("edict-seal");
    std::fs::create_dir_all(root.join("src")).unwrap();
    press(&mut app, "n");
    let shown = screen(&app);
    assert!(
        shown.contains("▶ 诏令内容：") || shown.contains("> 诏令内容："),
        "{shown}"
    );
    assert!(shown.contains("范围（空为整个项目）"), "{shown}");
    assert!(shown.contains("工具（空为只读，none 为不授）"), "{shown}");
    assert!(shown.contains("换项"), "{shown}");
    press(&mut app, "↓");
    let moved = screen(&app);
    assert!(
        moved.contains("▶ 范围（空为整个项目）：") || moved.contains("> 范围（空为整个项目）："),
        "{moved}"
    );
    press(&mut app, "↑");
    press(&mut app, "查目录\n");
    let task = app.court().task(TaskId(1)).unwrap();
    assert_eq!(task.edict.department, Department::Works);
    assert_eq!(task.edict.seal, Seal::default());

    press(&mut app, "n↓src↓read_file↑↑只读文件\n");
    let task = app.court().task(TaskId(2)).unwrap();
    assert_eq!(task.edict.seal.scope, ["src".to_string()]);
    assert_eq!(task.edict.seal.capabilities, [Capability::ReadFile].into());

    press(&mut app, "n↓↓none↑↑无工具\n");
    let task = app.court().task(TaskId(3)).unwrap();
    assert!(task.edict.seal.capabilities.is_empty());

    press(&mut app, "n\t↓↓write_file↑↑改文件\n");
    let shown = screen(&app);
    assert!(shown.contains("只能授予工部"), "{shown}");
    assert!(app.court().task(TaskId(4)).is_none());
    press(&mut app, "⎋");

    press(&mut app, "n↓没有的目录↑查\n");
    let shown = screen(&app);
    assert!(shown.contains("查阅范围不存在: 没有的目录"), "{shown}");
    assert!(app.court().task(TaskId(4)).is_none());
    press(&mut app, "⎋");

    press(&mut app, "n↓..↑越界\n");
    let shown = screen(&app);
    assert!(shown.contains("不含 `..`"), "{shown}");
    assert!(app.court().task(TaskId(4)).is_none());
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test(flavor = "multi_thread")]
async fn tui_shows_hunk_censure_and_issues_write_edict_from_plan() {
    let (mut app, _messages, root) = temp_app("plan-censure");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.rs"), "fn old() {}\n").unwrap();

    // 建一件已完成的只读条陈诏令 #1。
    {
        let mut s = Session::open(EventLog::new(&root)).unwrap();
        let tpl = s
            .court()
            .template(ziyuan_governance::PLAN_TEMPLATE)
            .unwrap();
        let plan = s
            .issue_templated(
                ziyuan_governance::PLAN_TEMPLATE,
                tpl.department,
                format!("{}改 old", tpl.text),
                tpl.seal,
            )
            .unwrap()
            .id;
        let worker = s
            .court()
            .route(&s.court().task(plan).unwrap().edict)
            .unwrap()
            .worker;
        let mut log = EventLog::new(&root);
        let expected = log.load().unwrap().len();
        log.append(
            expected,
            &[
                ziyuan_core::CourtEvent::TaskAssigned {
                    task: plan,
                    worker,
                    model: None,
                },
                ziyuan_core::CourtEvent::TaskCompleted {
                    task: plan,
                    worker,
                    summary: "拟改路径：\n- src/a.rs\n\n改动方案：重命名 old。".into(),
                },
            ],
        )
        .unwrap();
    }
    app.reload();
    let shown = screen_at(&app, 100, 45);
    assert!(shown.contains("按 P 依此条陈授写权"), "{shown}");

    // 按 P 打开预填好的工部写诏令弹窗，直接回车下发。
    press(&mut app, "P");
    let modal = screen(&app);
    assert!(modal.contains("依条陈授写权"), "{modal}");
    assert!(modal.contains("src/a.rs"), "{modal}");
    press(&mut app, "只改命名\n");
    let task2 = app.court().task(TaskId(2)).expect("应下发工部诏令 #2");
    assert_eq!(task2.edict.department, Department::Works);
    assert_eq!(task2.edict.seal.scope, ["src/a.rs"]);
    assert!(
        task2
            .edict
            .seal
            .capabilities
            .contains(&Capability::WriteFile)
    );
    assert!(task2.edict.text.contains("皇帝补充指示：只改命名"));

    // 为诏令 #2 记下改动与御史逐段意见，验证 TUI 在段头下渲染御史批注。
    {
        let mut s = Session::open(EventLog::new(&root)).unwrap();
        let censor = s.recruit(None, Department::Justice).unwrap();
        s.appoint(censor, Office::Censor).unwrap();
        let worker = s
            .court()
            .route(&s.court().task(TaskId(2)).unwrap().edict)
            .unwrap()
            .worker;
        let mut log = EventLog::new(&root);
        let expected = log.load().unwrap().len();
        log.append(
            expected,
            &[
                ziyuan_core::CourtEvent::TaskAssigned {
                    task: TaskId(2),
                    worker,
                    model: None,
                },
                ziyuan_core::CourtEvent::ChangesProposed {
                    task: TaskId(2),
                    changes: vec![ziyuan_core::FileChange {
                        path: "src/a.rs".into(),
                        before: Some("fn old() {}\n".into()),
                        after: "fn new() {}\n".into(),
                        deleted: false,
                    }],
                },
                ziyuan_core::CourtEvent::TaskCompleted {
                    task: TaskId(2),
                    worker,
                    summary: "已改 src/a.rs:1".into(),
                },
                ziyuan_core::CourtEvent::CensorReported {
                    task: TaskId(2),
                    censor,
                    verdict: ziyuan_core::CensorVerdict::Impeached,
                    note: "弹劾\n第 1 段：驳回建议——未保留旧签名".into(),
                    evidence: Default::default(),
                    model: None,
                    usage: Default::default(),
                },
            ],
        )
        .unwrap();
    }
    app.reload();
    let rendered = screen_at(&app, 100, 45);
    assert!(
        rendered.contains("[御史/驳回建议]") && rendered.contains("未保留旧签名"),
        "{rendered}"
    );
    assert!(rendered.contains("按 V 打回再改一轮"), "{rendered}");

    // 按 V 打开打回再改一轮弹窗，输入修订指示并回车下发工部诏令 #3。
    press(&mut app, "V");
    let modal = screen(&app);
    assert!(modal.contains("打回再改一轮"), "{modal}");
    assert!(
        app.status
            .as_ref()
            .is_some_and(|(m, err)| !err && m.contains("都察院批注第 1 段")),
        "status: {:?}",
        app.status
    );
    press(&mut app, "请保留旧签名\n");
    let task3 = app.court().task(TaskId(3)).expect("应下发工部修订诏令 #3");
    assert_eq!(task3.edict.department, Department::Works);
    assert!(task3.edict.text.contains("打回修订诏令 #2"));
    assert!(task3.edict.text.contains("请保留旧签名"));
    assert!(task3.edict.text.contains("未保留旧签名"));

    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test(flavor = "multi_thread")]
async fn tui_parallel_split_fails_closed_and_dag_add_and_deps_work() {
    let (mut app, mut messages, root) = temp_app("tui-dag-parallel");

    // 1. 下发工部写诏令 #1 并按 F 请求并行写分办：非 jj 仓库须 fail-closed 报错。
    {
        let mut s = Session::open(EventLog::new(&root)).unwrap();
        let seal = Seal {
            capabilities: [Capability::ReadFile, Capability::WriteFile].into(),
            scope: vec![".".into()],
            mcp: Default::default(),
        };
        s.issue(Department::Works, "并改多模块".into(), seal)
            .unwrap();
    }
    app.reload();
    app.selected_task = Some(TaskId(1));
    press(&mut app, "F");
    let msg = tokio::time::timeout(Duration::from_secs(5), messages.recv())
        .await
        .expect("F 分办消息不应超时")
        .expect("应收到 Split 消息");
    app.handle(msg);
    let (status_msg, is_err) = app.status.as_ref().expect("应有错误提示");
    assert!(*is_err, "非 jj 仓库并行写分办应失败: {status_msg}");
    assert!(
        status_msg.contains("jj") || status_msg.contains("尚书") || status_msg.contains("并行"),
        "unexpected error: {status_msg}"
    );

    // 2. 手工写入一次普通分办（产生子诏令 #2、#3），然后用 TUI 的 A 追加子诏令 #4（依赖 #2），
    //    再用 E 修改 #4 的前置依赖为 #2,#3，以及清空依赖。
    {
        let mut s = Session::open(EventLog::new(&root)).unwrap();
        // 招募一名工部侍郎以便追加子诏令。
        let staff = s.recruit(None, Department::Works).unwrap();
        s.appoint(staff, Office::ViceMinister(Department::Works))
            .unwrap();
        let events = s
            .court()
            .propose_split_serial_writes(
                TaskId(1),
                vec![(staff, "改甲".into()), (staff, "改乙".into())],
                "御定分办".into(),
                None,
                TokenUsage::default(),
            )
            .unwrap();
        let mut log = EventLog::new(&root);
        let expected = log.load().unwrap().len();
        log.append(expected, &events).unwrap();
    }
    app.reload();
    app.selected_task = Some(TaskId(1));

    // 按 A 打开追加子诏令弹窗，默认预填了工部下属 ID；输入内容、下移两格填依赖 2 后回车。
    press(&mut app, "A");
    let modal = screen(&app);
    assert!(modal.contains("运行中追加子诏令"), "{modal}");
    press(&mut app, "补收尾文档↓↓2\n");
    let added = app.court().task(TaskId(4)).expect("应追加子诏令 #4");
    assert_eq!(added.parent, Some(TaskId(1)));
    assert_eq!(added.edict.text, "补收尾文档");
    assert_eq!(added.dag.as_ref().unwrap().dependencies, vec![TaskId(2)]);
    assert_eq!(app.selected_task, Some(TaskId(4)));

    // 按 E 修改待办子诏令 #4 的前置依赖：原为 "2"，追加 ",3" 并回车。
    press(&mut app, "E");
    let modal = screen(&app);
    assert!(modal.contains("修改前置依赖"), "{modal}");
    press(&mut app, ",3\n");
    let updated = app.court().task(TaskId(4)).unwrap();
    assert_eq!(
        updated.dag.as_ref().unwrap().dependencies,
        vec![TaskId(2), TaskId(3)]
    );

    // 在原诏令 #1（非子诏令）上按 E 应拒绝并报错。
    app.selected_task = Some(TaskId(1));
    press(&mut app, "E");
    assert!(
        app.status
            .as_ref()
            .is_some_and(|(m, err)| *err && m.contains("只有已分办出的子诏令")),
        "status: {:?}",
        app.status
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn tui_safe_revert_preview_confirm_idempotent_conflict_and_header_cache_rate() {
    let (mut app, _messages, root) = temp_app("tui-safe-revert");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/mod.rs"), "fn old() {}\n").unwrap();
    std::fs::write(root.join("src/gone.rs"), "// old\n").unwrap();

    // 1. 下发诏令 #1 并提议修改/新建/删除 3 处改动，附带缓存命中用量。
    let task1 = {
        let mut s = Session::open(EventLog::new(&root)).unwrap();
        let mut seal = Seal::default();
        seal.capabilities.insert(Capability::WriteFile);
        let edict = s.issue(Department::Works, "重构模块".into(), seal).unwrap();
        let worker = s.court().route(&edict).unwrap().worker;
        let task = edict.id;
        let mut log = EventLog::new(&root);
        let expected = log.load().unwrap().len();
        log.append(
            expected,
            &[
                CourtEvent::TaskAssigned {
                    task,
                    worker,
                    model: Some("claude-sonnet-4".into()),
                },
                CourtEvent::ModelUsage {
                    task,
                    usage: TokenUsage::with_cache(1000, 200, 750, 100),
                    trace: None,
                },
                CourtEvent::ChangesProposed {
                    task,
                    changes: vec![
                        FileChange {
                            path: "src/mod.rs".into(),
                            before: Some("fn old() {}\n".into()),
                            after: "fn new() {}\n".into(),
                            deleted: false,
                        },
                        FileChange {
                            path: "src/added.rs".into(),
                            before: None,
                            after: "pub const X: u32 = 1;\n".into(),
                            deleted: false,
                        },
                        FileChange {
                            path: "src/gone.rs".into(),
                            before: Some("// old\n".into()),
                            after: String::new(),
                            deleted: true,
                        },
                    ],
                },
                CourtEvent::TaskCompleted {
                    task,
                    worker,
                    summary: "完成重构".into(),
                },
            ],
        )
        .unwrap();
        task
    };
    app.reload();
    app.selected_task = Some(task1);

    // 页头应显示提示词缓存命中率（750 / 1000 = 75%）。
    let wide = screen_at(&app, 160, 40);
    assert!(wide.contains("缓存命中 75%"), "{wide}");

    // 未落盘前按 Z 应报错且不打开弹窗。
    press(&mut app, "Z");
    assert!(app.modal.is_none());
    assert!(
        app.status
            .as_ref()
            .is_some_and(|(m, err)| *err && m.contains("尚未落盘")),
        "status: {:?}",
        app.status
    );

    // 准奏落盘后按 Z 打开安全回滚预览弹窗。
    press(&mut app, "w");
    assert_eq!(
        std::fs::read_to_string(root.join("src/mod.rs")).unwrap(),
        "fn new() {}\n"
    );
    assert!(root.join("src/added.rs").exists());
    assert!(!root.join("src/gone.rs").exists());

    let detail = screen_at(&app, 120, 40);
    assert!(detail.contains("已落盘（Z 安全回滚）"), "{detail}");

    press(&mut app, "Z");
    let modal = screen_at(&app, 120, 40);
    assert!(modal.contains("安全回滚预览"), "{modal}");
    assert!(modal.contains("可安全回滚 3 个文件"), "{modal}");
    assert!(modal.contains("src/mod.rs"), "{modal}");
    assert!(modal.contains("src/added.rs"), "{modal}");
    assert!(modal.contains("src/gone.rs"), "{modal}");
    assert!(modal.contains("按 y 确认安全回滚"), "{modal}");

    // 按 Esc 取消：关闭弹窗且不触碰磁盘。
    press(&mut app, "⎋");
    assert!(app.modal.is_none());
    assert_eq!(
        std::fs::read_to_string(root.join("src/mod.rs")).unwrap(),
        "fn new() {}\n"
    );

    // 再次按 Z 并按 y 确认回滚：3 个文件全部恢复原状。
    press(&mut app, "Z");
    press(&mut app, "y");
    assert!(app.modal.is_none());
    assert!(
        app.status
            .as_ref()
            .is_some_and(|(m, err)| !err && m.contains("已恢复 3 个文件")),
        "status: {:?}",
        app.status
    );
    assert_eq!(
        std::fs::read_to_string(root.join("src/mod.rs")).unwrap(),
        "fn old() {}\n"
    );
    assert!(!root.join("src/added.rs").exists());
    assert_eq!(
        std::fs::read_to_string(root.join("src/gone.rs")).unwrap(),
        "// old\n"
    );

    // 回滚后再次按 Z：显示全部已恢复、无需回滚，按 y 只关闭弹窗不报错。
    press(&mut app, "Z");
    let idempotent = screen_at(&app, 120, 40);
    assert!(idempotent.contains("无需回滚"), "{idempotent}");
    assert!(idempotent.contains("按任意键关闭"), "{idempotent}");
    press(&mut app, "y");
    assert!(app.modal.is_none());

    // 2. fail-closed 冲突验证：再准奏一件诏令 #2，手工改写其中一个文件后按 Z。
    std::fs::write(root.join("src/a.rs"), "a1\n").unwrap();
    std::fs::write(root.join("src/b.rs"), "b1\n").unwrap();
    let task2 = {
        let mut s = Session::open(EventLog::new(&root)).unwrap();
        let mut seal = Seal::default();
        seal.capabilities.insert(Capability::WriteFile);
        let edict = s
            .issue(Department::Works, "双文件改动".into(), seal)
            .unwrap();
        let worker = s.court().route(&edict).unwrap().worker;
        let task = edict.id;
        let mut log = EventLog::new(&root);
        let expected = log.load().unwrap().len();
        log.append(
            expected,
            &[
                CourtEvent::TaskAssigned {
                    task,
                    worker,
                    model: None,
                },
                CourtEvent::ChangesProposed {
                    task,
                    changes: vec![
                        FileChange {
                            path: "src/a.rs".into(),
                            before: Some("a1\n".into()),
                            after: "a2\n".into(),
                            deleted: false,
                        },
                        FileChange {
                            path: "src/b.rs".into(),
                            before: Some("b1\n".into()),
                            after: "b2\n".into(),
                            deleted: false,
                        },
                    ],
                },
                CourtEvent::TaskCompleted {
                    task,
                    worker,
                    summary: "完".into(),
                },
            ],
        )
        .unwrap();
        s.apply_changes(task, &root, Vec::new()).unwrap();
        task
    };
    std::fs::write(root.join("src/b.rs"), "b3-manual\n").unwrap();
    app.reload();
    app.selected_task = Some(task2);

    press(&mut app, "Z");
    let conflict = screen_at(&app, 120, 40);
    assert!(conflict.contains("已阻断回滚"), "{conflict}");
    assert!(conflict.contains("落盘后已被改动"), "{conflict}");
    assert!(conflict.contains("按任意键关闭"), "{conflict}");
    // 即使按 y 也绝不触碰磁盘（包括未冲突的 src/a.rs）。
    press(&mut app, "y");
    assert!(app.modal.is_none());
    assert_eq!(
        std::fs::read_to_string(root.join("src/a.rs")).unwrap(),
        "a2\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("src/b.rs")).unwrap(),
        "b3-manual\n"
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn live_tool_progress_renders_in_detail_and_clears_on_finish() {
    let (mut app, _rx, root) = temp_app("tool_progress");
    let edict = app
        .session
        .issue(Department::Works, "查代码并跑测试".into(), Seal::default())
        .unwrap();
    app.selected_task = Some(edict.id);
    app.run = Some(ziyuan_runtime::CancelToken::new());

    app.handle(Message::ToolStarted {
        task: edict.id,
        step: 1,
        tool: "read_file".into(),
        summary: "src/lib.rs:1-30".into(),
    });
    let running = screen_at(&app, 140, 30);
    assert!(running.contains("当前工具"), "{running}");
    assert!(
        running.contains("[第 1 步] read_file src/lib.rs:1-30"),
        "{running}"
    );
    assert!(
        running.contains("[第 1 步] > read_file src/lib.rs:1-30~"),
        "{running}"
    );

    app.handle(Message::ToolFinished {
        task: edict.id,
        step: 1,
        tool: "read_file".into(),
        ok: true,
        duration_ms: 1_250,
    });
    let after_tool = screen_at(&app, 140, 30);
    assert!(!after_tool.contains("当前工具"), "{after_tool}");
    assert!(
        after_tool.contains("[第 1 步] ✓ read_file (1.2s)"),
        "{after_tool}"
    );

    app.handle(Message::Finished {
        task: edict.id,
        outcome: ziyuan_runtime::Outcome::Completed("已查清".into()),
    });
    assert!(!app.live.contains_key(&edict.id));
    assert!(!app.active_tool.contains_key(&edict.id));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn follow_up_modal_and_translation_overview_key_work_in_tui() {
    let (mut app, _rx, root) = temp_app("followup_and_overview");
    // B 键在空译书目录下应给出清晰引导弹窗。
    press(&mut app, "B");
    let empty_overview = screen_at(&app, 120, 30);
    assert!(
        empty_overview.contains("翰林院译书概览"),
        "{empty_overview}"
    );
    assert!(
        empty_overview.contains("尚未建立译书项目"),
        "{empty_overview}"
    );
    // 任意键关闭。
    press(&mut app, " ");
    assert!(app.modal.is_none());

    // 建一件已完成诏令，按 Q 打开只读续问弹窗并下发。
    let edict = app
        .session
        .issue(
            Department::Works,
            "先完成一项检查".into(),
            Seal {
                scope: vec![".".into()],
                capabilities: [Capability::ReadFile, Capability::WriteFile]
                    .into_iter()
                    .collect(),
                mcp: Default::default(),
            },
        )
        .unwrap();
    let worker = app.court().agents().next().unwrap().id;
    let mut log = ziyuan_storage::EventLog::new(&root);
    let expected = ziyuan_storage::EventStore::load(&log).unwrap().len();
    ziyuan_storage::EventStore::append(
        &mut log,
        expected,
        &[
            ziyuan_core::CourtEvent::TaskAssigned {
                task: edict.id,
                worker,
                model: None,
            },
            ziyuan_core::CourtEvent::TaskCompleted {
                task: edict.id,
                worker,
                summary: "检查完毕，未发现异常。".into(),
            },
        ],
    )
    .unwrap();
    app.reload();
    app.selected_task = Some(edict.id);

    press(&mut app, "Q");
    let modal_screen = screen_at(&app, 120, 30);
    assert!(modal_screen.contains("只读续问"), "{modal_screen}");
    press(&mut app, "复核边界情况\n");
    assert!(app.modal.is_none());
    assert_eq!(app.court().tasks().count(), 2);
    let follow = app.court().task(TaskId(2)).unwrap();
    assert!(
        !follow
            .edict
            .seal
            .capabilities
            .contains(&Capability::WriteFile)
    );
    assert!(
        follow
            .edict
            .seal
            .capabilities
            .contains(&Capability::ReadFile)
    );
    assert!(follow.edict.text.contains("复核边界情况"));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn resume_failed_modal_key_c_reissues_failed_task_in_tui() {
    let (mut app, _rx, root) = temp_app("resume_failed_tui");
    let edict = app
        .session
        .issue(
            Department::Works,
            "修复配置加载".into(),
            Seal {
                scope: vec![".".into()],
                capabilities: [Capability::ReadFile, Capability::WriteFile]
                    .into_iter()
                    .collect(),
                mcp: Default::default(),
            },
        )
        .unwrap();
    let worker = app.court().agents().next().unwrap().id;
    let mut log = ziyuan_storage::EventLog::new(&root);
    let expected = ziyuan_storage::EventStore::load(&log).unwrap().len();
    ziyuan_storage::EventStore::append(
        &mut log,
        expected,
        &[
            ziyuan_core::CourtEvent::TaskAssigned {
                task: edict.id,
                worker,
                model: None,
            },
            ziyuan_core::CourtEvent::TaskFailed {
                task: edict.id,
                reason: "连接重置".into(),
            },
        ],
    )
    .unwrap();
    app.reload();
    app.selected_task = Some(edict.id);

    press(&mut app, "C");
    let modal_screen = screen_at(&app, 120, 30);
    assert!(modal_screen.contains("一键续办中断诏令"), "{modal_screen}");
    press(&mut app, "重试并补测\n");
    assert!(app.modal.is_none());
    assert_eq!(app.court().tasks().count(), 2);
    let resumed = app.court().task(TaskId(2)).unwrap();
    assert!(
        resumed
            .edict
            .seal
            .capabilities
            .contains(&Capability::WriteFile)
    );
    assert!(resumed.edict.text.contains("连接重置"));
    assert!(resumed.edict.text.contains("重试并补测"));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn edict_filter_slash_and_esc_filter_and_restore_list() {
    let (mut app, _rx, root) = temp_app("edict_filter_tui");
    let seal = Seal {
        scope: vec![".".into()],
        capabilities: [Capability::ReadFile].into_iter().collect(),
        mcp: Default::default(),
    };
    app.session
        .issue(Department::Works, "修复配置解析".into(), seal.clone())
        .unwrap();
    app.session
        .issue(Department::Rites, "审校第一章译文".into(), seal)
        .unwrap();
    app.reload();

    press(&mut app, "/");
    let modal_screen = screen_at(&app, 120, 30);
    assert!(modal_screen.contains("筛选诏令"), "{modal_screen}");
    press(&mut app, "礼部 译文\n");
    assert!(app.modal.is_none());
    let filtered = app.task_order();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].edict.id, TaskId(2));
    let filtered_screen = screen_at(&app, 120, 30);
    assert!(filtered_screen.contains("1/2"), "{filtered_screen}");

    app.key(KeyEvent::new(
        KeyCode::Esc,
        ratatui::crossterm::event::KeyModifiers::NONE,
    ));
    assert_eq!(app.task_order().len(), 2);

    let _ = std::fs::remove_dir_all(root);
}
