use super::guard::open_checked_record;
use super::tests::{Child, Temp, assert_no_temps, workspace};
use super::*;
use std::fs::File;

/// A record as a real caller stores it: the root in OS form, which is what the
/// record codec can represent.
pub(super) fn record(ws: &Workspace, state: RecordState) -> RecoveryRecord {
    build_record(&os_path(ws.root()), state)
}

/// The record codec accepts only `/` or `X:\` leading bytes, while a canonical
/// Windows root is verbatim (`\\?\C:\...`). This mirrors the conversion the
/// storage caller must do before publishing; `Workspace` never rewrites the root.
fn os_path(canonical: &Path) -> PathBuf {
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => canonical.to_path_buf(),
    }
}

fn build_record(workspace: &Path, state: RecordState) -> RecoveryRecord {
    use crate::recovery::{ApplicationSource, EventBatch, FileState, TargetState};
    use ziyuan_core::{CourtEvent, TaskId};
    let applied = CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: Vec::new(),
    };
    RecoveryRecord {
        operation_id: "a1b2c3d4e5f60718293a4b5c6d7e8f90".into(),
        workspace: workspace.to_path_buf(),
        generation_before: 0,
        generation_after: 2,
        state,
        application: ApplicationSource {
            task: 7,
            changes_version: "v1".into(),
            skipped: Vec::new(),
        },
        events: EventBatch {
            expected_events: 2,
            expected_bytes: 64,
            history_sha256: "9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c5b4a39281706f5e4d3c2b1a0"
                .into(),
            encoded_events: vec![
                crate::codec::encode_event(&CourtEvent::Clock(1_700_000_000)),
                crate::codec::encode_event(&applied),
            ],
        },
        targets: vec![TargetState {
            path: "docs/notes.md".into(),
            before: FileState::Absent,
            after: FileState::Present(
                "3b1f0f4d2c5a6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f7".into(),
            ),
        }],
    }
}

fn record_path(root: &Temp) -> PathBuf {
    root.0.join(".ziyuan/recovery.json")
}

/// Raw bytes of a valid record, for corruption and version tests.
fn record_bytes(ws: &Workspace, state: RecordState) -> Vec<u8> {
    crate::recovery::encode_record(&record(ws, state)).unwrap()
}

/// The codec error a corrupted file must surface, without matching on message.
enum Expect {
    Corrupt,
    TooLarge,
    Newer,
}
impl Expect {
    fn matches(&self, error: &RecoveryError) -> bool {
        match (self, error) {
            (Self::Corrupt, RecoveryError::Corrupt(_)) => true,
            (Self::TooLarge, RecoveryError::TooLarge { limit }) => {
                *limit == crate::recovery::MAX_RECORD_BYTES
            }
            (Self::Newer, RecoveryError::Newer { found, supported }) => {
                (*found, *supported) == (2, 1)
            }
            _ => false,
        }
    }
}

/// Replace the digest with one that matches the same bytes but altered content:
/// keeps length checks happy while failing the checksum.
fn tampered_digest(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let start = text.find("\"sha256\":\"sha256:").unwrap() + "\"sha256\":\"sha256:".len();
    let mut text = text.into_bytes();
    let head = text[start];
    text[start] = if head == b'0' { b'1' } else { b'0' };
    text
}

#[test]
fn absent_record_and_lock_creates_no_record_file() {
    let root = Temp::new();
    let ws = workspace(&root);
    assert!(ws.pending_record().unwrap().is_none());
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    assert!(ws.pending_record().unwrap().is_none());
    assert!(!record_path(&root).exists());
    assert_eq!(guard.reserve().unwrap(), 1);
    assert!(!record_path(&root).exists());
    guard.finish().unwrap();
    assert!(ws.pending_record().unwrap().is_none());
    assert!(!record_path(&root).exists());
}

#[test]
fn record_removed_after_plain_path_check_is_treated_as_absent() {
    let root = Temp::new();
    let ws = workspace(&root);
    let path = record_path(&root);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, record_bytes(&ws, RecordState::Completed)).unwrap();

    let mut open_error = None;
    let result = open_checked_record(&path, |checked_path| {
        fs::remove_file(checked_path).unwrap();
        let result = File::open(checked_path);
        open_error = result.as_ref().err().map(io::Error::kind);
        result
    });

    assert_eq!(open_error, Some(io::ErrorKind::NotFound));
    assert!(matches!(result, Ok(None)), "{result:?}");
}

