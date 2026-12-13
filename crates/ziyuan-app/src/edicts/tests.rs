use super::apply::{sweep_protection, unprotected_problem};
use super::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use ziyuan_storage::WorkspaceError;

/// 记录读不出来时必须退回「不清理」——换成空集就会变成「读不出反而照常清理」。
#[test]
fn sweep_protection_fails_closed_when_the_record_is_unreadable() {
    let unreadable = Err(WorkspaceError::Corrupt("x".into()));
    assert_eq!(sweep_protection(&unreadable), None);
}

/// 记录读得出来时原样交出受保护集合，清理器据此跳过仍被引用的项。
#[test]
fn sweep_protection_carries_the_set_when_the_record_reads() {
    let set = BTreeSet::from(["src/main.rs".to_string()]);
    let protected = Ok(set.clone());
    assert_eq!(sweep_protection(&protected), Some(&set));
}

/// 清理诊断的路径只说「工作区」，不把绝对路径交给原样打 stderr 的调用方。
#[test]
fn unprotected_problem_names_only_the_workspace() {
    let error = WorkspaceError::Unsafe(r"\\?\C:\work\repo\.ziyuan\recovery.json".into());
    let problem = unprotected_problem(&error);
    assert_eq!(problem.path, PathBuf::from("."));
    assert!(!problem.path.is_absolute());
    assert!(
        problem.message.contains("本轮未清理临时文件"),
        "{}",
        problem.message
    );
    assert!(
        !problem.message.contains("recovery.json"),
        "{}",
        problem.message
    );
    assert!(!problem.message.contains(r"\\?\"), "{}", problem.message);
}
fn temp_court(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ziyuan-revert-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn setup_applied_edict(
    root: &Path,
    changes: Vec<FileChange>,
    skipped: Vec<u32>,
) -> (Session<ziyuan_storage::EventLog>, TaskId) {
    let mut session = Session::found(ziyuan_storage::EventLog::new(root)).unwrap();
    let mut seal = Seal::default();
    seal.capabilities.insert(Capability::WriteFile);
    let edict = session
        .issue(Department::Works, "改动测试".into(), seal)
        .unwrap();
    let worker = session.court().route(&edict).unwrap().worker;
    let task = edict.id;
    let mut log = ziyuan_storage::EventLog::new(root);
    let expected = log.load().unwrap().len();
    log.append(
        expected,
        &[
            CourtEvent::TaskAssigned {
                task,
                worker,
                model: None,
            },
            CourtEvent::ChangesProposed { task, changes },
            CourtEvent::TaskCompleted {
                task,
                worker,
                summary: "完成".into(),
            },
        ],
    )
    .unwrap();
    session.apply_changes(task, root, skipped).unwrap();
    (session, task)
}

#[test]
fn revert_restores_modified_deletes_created_recreates_deleted_and_is_idempotent() {
    let root = temp_court("full");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/mod.rs"), "fn old() {}\n").unwrap();
    std::fs::write(root.join("src/gone.rs"), "// removed\n").unwrap();

    let (mut session, task) = setup_applied_edict(
        &root,
        vec![
            FileChange {
                path: "src/mod.rs".into(),
                before: Some("fn old() {}\n".into()),
                after: "fn new() {}\n".into(),
                deleted: false,
            },
            FileChange {
                path: "src/added.rs".into(),
                before: None,
                after: "pub const ADDED: i32 = 1;\n".into(),
                deleted: false,
            },
            FileChange {
                path: "src/gone.rs".into(),
                before: Some("// removed\n".into()),
                after: String::new(),
                deleted: true,
            },
        ],
        Vec::new(),
    );
    assert_eq!(
        std::fs::read_to_string(root.join("src/mod.rs")).unwrap(),
        "fn new() {}\n"
    );
    assert!(root.join("src/added.rs").exists());
    assert!(!root.join("src/gone.rs").exists());

    let events_before = ziyuan_storage::EventLog::new(&root).load().unwrap().len();
    let preview = session.preview_revert(task, &root).unwrap();
    assert!(preview.safe);
    assert_eq!(preview.reverted, 0);
    assert_eq!(preview.skipped, 0);
    assert_eq!(
        preview.files,
        vec![
            RevertFilePreview {
                path: "src/mod.rs".into(),
                action: RevertAction::Restore,
                status: RevertStatus::Ready,
            },
            RevertFilePreview {
                path: "src/added.rs".into(),
                action: RevertAction::DeleteCreated,
                status: RevertStatus::Ready,
            },
            RevertFilePreview {
                path: "src/gone.rs".into(),
                action: RevertAction::RecreateDeleted,
                status: RevertStatus::Ready,
            },
        ]
    );

    // 版本号不符即拒绝且不动盘
    let bad_ver = session.revert_changes(task, &root, Some("sha256:wrong"));
    assert!(matches!(bad_ver, Err(AppError::Apply(_))));
    assert!(root.join("src/added.rs").exists());

    // 正确版本号执行回滚
    let done = session
        .revert_changes(task, &root, Some(&preview.version))
        .unwrap();
    assert!(done.safe);
    assert_eq!(done.reverted, 3);
    assert_eq!(done.skipped, 0);
    assert_eq!(
        std::fs::read_to_string(root.join("src/mod.rs")).unwrap(),
        "fn old() {}\n"
    );
    assert!(!root.join("src/added.rs").exists());
    assert_eq!(
        std::fs::read_to_string(root.join("src/gone.rs")).unwrap(),
        "// removed\n"
    );

    // 不追加新事件类型（零日志兼容变动）
    let events_after = ziyuan_storage::EventLog::new(&root).load().unwrap().len();
    assert_eq!(events_before, events_after);

    // 二次回滚幂等跳过全部文件
    let second = session.revert_changes(task, &root, None).unwrap();
    assert!(second.safe);
    assert_eq!(second.reverted, 0);
    assert_eq!(second.skipped, 3);
    assert!(
        second
            .files
            .iter()
            .all(|f| f.status == RevertStatus::AlreadyReverted)
    );

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn revert_fails_closed_on_diverged_file_and_respects_skipped_hunks() {
    let root = temp_court("diverged");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.rs"), "a1\n").unwrap();
    std::fs::write(root.join("src/b.rs"), "b1\n").unwrap();
    std::fs::write(root.join("src/c.rs"), "c1\n").unwrap();

    // 第 3 段（src/c.rs）在准奏时被跳过，因此只有 a.rs 与 b.rs 落盘。
    let (mut session, task) = setup_applied_edict(
        &root,
        vec![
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
            FileChange {
                path: "src/c.rs".into(),
                before: Some("c1\n".into()),
                after: "c2\n".into(),
                deleted: false,
            },
        ],
        vec![3],
    );
    assert_eq!(
        std::fs::read_to_string(root.join("src/c.rs")).unwrap(),
        "c1\n"
    );

    // 后续有人修改了 src/b.rs，src/a.rs 仍为 a2。
    std::fs::write(root.join("src/b.rs"), "b3-manual\n").unwrap();

    let preview = session.preview_revert(task, &root).unwrap();
    assert!(!preview.safe);
    assert_eq!(preview.files.len(), 2); // c.rs 未落盘，不入回滚清单
    assert_eq!(preview.files[0].status, RevertStatus::Ready);
    assert_eq!(preview.files[1].status, RevertStatus::Diverged);

    // fail-closed：拒绝回滚且 src/a.rs 也保持原样未被改写！
    let err = session.revert_changes(task, &root, None).unwrap_err();
    assert!(err.to_string().contains("src/b.rs"), "{err}");
    assert_eq!(
        std::fs::read_to_string(root.join("src/a.rs")).unwrap(),
        "a2\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("src/b.rs")).unwrap(),
        "b3-manual\n"
    );

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn revert_rejects_proposed_and_discarded_edicts() {
    let root = temp_court("states");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.rs"), "old\n").unwrap();
    let mut session = Session::found(ziyuan_storage::EventLog::new(&root)).unwrap();
    let mut seal = Seal::default();
    seal.capabilities.insert(Capability::WriteFile);
    let edict = session
        .issue(Department::Works, "待决".into(), seal)
        .unwrap();
    let worker = session.court().route(&edict).unwrap().worker;
    let task = edict.id;
    let mut log = ziyuan_storage::EventLog::new(&root);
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
                changes: vec![FileChange {
                    path: "src/a.rs".into(),
                    before: Some("old\n".into()),
                    after: "new\n".into(),
                    deleted: false,
                }],
            },
            CourtEvent::TaskCompleted {
                task,
                worker,
                summary: "完".into(),
            },
        ],
    )
    .unwrap();

    let err = session.preview_revert(task, &root).unwrap_err();
    assert!(err.to_string().contains("尚未落盘"), "{err}");

    session.discard_changes(task).unwrap();
    let err = session.preview_revert(task, &root).unwrap_err();
    assert!(err.to_string().contains("已驳回"), "{err}");

    std::fs::remove_dir_all(root).unwrap();
}
