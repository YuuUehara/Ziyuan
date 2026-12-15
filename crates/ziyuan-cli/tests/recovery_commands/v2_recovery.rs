use super::*;

#[test]
fn second_format_status_is_read_only_and_never_finished() {
    let (temp, _record) = scene("second-format", |_| {}, |_| Some(prefix()), false);
    let before = evidence(&temp);
    let (code, stdout, stderr) = run(temp.path(), &["text", "recovery", "status", "--json"]);
    assert_eq!(code, 1, "{stdout}{stderr}");
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("status JSON");
    assert_eq!(value["format"], 2);
    assert_eq!(value["kind"], "human");
    assert_eq!(value["project"], PROJECT);
    assert_eq!(value["block"], BLOCK);
    assert_eq!(value["operation_id"], OPERATION);
    let next = value["next"].as_str().unwrap();
    assert!(next.contains("第二版"), "{next}");
    assert!(
        next.contains(&format!("ziyuan text recovery finish {OPERATION} --yes")),
        "{next}"
    );
    assert_untouched(&temp, &before, "status");

    let (code, _stdout, stderr) = finish(&temp);
    assert_ne!(code, 0, "未追加且目标未写时不能 finish");
    assert!(stderr.contains("没有完成"), "{stderr}");
    assert!(
        stderr.contains(&format!("ziyuan text recovery abandon {OPERATION} --yes")),
        "{stderr}"
    );
    assert!(
        !stderr.contains("\n                     "),
        "第二行不应缩进：{stderr}"
    );
    assert_untouched(&temp, &before, "finish");
}

#[test]
fn second_format_status_next_step_follows_the_state() {
    for (state, must, must_not) in [
        (RecordState::Prepared, "--confirm-prepared", "未追加时可用"),
        (RecordState::Published, "abandon", "--confirm-prepared"),
        (RecordState::Completed, "finish", "abandon"),
        (RecordState::Abandoned, "abandon", "finish"),
    ] {
        let (temp, _record) = scene("status-next", |r| r.state = state, |_| None, false);
        let (code, stdout, _) = run(temp.path(), &["text", "recovery", "status", "--json"]);
        assert_eq!(code, 1);
        let value: serde_json::Value = serde_json::from_str(&stdout).expect("status JSON");
        let next = value["next"].as_str().unwrap();
        assert!(next.contains(OPERATION), "{state:?}: {next}");
        assert!(next.contains(must), "{state:?}: {next}");
        assert!(!next.contains(must_not), "{state:?}: {next}");
    }
}

#[test]
fn second_format_published_record_is_finished_without_replaying_business() {
    let (temp, record) = scene(
        "second-format-finish",
        |_| {},
        |r| Some(prefix() + &lines(r)),
        true,
    );
    let log = read_log(&temp);
    let (code, stdout, stderr) = finish(&temp);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("已收尾"), "{stdout}");
    assert_eq!(generation(&temp), 2);
    assert!(!temp.path().join(".ziyuan/recovery.json").exists());
    assert_eq!(
        std::fs::read(temp.path().join(logical_path())).expect("目标仍在"),
        TARGET_BYTES
    );
    assert_eq!(read_log(&temp), log);
    assert_eq!(log, prefix() + &lines(&record));
}

#[test]
fn second_format_synthetic_human_batch_is_not_appended_without_admission() {
    // 记录自称的人工准奏在本工作区无从复核（项目不存在）：不能凭记录补记。
    let (temp, _record) = scene("second-format-continue", |_| {}, |_| Some(prefix()), true);
    let before = evidence(&temp);
    let (code, _stdout, stderr) = finish(&temp);
    assert_ne!(code, 0, "{stderr}");
    assert!(stderr.contains("补记前复核未通过"), "{stderr}");
    assert!(
        stderr.contains(&format!("ziyuan text recovery abandon {OPERATION} --yes")),
        "{stderr}"
    );
    assert!(
        !stderr.contains("\n                     "),
        "第二行不应缩进：{stderr}"
    );
    assert_untouched(&temp, &before, "finish");
}