#[test]
fn publish_is_single_and_refuses_a_second_operation() {
    let root = Temp::new();
    let ws = workspace(&root);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    // Only prepared and published records may be written at all.
    for state in [RecordState::Completed, RecordState::Abandoned] {
        assert!(matches!(
            guard.publish(&record(&ws, state)),
            Err(WorkspaceError::Unsafe(_))
        ));
    }
    assert!(ws.pending_record().unwrap().is_none());
    guard.publish(&record(&ws, RecordState::Prepared)).unwrap();
    let stored = record(&ws, RecordState::Prepared);
    assert_eq!(ws.pending_record().unwrap().unwrap(), stored);
    let mut other = record(&ws, RecordState::Published);
    other.operation_id = "0f1e2d3c4b5a69788796a5b4c3d2e1f0".into();
    assert!(matches!(
        guard.publish(&other),
        Err(WorkspaceError::RecordExists { .. })
    ));
    assert_eq!(ws.pending_record().unwrap().unwrap(), stored);
    // Republishing the same operation still needs complete/abandon, not a rewrite.
    assert!(matches!(
        guard.publish(&stored),
        Err(WorkspaceError::RecordExists { .. })
    ));
    assert_eq!(ws.pending_record().unwrap().unwrap(), stored);
    assert_no_temps(&root);
    // write.lock, write-protocol and recovery.json.
    assert_eq!(fs::read_dir(root.0.join(".ziyuan")).unwrap().count(), 3);
}

#[test]
fn published_record_blocks_until_completed_finished_and_removed() {
    let root = Temp::new();
    let ws = workspace(&root);
    ws.ensure_writable().unwrap();
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    let operation = "a1b2c3d4e5f60718293a4b5c6d7e8f90";
    assert!(matches!(
        guard.complete(operation),
        Err(WorkspaceError::NoPendingRecord)
    ));
    assert!(matches!(
        guard.abandon(operation),
        Err(WorkspaceError::NoPendingRecord)
    ));
    // Prepare, publish, then reserve the odd generation (spec order).
    guard.publish(&record(&ws, RecordState::Prepared)).unwrap();
    ws.ensure_writable().unwrap();
    assert_eq!(guard.reserve().unwrap(), 1);
    // Bumping prepared to published goes through abandon + republish, not a rewrite.
    assert!(matches!(
        guard.publish(&record(&ws, RecordState::Published)),
        Err(WorkspaceError::RecordExists { .. })
    ));
    assert_eq!(
        ws.pending_record().unwrap().unwrap().state,
        RecordState::Prepared
    );
    guard.abandon(operation).unwrap();
    guard.remove_record().unwrap();
    guard.publish(&record(&ws, RecordState::Published)).unwrap();
    assert!(matches!(
        ws.ensure_writable(),
        Err(WorkspaceError::PendingRecovery { operation_id }) if operation_id == operation
    ));
    assert!(matches!(
        guard.complete("0f1e2d3c4b5a69788796a5b4c3d2e1f0"),
        Err(WorkspaceError::RecordMismatch { .. })
    ));
    assert!(matches!(
        guard.abandon(operation),
        Err(WorkspaceError::RecordMismatch { .. })
    ));
    let completed = guard.complete(operation).unwrap();
    assert_eq!(completed.state, RecordState::Completed);
    assert_eq!(completed.operation_id, operation);
    assert_eq!(guard.generation().unwrap(), 1, "complete must not advance");
    assert!(matches!(
        ws.ensure_writable(),
        Err(WorkspaceError::FinishPending { operation_id }) if operation_id == operation
    ));
    assert_eq!(guard.finish().unwrap(), 2);
    assert!(ws.ensure_writable().is_ok());
    assert!(ws.pending_record().unwrap().is_some());
    guard.remove_record().unwrap();
    assert!(ws.pending_record().unwrap().is_none());
    assert!(!record_path(&root).exists());
    assert_eq!(guard.generation().unwrap(), 2);
    assert!(ws.ensure_writable().is_ok());
    // And a new operation may publish again afterwards.
    guard.publish(&record(&ws, RecordState::Published)).unwrap();
    assert_eq!(guard.reserve().unwrap(), 3);
    assert!(matches!(
        ws.ensure_writable(),
        Err(WorkspaceError::PendingRecovery { .. })
    ));
    assert_no_temps(&root);
}

