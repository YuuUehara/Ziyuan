use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use super::*;
use ziyuan_core::GovernanceMode;

fn temp_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ziyuan-storage-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn reform(mode: GovernanceMode) -> CourtEvent {
    CourtEvent::InstitutionReformed(mode)
}

#[test]
fn stale_writer_gets_conflict_and_writes_nothing() {
    let root = temp_root("conflict");
    let (mut a, mut b) = (EventLog::new(&root), EventLog::new(&root));
    a.append(0, &[CourtEvent::Founded(GovernanceMode::Chancellor)])
        .unwrap();
    let err = b.append(0, &[reform(GovernanceMode::Cabinet)]).unwrap_err();
    assert!(matches!(
        err,
        StorageError::Conflict {
            expected: 0,
            actual: 1
        }
    ));
    b.append(1, &[reform(GovernanceMode::Cabinet)]).unwrap();
    assert_eq!(a.load().unwrap().len(), 2);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn ready_runs_only_after_checks_and_its_refusal_writes_nothing() {
    let root = temp_root("append-ready");
    let mut log = EventLog::new(&root);
    log.append(0, &[CourtEvent::Founded(GovernanceMode::Chancellor)])
        .unwrap();
    let expected = log.load().unwrap();
    let event = reform(GovernanceMode::Cabinet);
    let path = root.join(".ziyuan/court.log");
    let before = fs::read(&path).unwrap();

    let mut called = false;
    let stale: &[CourtEvent] = &[];
    let result = log.append_if_unchanged_then(stale, std::slice::from_ref(&event), || {
        called = true;
        Ok::<(), ()>(())
    });
    assert!(matches!(result, Err(StorageError::Conflict { .. })));
    assert!(!called, "条数核对失败时不得调用 ready");
    assert_eq!(fs::read(&path).unwrap(), before);

    let refused =
        log.append_if_unchanged_then(&expected, std::slice::from_ref(&event), || Err("拒绝"));
    assert!(matches!(refused, Ok(Err("拒绝"))));
    assert_eq!(fs::read(&path).unwrap(), before, "ready 拒绝时不得追加");

    let accepted =
        log.append_if_unchanged_then(&expected, std::slice::from_ref(&event), || Ok::<(), ()>(()));
    assert!(matches!(accepted, Ok(Ok(()))));
    assert_eq!(log.load().unwrap(), [expected[0].clone(), event]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn prefix_append_rejects_growth_and_same_length_replacement_without_writing() {
    let root = temp_root("prefix-conflict");
    let mut log = EventLog::new(&root);
    log.append(0, &[CourtEvent::Founded(GovernanceMode::Chancellor)])
        .unwrap();
    let expected = log.load().unwrap(); // Also populate the incremental cursor.
    let event = reform(GovernanceMode::Cabinet);
    let path = root.join(".ziyuan/court.log");
    let replacement = format!(
        "{}\nunfinished",
        encode_event_line(&CourtEvent::Founded(GovernanceMode::Cabinet))
    );
    fs::write(&path, &replacement).unwrap();
    assert!(matches!(
        log.append_if_unchanged(&expected, std::slice::from_ref(&event)),
        Err(StorageError::PrefixChanged)
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), replacement);
    let current = EventLog::new(&root).load().unwrap();
    log.append_if_unchanged(&current, std::slice::from_ref(&event))
        .unwrap();
    assert_eq!(log.load().unwrap(), [current[0].clone(), event.clone()]);
    let before = fs::read(&path).unwrap();
    assert!(matches!(
        log.append_if_unchanged(&current, std::slice::from_ref(&event)),
        Err(StorageError::Conflict {
            expected: 1,
            actual: 2
        })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn load_where_keeps_matches_within_upto() {
    let root = temp_root("where");
    let mut log = EventLog::new(&root);
    let tool = |task, ok| CourtEvent::ToolInvoked {
        task: ziyuan_core::TaskId(task),
        tool: "read_file".into(),
        args_json: "{}".into(),
        ok,
    };
    log.append(
        0,
        &[
            CourtEvent::Founded(GovernanceMode::Chancellor),
            tool(1, true),
            tool(2, true),
            tool(1, false),
            tool(1, true),
        ],
    )
    .unwrap();
    let keep = |e: &CourtEvent| matches!(e, CourtEvent::ToolInvoked { task, .. } if task.0 == 1);
    // 第 5 条在 `upto` 之外，不取。
    assert_eq!(
        log.load_where(4, &keep).unwrap(),
        [tool(1, true), tool(1, false)]
    );
    assert_eq!(MemoryEventLog::default().load_where(9, &keep).unwrap(), []);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_missing_log_hashes_like_an_empty_log() {
    // 恢复记录要存 `history_sha256`，它必须是 64 位十六进制。事件簿尚未创建时
    // 若返回空字符串，记录就无法通过校验；两种「没有事件」的情形须给出同一个值。
    let root = temp_root("missing-log");
    let mut log = EventLog::new(&root);
    let missing = log.history_sha256_at_most(0).unwrap().unwrap();
    assert_eq!(
        missing, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        "不存在的日志应等于空输入的 SHA-256"
    );
    // 建一个存在但零事件的文件，摘要必须相同。
    log.append(0, &[]).unwrap();
    assert_eq!(log.history_sha256_at_most(0).unwrap().unwrap(), missing);
}

#[test]
fn torn_tail_is_ignored_then_trimmed() {
    let root = temp_root("torn");
    let mut log = EventLog::new(&root);
    log.append(0, &[CourtEvent::Founded(GovernanceMode::Chancellor)])
        .unwrap();
    // 模拟写到一半时崩溃。
    let mut file = OpenOptions::new().append(true).open(&log.path).unwrap();
    file.write_all(b"v1\tREFORMED\tcab").unwrap();
    drop(file); // Windows 删不掉仍开着的文件。
    assert_eq!(log.load().unwrap().len(), 1);
    log.append(1, &[reform(GovernanceMode::DirectRule)])
        .unwrap();
    assert_eq!(
        log.load().unwrap(),
        [
            CourtEvent::Founded(GovernanceMode::Chancellor),
            reform(GovernanceMode::DirectRule)
        ]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn incremental_reads_see_other_writers_and_survive_replacement() {
    use GovernanceMode::*;
    let root = temp_root("incremental");
    let (mut a, mut b) = (EventLog::new(&root), EventLog::new(&root));
    assert_eq!(a.load_since(0).unwrap(), []);
    a.append(0, &[CourtEvent::Founded(Chancellor)]).unwrap();
    assert_eq!(a.load_since(1).unwrap(), []);
    // b 追加两条：a 只读到新增的两条；a 的游标随后据此核对追加。
    b.append(1, &[reform(Cabinet), reform(DirectRule)]).unwrap();
    assert_eq!(
        a.load_since(1).unwrap(),
        [reform(Cabinet), reform(DirectRule)]
    );
    assert!(matches!(
        a.append(1, &[reform(Chancellor)]),
        Err(StorageError::Conflict {
            expected: 1,
            actual: 3
        })
    ));
    a.append(3, &[reform(Chancellor)]).unwrap();
    // 游标超前于调用者：从头读，跳过已有的。
    assert_eq!(
        a.load_since(2).unwrap(),
        [reform(DirectRule), reform(Chancellor)]
    );
    assert!(matches!(
        b.load_since(9),
        Err(StorageError::Conflict {
            expected: 9,
            actual: 4
        })
    ));
    // 坏行的行号按全文计。
    let mut file = OpenOptions::new().append(true).open(&a.path).unwrap();
    file.write_all(b"v1\tREFORMED\tnope\n").unwrap();
    drop(file);
    assert!(matches!(
        a.load_since(4),
        Err(StorageError::Corrupt { line: 5, .. })
    ));
    // 文件被删除重建（更短、内容不同）：游标作废，从头读。
    fs::remove_file(&a.path).unwrap();
    b.append(0, &[CourtEvent::Founded(Cabinet)]).unwrap();
    assert!(matches!(
        a.load_since(4),
        Err(StorageError::Conflict { actual: 1, .. })
    ));
    assert_eq!(a.load().unwrap(), [CourtEvent::Founded(Cabinet)]);
    // 重建得更长、游标处不在行首：同样从头读。
    fs::remove_file(&a.path).unwrap();
    let long = CourtEvent::EmperorRetreat(true);
    b.append(0, &[reform(Cabinet), long.clone(), long.clone()])
        .unwrap();
    // 已有的一条不再可信：报冲突，调用者从头读。
    assert!(matches!(
        a.load_since(1),
        Err(StorageError::Conflict { actual: 3, .. })
    ));
    assert_eq!(a.load_since(1).unwrap(), [long.clone(), long]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn inspect_reports_the_oldest_release_that_can_open_the_log() {
    let root = temp_root("inspect");
    let log = EventLog::new(&root);
    let path = root.join(".ziyuan/court.log");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    // v0.1 写下的事件簿：v0.1 即可打开。
    fs::write(
        &path,
        "v1\tFOUNDED\tchancellor\nv1\tEDICT\t1\tworks\te69fa5\n",
    )
    .unwrap();
    let r = log.inspect().unwrap();
    assert_eq!((r.events, r.readable_since, r.first_needing), (2, 1, None));
    // 第 3 行复核（v0.3 起）、第 4 行授外藩的诏令（v0.5 起）、末尾残行。
    let mut file = OpenOptions::new().append(true).open(&path).unwrap();
    file.write_all(b"v1\tRETREAT\t1\nv1\tEDICT\t2\tworks\t78\tmcp:docs\t2e\nv1\tAPPRO")
        .unwrap();
    let r = log.inspect().unwrap();
    assert_eq!((r.events, r.torn_tail), (4, true));
    assert_eq!(
        (r.readable_since, r.first_needing),
        (5, Some((4, "edict".into())))
    );
    assert!(r.problem.is_none());
    // 更新版本写入的一行：指出行号，其后不查。
    fs::write(
        &path,
        "v1\tFOUNDED\tchancellor\nv1\tCOURT_BANQUET\t1\nv1\tRETREAT\t1\n",
    )
    .unwrap();
    let r = log.inspect().unwrap();
    assert!(
        matches!(r.problem, Some(StorageError::Newer { line: 2, .. })),
        "{r:?}"
    );
    assert_eq!((r.events, r.readable_since), (2, 1));
}

#[test]
fn translation_events_need_release_1_2_0() {
    let root = temp_root("inspect-translation");
    let log = EventLog::new(&root);
    let path = root.join(".ziyuan/court.log");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let reopen = codec::encode_event(&CourtEvent::TranslationReopened {
        project: "0123456789abcdef0123456789abcdef".into(),
        block: "c0001-b0001".into(),
        reason: "重译".into(),
    });
    fs::write(&path, format!("v1\tFOUNDED\tchancellor\n{reopen}\n")).unwrap();
    let r = log.inspect().unwrap();
    assert!(r.problem.is_none(), "{r:?}");
    assert_eq!(
        (r.readable_since, r.first_needing),
        (17, Some((2, "transreopen".into())))
    );
    assert_eq!(release_name(r.readable_since), "1.2.0");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn events_from_a_newer_version_ask_for_an_upgrade() {
    let root = temp_root("newer");
    let mut log = EventLog::new(&root);
    log.append(0, &[CourtEvent::Founded(GovernanceMode::Chancellor)])
        .unwrap();
    let mut file = OpenOptions::new().append(true).open(&log.path).unwrap();
    file.write_all(b"v1\tCOURT_BANQUET\t1\n").unwrap();
    drop(file);
    let err = log.load_since(1).unwrap_err();
    assert!(matches!(err, StorageError::Newer { line: 2, .. }), "{err}");
    assert!(err.to_string().contains("请升级"), "{err}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn executor_lock_is_exclusive_until_dropped() {
    let root = temp_root("executor");
    let log = EventLog::new(&root);
    let held = log.try_lock_executor().unwrap();
    assert!(held.is_some());
    assert!(EventLog::new(&root).try_lock_executor().unwrap().is_none());
    drop(held);
    assert!(log.try_lock_executor().unwrap().is_some());
    fs::remove_dir_all(root).unwrap();
}