#[test]
fn second_format_synthetic_same_byte_record_is_refused_without_touching() {
    let edit = |r: &mut ziyuan_storage::recovery::RecoveryRecordV2| {
        use ziyuan_core::CourtEvent;
        use ziyuan_storage::recovery::ApplicationV2;
        let after = ziyuan_storage::content_sha256(TARGET_BYTES);
        let ApplicationV2::Human(app) = &mut r.application else {
            unreachable!()
        };
        app.before = Some(after.clone());
        let Ok(CourtEvent::HumanTranslationApproved { mut approval }) =
            ziyuan_storage::decode_event_line(&r.events.encoded_events[1])
        else {
            unreachable!()
        };
        approval.request.target.before = Some(after);
        approval.request_hash = ziyuan_governance::human_approval_request_hash(&approval.request);
        app.approval_request_hash = approval.request_hash.clone();
        r.events.encoded_events[1] =
            ziyuan_storage::encode_event_line(&CourtEvent::HumanTranslationApproved { approval });
        r.targets.clear();
    };
    // 零目标同样要复核；逻辑输出缺失时更不能收尾。
    for write_target in [true, false] {
        let (temp, _record) = scene("same-bytes", edit, |_| Some(prefix()), write_target);
        let before = evidence(&temp);
        let (code, _stdout, stderr) = finish(&temp);
        assert_ne!(code, 0, "{stderr}");
        assert_untouched(&temp, &before, "finish");
    }
}
#[test]
fn second_format_absent_batch_and_old_targets_can_be_abandoned() {
    let (temp, _record) = scene("second-format-abandon", |_| {}, |_| Some(prefix()), false);
    let (code, stdout, stderr) = abandon(&temp);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("已放弃"), "{stdout}");
    assert_eq!(generation(&temp), 2);
    assert!(!temp.path().join(".ziyuan/recovery.json").exists());
    assert_eq!(read_log(&temp), prefix(), "放弃不得追加事件");
    assert!(!temp.path().join(logical_path()).exists());
}

fn model_record(workspace: &Path) -> ziyuan_storage::recovery::RecoveryRecordV2 {
    use ziyuan_core::{CourtEvent, TaskId};
    use ziyuan_storage::recovery::{ApplicationV2, ModelApplication, RecoveryRecordV2};
    let applied = CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: Vec::new(),
    };
    RecoveryRecordV2 {
        operation_id: OPERATION.into(),
        workspace: workspace.to_path_buf(),
        generation_before: 0,
        generation_after: 2,
        state: RecordState::Published,
        application: ApplicationV2::Model(ModelApplication {
            task: 7,
            changes_version: "v1".into(),
            skipped: Vec::new(),
        }),
        events: EventBatch {
            expected_events: 1,
            expected_bytes: 0,
            history_sha256: empty_history_sha256(),
            encoded_events: vec![ziyuan_storage::encode_event_line(&applied)],
        },
        targets: Vec::new(),
    }
}

#[test]
fn second_format_completed_record_finishes_only_with_exact_batch() {
    let (temp, record) = scene(
        "second-format-completed",
        |r| r.state = RecordState::Completed,
        |r| Some(prefix() + &lines(r)),
        true,
    );
    let (code, stdout, stderr) = finish(&temp);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(generation(&temp), 2);
    assert!(!temp.path().join(".ziyuan/recovery.json").exists());
    assert_eq!(read_log(&temp), prefix() + &lines(&record));
    assert_eq!(
        std::fs::read(temp.path().join(logical_path())).expect("目标仍在"),
        TARGET_BYTES
    );

    // 已完成却看不到批次：与记录矛盾，保留现场。
    let (temp, _record) = scene(
        "second-format-completed-absent",
        |r| r.state = RecordState::Completed,
        |_| Some(prefix()),
        true,
    );
    let before = evidence(&temp);
    let (code, _stdout, stderr) = finish(&temp);
    assert_ne!(code, 0);
    assert!(stderr.contains("与记录不符"), "{stderr}");
    assert!(stderr.contains("ziyuan text recovery status"), "{stderr}");
    assert_untouched(&temp, &before, "finish");
}