#[test]
fn abandon_published_requires_the_callers_confirmation() {
    // A published record usually means files may already be written. Abandoning it is
    // only allowed when the caller states nothing happened; a bare refusal leaves the
    // record untouched so the workspace stays blocked.
    let root = Temp::new();
    let ws = workspace(&root);
    let operation = "a1b2c3d4e5f60718293a4b5c6d7e8f90";
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    guard.publish(&record(&ws, RecordState::Published)).unwrap();
    assert_eq!(guard.reserve().unwrap(), 1);

    assert!(matches!(
        guard.abandon_published(operation, Untouched::ruled_out()),
        Err(WorkspaceError::Unsafe(_))
    ));
    assert_eq!(
        ws.pending_record().unwrap().unwrap().state,
        RecordState::Published
    );
    assert!(ws.ensure_writable().is_err(), "still blocked");

    let abandoned = guard
        .abandon_published(operation, Untouched::confirmed())
        .unwrap();
    assert_eq!(abandoned.state, RecordState::Abandoned);
    assert_eq!(guard.generation().unwrap(), 1, "abandon must not advance");
}

#[test]
fn abandon_published_refuses_a_prepared_record() {
    // The published-only entry point must not become a way around the prepared check.
    let root = Temp::new();
    let ws = workspace(&root);
    let operation = "a1b2c3d4e5f60718293a4b5c6d7e8f90";
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    guard.publish(&record(&ws, RecordState::Prepared)).unwrap();
    assert!(matches!(
        guard.abandon_published(operation, Untouched::confirmed()),
        Err(WorkspaceError::RecordMismatch { .. })
    ));
}

#[test]
fn prepared_record_does_not_block_writes() {
    let root = Temp::new();
    let ws = workspace(&root);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    // Private staging: prepared before the odd generation, and it blocks nothing
    // that a plain writer would need (the generation check still applies).
    guard.publish(&record(&ws, RecordState::Prepared)).unwrap();
    ws.ensure_writable().unwrap();
    assert_eq!(guard.reserve().unwrap(), 1);
    assert_eq!(guard.generation().unwrap(), 1);
    let abandoned: RecoveryRecord = guard.abandon("a1b2c3d4e5f60718293a4b5c6d7e8f90").unwrap();
    assert_eq!(abandoned.state, RecordState::Abandoned);
    assert_eq!(guard.generation().unwrap(), 1, "abandon must not advance");
    assert!(matches!(
        guard.abandon("a1b2c3d4e5f60718293a4b5c6d7e8f90"),
        Err(WorkspaceError::RecordMismatch { .. })
    ));
    assert!(matches!(
        guard.complete("a1b2c3d4e5f60718293a4b5c6d7e8f90"),
        Err(WorkspaceError::RecordMismatch { .. })
    ));
    // The terminal abandoned record on an odd generation asks for `finish`.
    assert!(matches!(
        ws.ensure_writable(),
        Err(WorkspaceError::FinishPending { .. })
    ));
    assert_eq!(guard.finish().unwrap(), 2);
    // A terminal record with the generation already even blocks nothing, so a
    // crashed cleanup can never wedge the workspace; it is still removable.
    ws.ensure_writable().unwrap();
    assert_eq!(guard.reserve().unwrap(), 3);
    guard.finish().unwrap();
    guard.remove_record().unwrap();
    assert_eq!(guard.generation().unwrap(), 4);
    assert_no_temps(&root);
}

#[test]
fn odd_generation_blocks_writes_until_finished() {
    let root = Temp::new();
    let ws = workspace(&root);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    guard.publish(&record(&ws, RecordState::Published)).unwrap();
    assert_eq!(guard.reserve().unwrap(), 1);
    assert!(matches!(
        ws.ensure_writable(),
        Err(WorkspaceError::PendingRecovery { .. })
    ));
    guard.complete("a1b2c3d4e5f60718293a4b5c6d7e8f90").unwrap();
    assert!(matches!(
        ws.ensure_writable(),
        Err(WorkspaceError::FinishPending { operation_id })
            if operation_id == "a1b2c3d4e5f60718293a4b5c6d7e8f90"
    ));
    assert_eq!(guard.finish().unwrap(), 2);
    ws.ensure_writable().unwrap();
    guard.remove_record().unwrap();
    assert_eq!(ws.generation().unwrap() % 2, 0);
    assert_no_temps(&root);
}

