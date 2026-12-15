use super::*;

#[test]
fn status_reports_idle_on_a_clean_workspace() {
    let temp = Temp::new("idle");
    let (code, stdout, _) = run(temp.path(), &["text", "recovery", "status"]);
    assert_eq!(code, 0, "干净工作目录应为退出码 0");
    assert!(stdout.contains("世代号：0"), "实际输出：{stdout}");
    assert!(stdout.contains("idle"), "实际输出：{stdout}");
}

#[test]
fn a_published_record_blocks_writes_and_status_says_so() {
    let temp = Temp::new("published");
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    publish(&ws, &mut guard, RecordState::Published);
    drop(guard);

    let reopened = Workspace::open(temp.path()).expect("重新打开");
    assert!(
        reopened.ensure_writable().is_err(),
        "已发布的记录必须阻断写入"
    );

    let (code, stdout, _) = run(temp.path(), &["text", "recovery", "status"]);
    assert_eq!(code, 1, "未收尾时状态命令应以退出码 1 结束");
    assert!(stdout.contains(OPERATION), "应指出操作 ID：{stdout}");
    assert!(stdout.contains("1"), "应报告非零世代号：{stdout}");
}

#[test]
fn finish_requires_the_matching_operation_and_then_unblocks() {
    for upgraded in [false, true] {
        let temp = Temp::new("finish");
        materialize_target(temp.path());
        let ws = Workspace::open(temp.path()).expect("打开工作目录");
        let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
        if upgraded {
            guard.upgrade_write_protocol().expect("显式升级写入闸门");
        }
        publish(&ws, &mut guard, RecordState::Completed);
        drop(guard);

        // 操作 ID 不符时拒绝，且不改动磁盘。
        let (code, _, stderr) = run(
            temp.path(),
            &[
                "text",
                "recovery",
                "finish",
                "ffffffffffffffffffffffffffffffff",
                "--yes",
            ],
        );
        assert_eq!(code, 1, "ID 不符应失败：{stderr}");
        assert!(
            stderr.contains("不符") || stderr.contains("不符"),
            "{stderr}"
        );

        // 不给 --yes 视为用法错误。
        let (code, _, _) = run(temp.path(), &["text", "recovery", "finish", OPERATION]);
        assert_eq!(code, 2, "缺少 --yes 应为用法错误");

        let (code, stdout, stderr) = run(
            temp.path(),
            &["text", "recovery", "finish", OPERATION, "--yes"],
        );
        assert_eq!(code, 0, "收尾应成功：{stderr}");
        assert!(stdout.contains("已收尾"), "{stdout}");

        let reopened = Workspace::open(temp.path()).expect("重新打开");
        reopened.ensure_writable().expect("收尾后应可写入");
        assert_eq!(reopened.generation().expect("读世代号"), 2);
        assert!(
            reopened.pending_record().expect("读记录").is_none(),
            "收尾后恢复记录应已清理"
        );
        assert_eq!(
            reopened.write_protocol().unwrap(),
            Some(if upgraded { 2 } else { 1 })
        );
        assert_eq!(
            std::fs::read(temp.path().join("docs/notes.md")).unwrap(),
            TARGET
        );
    }
}

#[test]
fn finish_refuses_when_a_target_no_longer_matches_the_record() {
    let temp = Temp::new("finish-drift");
    materialize_target(temp.path());
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    publish(&ws, &mut guard, RecordState::Completed);
    drop(guard);

    // 收尾前有人把目标改成了第三种内容：既不是旧内容也不是新内容。
    std::fs::write(temp.path().join("docs/notes.md"), b"hand edited").expect("手改目标");

    let (code, _, stderr) = run(
        temp.path(),
        &["text", "recovery", "finish", OPERATION, "--yes"],
    );
    assert_eq!(code, 1, "目标被改过时不应收尾：{stderr}");
    assert!(
        stderr.contains("docs/notes.md") || stderr.contains("docs\\notes.md"),
        "应指出哪个目标对不上：{stderr}"
    );

    // 未收尾：世代号仍是奇数，记录还在。
    let reopened = Workspace::open(temp.path()).expect("重新打开");
    assert_eq!(reopened.generation().expect("读世代号"), 1);
    assert!(reopened.pending_record().expect("读记录").is_some());
}