#[test]
fn second_format_abandoned_record_can_finish_cleanup() {
    let (temp, _record) = scene(
        "second-format-abandoned",
        |r| r.state = RecordState::Abandoned,
        |_| Some(prefix()),
        false,
    );
    let (code, stdout, stderr) = abandon(&temp);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(generation(&temp), 2);
    assert!(!temp.path().join(".ziyuan/recovery.json").exists());
    assert_eq!(read_log(&temp), prefix());
    assert!(!temp.path().join(logical_path()).exists());
}

#[test]
fn second_format_nonempty_prefix_scenes_are_refused_without_touching() {
    type Edit = fn(&mut ziyuan_storage::recovery::RecoveryRecordV2);
    type Log = fn(&ziyuan_storage::recovery::RecoveryRecordV2) -> Option<String>;
    let cases: [(&str, Edit, Log, &str); 6] = [
        (
            "torn-tail",
            |_| {},
            |_| Some(prefix() + "v1\tCLOCK\t9"),
            "前缀或位置不符",
        ),
        (
            "count-mismatch",
            |r| r.events.expected_events += 1,
            |_| Some(prefix()),
            "前缀或位置不符",
        ),
        (
            "short-window",
            |_| {},
            |_| Some(prefix()[..prefix().len() / 2].to_string()),
            "前缀或位置不符",
        ),
        (
            "slot-taken",
            |_| {},
            |r| Some(prefix() + "v1\tCLOCK\t5\n" + &lines(r)),
            "前缀或位置不符",
        ),
        (
            "clock-only",
            |_| {},
            |r| Some(format!("{}{}\n", prefix(), r.events.encoded_events[0])),
            "批次只写了一半",
        ),
        (
            "approval-without-lf",
            |_| {},
            |r| Some(prefix() + lines(r).trim_end_matches('\n')),
            "批次只写了一半",
        ),
    ];
    for (name, edit, log, scene_text) in cases {
        let (temp, _record) = scene(name, edit, log, true);
        let before = evidence(&temp);
        let (code, _stdout, stderr) = finish(&temp);
        assert_ne!(code, 0, "{name}: finish 不得成功");
        assert!(stderr.contains(scene_text), "{name}: {stderr}");
        assert!(stderr.contains("保留现场"), "{name}: {stderr}");
        assert_untouched(&temp, &before, name);

        std::fs::remove_file(temp.path().join(logical_path())).expect("目标回到旧状态");
        let before = evidence(&temp);
        let (code, _stdout, stderr) = abandon(&temp);
        assert_ne!(code, 0, "{name}: abandon 不得成功");
        assert!(stderr.contains(scene_text), "{name}: {stderr}");
        assert_untouched(&temp, &before, name);
        assert_eq!(generation(&temp), 1);
    }
}

#[test]
fn second_format_generation_must_match_the_record() {
    let exact = |r: &ziyuan_storage::recovery::RecoveryRecordV2| Some(prefix() + &lines(r));
    // (名称, 状态, 代次, 事件簿含批次, 目标已写)
    let cases = [
        ("stuck-at-before", RecordState::Published, 0, true, true),
        (
            "stuck-at-before-absent",
            RecordState::Published,
            0,
            false,
            false,
        ),
        ("foreign-odd", RecordState::Published, 3, true, true),
        (
            "foreign-odd-absent",
            RecordState::Published,
            5,
            false,
            false,
        ),
        ("published-even", RecordState::Published, 2, true, true),
        (
            "published-even-absent",
            RecordState::Published,
            2,
            false,
            false,
        ),
        (
            "completed-foreign-even",
            RecordState::Completed,
            4,
            true,
            true,
        ),
        (
            "abandoned-foreign-even",
            RecordState::Abandoned,
            4,
            false,
            false,
        ),
    ];
    for (name, state, current, logged, written) in cases {
        let (temp, _record) = scene(
            name,
            |r| r.state = state,
            |r| if logged { exact(r) } else { Some(prefix()) },
            written,
        );
        set_generation(&temp, current);
        let before = evidence(&temp);
        for (action, result) in [("finish", finish(&temp)), ("abandon", abandon(&temp))] {
            let (code, stdout, stderr) = result;
            assert_ne!(code, 0, "{name} {action}: {stdout}");
            assert!(
                stderr.contains("当前代次") || stderr.contains("只处理"),
                "{name} {action}: {stderr}"
            );
            assert_untouched(&temp, &before, &format!("{name} {action}"));
        }
    }
}