#[test]
fn corrupt_and_newer_records_are_reported_and_never_overwritten() {
    let root = Temp::new();
    let ws = workspace(&root);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    let path = record_path(&root);
    let valid = record_bytes(&ws, RecordState::Published);
    let mut bad_json = valid.clone();
    bad_json.truncate(valid.len() / 2);
    let mut oversized = valid.clone();
    oversized.resize(crate::recovery::MAX_RECORD_BYTES + 1, b' ');
    let newer = String::from_utf8(valid.clone())
        .unwrap()
        .replace("\"format_version\":1", "\"format_version\":2")
        .into_bytes();
    let cases: [(&[u8], Expect); 4] = [
        (&bad_json, Expect::Corrupt),
        (&tampered_digest(&valid), Expect::Corrupt),
        (&oversized, Expect::TooLarge),
        (&newer, Expect::Newer),
    ];
    for (bytes, expected) in cases {
        fs::write(&path, bytes).unwrap();
        let pending = ws.pending_record().unwrap_err();
        assert!(
            matches!(&pending, WorkspaceError::Recovery(e) if expected.matches(e)),
            "{}",
            pending
        );
        let blocked = ws.ensure_writable().unwrap_err();
        assert!(
            matches!(&blocked, WorkspaceError::Recovery(e) if expected.matches(e)),
            "{}",
            blocked
        );
        assert_eq!(fs::read(&path).unwrap(), bytes, "record must not be reset");
        // An unreadable record is never treated as absent, so the caller cannot
        // publish over it either way; a decoded-but-corrupt record is refused
        // outright and anything else fails before the write as well.
        assert!(guard.publish(&record(&ws, RecordState::Prepared)).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    assert_no_temps(&root);
    fs::remove_file(&path).unwrap();
    assert!(matches!(
        guard.complete("a1b2c3d4e5f60718293a4b5c6d7e8f90"),
        Err(WorkspaceError::NoPendingRecord)
    ));
    assert!(matches!(
        guard.abandon("a1b2c3d4e5f60718293a4b5c6d7e8f90"),
        Err(WorkspaceError::NoPendingRecord)
    ));
    assert!(matches!(
        guard.remove_record(),
        Err(WorkspaceError::NoPendingRecord)
    ));
    assert_no_temps(&root);
}

#[test]
fn record_path_must_be_a_regular_file() {
    let root = Temp::new();
    let ws = workspace(&root);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    fs::create_dir(record_path(&root)).unwrap();
    assert!(matches!(
        ws.pending_record(),
        Err(WorkspaceError::Unsafe(_))
    ));
    assert!(matches!(
        ws.ensure_writable(),
        Err(WorkspaceError::Unsafe(_))
    ));
    assert!(matches!(
        guard.publish(&record(&ws, RecordState::Prepared)),
        Err(WorkspaceError::Unsafe(_))
    ));
    assert!(matches!(
        guard.remove_record(),
        Err(WorkspaceError::Unsafe(_))
    ));
    assert!(record_path(&root).is_dir());
    fs::remove_dir(record_path(&root)).unwrap();
    assert_no_temps(&root);
}

#[cfg(unix)]
#[test]
fn symlinked_record_file_is_refused() {
    use std::os::unix::fs::symlink;
    let root = Temp::new();
    let target = Temp::new();
    let ws = workspace(&root);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    let outside = target.0.join("outside.json");
    fs::write(&outside, b"sentinel").unwrap();
    symlink(&outside, record_path(&root)).unwrap();
    assert!(matches!(
        ws.pending_record(),
        Err(WorkspaceError::Unsafe(_))
    ));
    assert!(matches!(
        ws.ensure_writable(),
        Err(WorkspaceError::Unsafe(_))
    ));
    assert!(matches!(
        guard.publish(&record(&ws, RecordState::Prepared)),
        Err(WorkspaceError::Unsafe(_))
    ));
    assert!(matches!(
        guard.remove_record(),
        Err(WorkspaceError::Unsafe(_))
    ));
    fs::remove_file(record_path(&root)).unwrap();
    assert_eq!(fs::read(&outside).unwrap(), b"sentinel");
    assert_eq!(fs::read_dir(&target.0).unwrap().count(), 1);
    assert_no_temps(&root);
}

#[test]
fn record_for_another_workspace_is_refused() {
    let root = Temp::new();
    let other = Temp::new();
    let ws = workspace(&root);
    let other_ws = workspace(&other);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    for state in [RecordState::Prepared, RecordState::Published] {
        assert!(matches!(
            guard.publish(&record(&other_ws, state)),
            Err(WorkspaceError::Unsafe(_))
        ));
    }
    assert!(ws.pending_record().unwrap().is_none());
    // A relative workspace is rejected by the codec before the root comparison;
    // either way nothing is written.
    let mut relative = record(&ws, RecordState::Prepared);
    relative.workspace = PathBuf::from(".ziyuan");
    assert!(guard.publish(&relative).is_err());
    // The comparison is byte-for-byte on the stored path: recovery.rs does not
    // canonicalize, so a textually different root is refused even when it names
    // the same directory.
    let unresolved = root.0.join("..").join(root.0.file_name().unwrap());
    assert!(
        unresolved.is_dir(),
        "the path resolves to the same directory"
    );
    assert!(matches!(
        guard.publish(&build_record(&unresolved, RecordState::Prepared)),
        Err(WorkspaceError::Unsafe(_))
    ));
    assert!(ws.pending_record().unwrap().is_none());
    assert_no_temps(&root);
}

struct RecoveryChild(Child);
impl RecoveryChild {
    fn publish(root: &Temp) -> Self {
        // The workspace must exist before the child opens it.
        drop(Workspace::open(&root.0).unwrap());
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "workspace::recovery_tests::child_publishes_a_recovery_record",
                "--nocapture",
            ])
            .env("ZIYUAN_WORKSPACE_LOCK_TEST_ROOT", &root.0)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut child = Self(Child(child));
        let deadline = Instant::now() + Duration::from_secs(8);
        while !root.0.join("published").exists() {
            assert!(
                child.0.0.try_wait().unwrap().is_none(),
                "child exited before publishing"
            );
            assert!(Instant::now() < deadline, "child failed to publish");
            std::thread::sleep(Duration::from_millis(10));
        }
        child
    }
}