#[test]
fn finish_allows_a_published_record_whose_files_were_already_written() {
    // 真实崩溃形态：文件已按新内容落盘，事件却没记上，记录停在「已发布」。
    let temp = Temp::new("published-written");
    materialize_target(temp.path());
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    publish(&ws, &mut guard, RecordState::Published);
    drop(guard);

    // 第一版 finish 只收尾：即使本批事件不在簿中，也不重放业务或截断残行。
    let log_path = temp.path().join(".ziyuan/court.log");
    let log_before = b"v1\tCLOCK\t120\nunfinished-tail";
    std::fs::write(&log_path, log_before).expect("写入带残行的事件簿");
    let (code, _, stderr) = run(
        temp.path(),
        &["text", "recovery", "finish", OPERATION, "--yes"],
    );
    assert_eq!(code, 0, "文件已是新内容时应允许收尾：{stderr}");

    let reopened = Workspace::open(temp.path()).expect("重新打开");
    reopened.ensure_writable().expect("收尾后应可写入");
    assert_eq!(reopened.generation().expect("读代次"), 2);
    assert!(reopened.pending_record().expect("读记录").is_none());
    assert_eq!(std::fs::read(&log_path).expect("读事件簿"), log_before);
    assert_eq!(
        std::fs::read(temp.path().join("docs/notes.md")).expect("读目标"),
        TARGET
    );
}

#[test]
fn finish_refuses_a_published_record_whose_files_were_never_written() {
    // 另一半形态：记录发布了，但一个文件都还没写到，目标仍是旧内容。
    // 这正是「已发布就崩了」的常态，不能当作完成来收尾——那样等于把用户已批准的改动悄悄丢掉。
    let temp = Temp::new("published-unwritten");
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    publish(&ws, &mut guard, RecordState::Published);
    drop(guard);

    let (code, stdout, stderr) = run(
        temp.path(),
        &["text", "recovery", "finish", OPERATION, "--yes"],
    );
    assert_ne!(code, 0, "什么都没写时不应报成功收尾：{stdout}");
    assert!(stderr.contains("没有完成"), "{stderr}");
    assert!(stderr.contains("abandon"), "应指出放弃的去路：{stderr}");

    // 记录与奇数世代都必须原样留着：拒绝收尾不能顺手把状态改掉。
    let reopened = Workspace::open(temp.path()).expect("重新打开");
    assert!(reopened.pending_record().expect("读记录").is_some());
    assert!(reopened.ensure_writable().is_err(), "仍应拒绝写入");
}

#[test]
fn a_published_record_with_nothing_written_can_be_abandoned() {
    // 拒绝收尾之后，用户仍要有一条明确的路：确认放弃。
    let temp = Temp::new("published-abandon");
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    publish(&ws, &mut guard, RecordState::Published);
    drop(guard);

    let (code, _, stderr) = run(
        temp.path(),
        &["text", "recovery", "abandon", OPERATION, "--yes"],
    );
    assert_eq!(code, 0, "目标全部未改动时应允许放弃：{stderr}");

    let reopened = Workspace::open(temp.path()).expect("重新打开");
    reopened.ensure_writable().expect("放弃后应可写入");
}