#[test]
fn confirm_prepared_is_a_usage_error_on_other_records() {
    // 第一版记录：参数无意义，明确报用法错误且不改盘。
    let temp = Temp::new("confirm-v1");
    materialize_target(temp.path());
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    publish(&ws, &mut guard, RecordState::Published);
    drop(guard);
    let protected = [
        ".ziyuan/recovery.json",
        ".ziyuan/write.generation",
        "docs/notes.md",
    ];
    let snapshot = || protected.map(|p| std::fs::read(temp.path().join(p)).ok());
    let before = snapshot();
    for action in ["finish", "abandon"] {
        let (code, _stdout, stderr) = confirmed(&temp, action);
        assert_eq!(code, 2, "第一版 {action} 应为用法错误：{stderr}");
        assert!(stderr.contains("--confirm-prepared"), "{stderr}");
        assert!(
            stderr.contains(&format!("ziyuan text recovery {action} {OPERATION} --yes")),
            "{stderr}"
        );
        assert_eq!(snapshot(), before, "第一版 {action} 不得改盘");
        assert!(!temp.path().join(".ziyuan/court.log").exists());
    }

    // 第二版非“已准备”的记录同样拒绝，不能把已发布当成已准备顺手处理。
    for (state, logged, written) in [
        (RecordState::Published, false, true),
        (RecordState::Published, false, false),
        (RecordState::Completed, true, true),
        (RecordState::Abandoned, false, false),
    ] {
        let (temp, _record) = scene(
            "confirm-v2",
            |r| r.state = state,
            |r| {
                Some(if logged {
                    prefix() + &lines(r)
                } else {
                    prefix()
                })
            },
            written,
        );
        let before = evidence(&temp);
        for action in ["finish", "abandon"] {
            let (code, _stdout, stderr) = confirmed(&temp, action);
            assert_eq!(code, 2, "{state:?} {action}: {stderr}");
            assert_untouched(&temp, &before, &format!("{state:?} {action}"));
        }
    }
}

#[test]
fn second_format_partial_batch_is_refused_without_touching() {
    let (temp, record) = scene(
        "second-format-partial",
        |_| {},
        |r| {
            let batch = lines(r);
            Some(prefix() + &batch[..batch.len() / 2])
        },
        true,
    );
    let before = evidence(&temp);
    let (code, _stdout, stderr) = finish(&temp);
    assert_ne!(code, 0);
    assert!(stderr.contains("一半"), "{stderr}");
    assert_untouched(&temp, &before, "finish");
    assert!(read_log(&temp).len() < prefix().len() + lines(&record).len());
}

#[test]
fn second_format_model_record_with_absent_batch_is_finished() {
    let temp = Temp::new("second-format-model");
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    guard.reserve().expect("占下奇数世代");
    let record = model_record(&record_root(ws.root()));
    let bytes = ziyuan_storage::recovery::encode_record_v2(&record).expect("编码");
    let record_path = temp.path().join(".ziyuan/recovery.json");
    std::fs::write(&record_path, &bytes).expect("写记录");
    drop(guard);

    let (code, stdout, stderr) = finish(&temp);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(ws.generation().expect("读代次"), 2);
    assert!(!record_path.exists());
    assert_eq!(read_log(&temp), lines(&record), "只追加记录里的固定批次");
}

#[test]
fn second_format_changed_target_is_refused() {
    let (temp, _record) = scene(
        "second-format-target-changed",
        |_| {},
        |r| Some(prefix() + &lines(r)),
        false,
    );
    let full = temp.path().join(logical_path());
    std::fs::create_dir_all(full.parent().unwrap()).expect("建目标目录");
    std::fs::write(&full, b"hand edited").expect("写被改过的目标");
    let before = evidence(&temp);
    let (code, _stdout, stderr) = finish(&temp);
    assert_ne!(code, 0);
    assert!(stderr.contains("目标仍不是"), "{stderr}");
    assert_untouched(&temp, &before, "finish");
}