#[test]
fn child_publishes_a_recovery_record() {
    let Some(root) = std::env::var_os("ZIYUAN_WORKSPACE_LOCK_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let ws = Workspace::open(&root).unwrap();
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    guard.publish(&record(&ws, RecordState::Published)).unwrap();
    guard.reserve().unwrap();
    fs::write(root.join("published"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !root.join("release").exists() {
        assert!(Instant::now() < deadline, "parent never released child");
        std::thread::sleep(Duration::from_millis(10));
    }
    guard.complete("a1b2c3d4e5f60718293a4b5c6d7e8f90").unwrap();
    guard.finish().unwrap();
}

#[test]
fn pending_recovery_from_another_process_blocks_until_finished() {
    let root = Temp::new();
    let ws = workspace(&root);
    let mut child = RecoveryChild::publish(&root);
    assert!(matches!(
        ws.ensure_writable(),
        Err(WorkspaceError::PendingRecovery { operation_id })
            if operation_id == "a1b2c3d4e5f60718293a4b5c6d7e8f90"
    ));
    fs::write(root.0.join("release"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(status) = child.0.0.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(Instant::now() < deadline, "child failed to exit");
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::remove_file(root.0.join("published")).unwrap();
    fs::remove_file(root.0.join("release")).unwrap();
    assert_eq!(ws.generation().unwrap(), 2);
    ws.ensure_writable().unwrap();
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    assert_eq!(
        ws.pending_record().unwrap().unwrap().state,
        RecordState::Completed
    );
    guard.remove_record().unwrap();
    assert_eq!(guard.reserve().unwrap(), 3);
    assert_no_temps(&root);
}

#[test]
fn timeout_display_is_human_readable() {
    assert_eq!(
        WorkspaceError::Timeout {
            waited: Duration::from_secs(5),
        }
        .to_string(),
        "等待工作区写入锁超过 5 秒，请稍后重试"
    );
    assert_eq!(
        WorkspaceError::Timeout {
            waited: Duration::from_millis(2500),
        }
        .to_string(),
        "等待工作区写入锁超过 2.5 秒，请稍后重试"
    );
    assert_eq!(
        WorkspaceError::Timeout {
            waited: Duration::from_millis(350),
        }
        .to_string(),
        "等待工作区写入锁超过 350 毫秒，请稍后重试"
    );
}