#[test]
fn a_published_record_whose_targets_were_written_cannot_be_abandoned() {
    // 目标已是新内容时放弃，等于把已落盘的结果从账上抹掉，必须拒绝。
    let temp = Temp::new("published-written-abandon");
    materialize_target(temp.path());
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    publish(&ws, &mut guard, RecordState::Published);
    drop(guard);

    let (code, stdout, stderr) = run(
        temp.path(),
        &["text", "recovery", "abandon", OPERATION, "--yes"],
    );
    assert_ne!(code, 0, "目标已改写时不应允许放弃：{stdout}");
    assert!(stderr.contains("已不是记录中的旧内容"), "{stderr}");
    assert!(stderr.contains("finish"), "应指出收尾的去路：{stderr}");

    let reopened = Workspace::open(temp.path()).expect("重新打开");
    assert!(reopened.pending_record().expect("读记录").is_some());
}

#[test]
fn a_lookalike_event_from_another_operation_does_not_count_as_done() {
    // 回归：曾经只比对事件簿「最近 N 条」，于是另一笔内容相同的准奏写出的逐字相同的一行，
    // 会被误当成「本批已追记」，让一次根本没写的准奏被报成收尾成功。现在要求
    // 本批之前的历史摘要与记录相符、且本批紧接着它。
    let temp = Temp::new("lookalike");
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    publish(&ws, &mut guard, RecordState::Published);
    drop(guard);

    // 外部进程追记一条编码完全相同的事件（同一事件、同一内容）。
    let mut log = ziyuan_storage::EventLog::new(temp.path());
    let applied = ziyuan_core::CourtEvent::ChangesApplied {
        task: ziyuan_core::TaskId(7),
        skipped: Vec::new(),
    };
    ziyuan_storage::EventStore::append(&mut log, 0, &[applied]).expect("追记外部事件");

    // 目标仍未写：不能因为事件簿里有那一行就报成功。
    let (code, stdout, stderr) = run(
        temp.path(),
        &["text", "recovery", "finish", OPERATION, "--yes"],
    );
    assert_ne!(code, 0, "目标未写时不应报收尾成功：{stdout}");
    assert!(stderr.contains("没有完成"), "{stderr}");

    // 放弃同样不能盲目通过：事件簿里已经有那一行，宁可拒绝让人核对，也不擅自抹掉。
    let (code, _, stderr) = run(
        temp.path(),
        &["text", "recovery", "abandon", OPERATION, "--yes"],
    );
    assert_ne!(code, 0, "事件簿已有同类事件时不应擅自放弃：{stderr}");
    assert!(stderr.contains("已经在事件簿中"), "{stderr}");
}

#[test]
fn finish_accepts_crlf_content_written_verbatim() {
    // 落盘按字节原样写，不做行尾规范化；记录里的摘要是对写后的字节算的，
    // 因此含 CRLF 的目标也应能顺利收尾。这里把这一点钉住，免得日后再猜。
    let temp = Temp::new("crlf");
    let crlf = b"line one\r\nline two\r\n";
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    let mut rec = record(&record_root(ws.root()), RecordState::Published);
    rec.targets[0].after = FileState::Present(ziyuan_storage::content_sha256(crlf));
    guard.reserve().expect("占下奇数世代");
    guard.publish(&rec).expect("写恢复记录");
    drop(guard);
    std::fs::create_dir_all(temp.path().join("docs")).expect("建目标目录");
    std::fs::write(temp.path().join("docs/notes.md"), crlf).expect("写目标文件");

    let (code, _, stderr) = run(
        temp.path(),
        &["text", "recovery", "finish", OPERATION, "--yes"],
    );
    assert_eq!(code, 0, "CRLF 内容应能收尾：{stderr}");
}

#[test]
fn abandon_unblocks_without_touching_targets() {
    let temp = Temp::new("abandon");
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    publish(&ws, &mut guard, RecordState::Abandoned);
    drop(guard);

    // 放弃前写入必须被拒绝（记录仍处于 Prepared 或已放弃但世代为奇数）。
    let reopened = Workspace::open(temp.path()).expect("重新打开");
    assert!(reopened.ensure_writable().is_err(), "未收尾时应拒绝写入");
    drop(reopened);

    let (code, stdout, stderr) = run(
        temp.path(),
        &["text", "recovery", "abandon", OPERATION, "--yes"],
    );
    assert_eq!(code, 0, "放弃应成功：{stderr}");
    assert!(stdout.contains("已放弃"), "{stdout}");

    let reopened = Workspace::open(temp.path()).expect("重新打开");
    reopened.ensure_writable().expect("放弃后应可写入");
    assert_eq!(reopened.generation().expect("读世代号"), 2);
}

#[test]
fn status_json_carries_the_operation_id() {
    let temp = Temp::new("json");
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    publish(&ws, &mut guard, RecordState::Published);
    drop(guard);

    let record_path = temp.path().join(".ziyuan/recovery.json");
    let before = std::fs::read(&record_path).expect("读恢复记录");
    let (code, stdout, _) = run(temp.path(), &["text", "recovery", "status", "--json"]);
    assert_eq!(code, 1);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("输出应为 JSON");
    assert_eq!(value["state"], "published");
    assert_eq!(value["operation_id"], OPERATION);
    assert_eq!(value["task"], 7);
    let next = value["next"].as_str().expect("next");
    assert!(
        next.contains(&format!("ziyuan text recovery finish {OPERATION} --yes")),
        "{next}"
    );
    assert_eq!(std::fs::read(&record_path).expect("重读恢复记录"), before);
    assert_eq!(ws.generation().expect("读代次"), 1);
}

#[test]
fn unsupported_recovery_sources_are_refused_without_touching_evidence() {
    for (version, kind) in [
        (2, None),
        (2, Some("human")),
        (3, Some("model")),
        (1, Some("human")),
    ] {
        let temp = Temp::new("unsupported-source");
        materialize_target(temp.path());
        let ws = Workspace::open(temp.path()).expect("打开工作目录");
        let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
        publish(&ws, &mut guard, RecordState::Published);
        drop(guard);

        let record_path = temp.path().join(".ziyuan/recovery.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&record_path).expect("读恢复记录"))
                .expect("记录 JSON");
        value["format_version"] = serde_json::json!(version);
        if let Some(kind) = kind {
            value["record"]["application"]["kind"] = serde_json::json!(kind);
        }
        std::fs::write(&record_path, serde_json::to_vec(&value).expect("信封 JSON"))
            .expect("放入不支持的恢复记录");
        std::fs::write(
            temp.path().join(".ziyuan/court.log"),
            b"v1\tCLOCK\t120\nunfinished-tail",
        )
        .expect("写入带残行的事件簿");

        let protected = [
            ".ziyuan/recovery.json",
            ".ziyuan/write.generation",
            ".ziyuan/write-protocol",
            ".ziyuan/court.log",
            "docs/notes.md",
        ];
        let before = protected.map(|path| std::fs::read(temp.path().join(path)).expect("读证据"));
        for args in [
            vec!["text", "recovery", "status", "--json"],
            vec!["text", "recovery", "finish", OPERATION, "--yes"],
            vec!["text", "recovery", "abandon", OPERATION, "--yes"],
        ] {
            let (code, stdout, stderr) = run(temp.path(), &args);
            assert_ne!(code, 0, "不支持的记录不能报成功：{stdout}");
            let expected = if version > 2 {
                "更新版本"
            } else {
                "恢复记录损坏"
            };
            assert!(stderr.contains(expected), "{args:?}: {stderr}");
            for (path, bytes) in protected.iter().zip(&before) {
                assert_eq!(
                    std::fs::read(temp.path().join(path)).expect("重读证据"),
                    *bytes,
                    "{args:?} 不得改写 {path}"
                );
            }
            assert_eq!(ws.generation().expect("读代次"), 1);
            assert!(ws.ensure_writable().is_err(), "拒绝后仍须阻断写入");
        }
    }
}
