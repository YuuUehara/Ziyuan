use super::recovery_tests::record;
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);
pub(super) struct Temp(pub(super) PathBuf);
impl Temp {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "ziyuan-workspace-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn readonly_generation_creates_nothing_and_root_must_exist() {
    let root = Temp::new();
    let ws = Workspace::open(&root.0).unwrap();
    assert_eq!(ws.root(), root.0.canonicalize().unwrap());
    assert_eq!(ws.generation().unwrap(), 0);
    assert_eq!(ws.write_protocol().unwrap(), None);
    ws.ensure_writable().unwrap();
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
    assert!(Workspace::open(root.0.join("missing")).is_err());
    let file = root.0.join("file");
    fs::write(&file, "").unwrap();
    assert!(Workspace::open(file).is_err());
    assert_eq!(DEFAULT_WRITE_LOCK_TIMEOUT, Duration::from_secs(5));
    assert_eq!(WRITE_PROTOCOL, 2);
}

pub(super) struct Child(pub(super) std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Child {
    fn holding(root: &Temp) -> Self {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "workspace::tests::child_holds_the_write_lock",
                "--nocapture",
            ])
            .env("ZIYUAN_WORKSPACE_LOCK_TEST_ROOT", &root.0)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut child = Self(child);
        let deadline = Instant::now() + Duration::from_secs(8);
        while !root.0.join("held").exists() {
            assert!(
                child.0.try_wait().unwrap().is_none(),
                "child exited before holding lock"
            );
            assert!(Instant::now() < deadline, "child failed to acquire lock");
            std::thread::sleep(Duration::from_millis(10));
        }
        child
    }
    fn release(mut self, root: &Temp) {
        fs::write(root.0.join("release"), "").unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert!(status.success());
                break;
            }
            assert!(Instant::now() < deadline, "child failed to exit");
            std::thread::sleep(Duration::from_millis(10));
        }
        fs::remove_file(root.0.join("held")).unwrap();
        fs::remove_file(root.0.join("release")).unwrap();
    }
}

#[test]
fn child_holds_the_write_lock() {
    let Some(root) = std::env::var_os("ZIYUAN_WORKSPACE_LOCK_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let ws = Workspace::open(&root).unwrap();
    let _guard = ws.lock(LockScope::Workspace).unwrap();
    fs::write(root.join("held"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !root.join("release").exists() {
        assert!(Instant::now() < deadline, "parent never released child");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn cross_process_exclusion_and_killed_holder_release() {
    let root = Temp::new();
    let ws = workspace(&root);
    let child = Child::holding(&root);
    assert!(matches!(
        ws.lock(LockScope::Workspace),
        Err(WorkspaceError::Timeout { .. })
    ));
    child.release(&root);
    drop(ws.lock(LockScope::Workspace).unwrap());
    let child = Child::holding(&root);
    drop(child); // Kill and reap while it still holds the OS lock.
    fs::remove_file(root.0.join("held")).unwrap();
    let successor = Child::holding(&root);
    successor.release(&root);
    drop(ws.lock(LockScope::Workspace).unwrap());
}

#[test]
fn in_process_and_os_wait_share_one_timeout_budget() {
    let root = Temp::new();
    let ws = workspace(&root);
    let local = ws.lock(LockScope::Workspace).unwrap();
    // Keep the reservation but let the child own the OS lock. This forces
    // the waiter through both independent waiting stages deterministically.
    local._file.unlock().unwrap();
    let child = Child::holding(&root);
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        let start = Instant::now();
        started_tx.send(()).unwrap();
        let result = ws
            .with_lock_timeout(Duration::from_millis(1000))
            .lock(LockScope::Workspace);
        done_tx
            .send((
                matches!(result, Err(WorkspaceError::Timeout { .. })),
                start.elapsed(),
            ))
            .unwrap();
    });
    started_rx.recv().unwrap();
    assert!(done_rx.recv_timeout(Duration::from_millis(600)).is_err());
    drop(local);
    let (timed_out, elapsed) = done_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    thread.join().unwrap();
    assert!(timed_out);
    assert!(elapsed >= Duration::from_millis(900), "{elapsed:?}");
    assert!(
        elapsed < Duration::from_millis(1450),
        "timeout budget restarted: {elapsed:?}"
    );
    child.release(&root);
}

#[test]
fn generation_reads_strict_bounded_decimal() {
    let root = Temp::new();
    let ws = workspace(&root);
    fs::create_dir(root.0.join(".ziyuan")).unwrap();
    let path = root.0.join(".ziyuan/write.generation");
    for (bytes, expected) in [
        (b"42\n".as_slice(), 42),
        (b"0000000000000000000000000000001\n", 1),
        (b"18446744073709551615\n", u64::MAX),
    ] {
        fs::write(&path, bytes).unwrap();
        assert_eq!(ws.generation().unwrap(), expected);
    }
    for bytes in [
        b"".as_slice(),
        b"1",
        b"1\r\n",
        b"-1\n",
        b"+1\n",
        b" 1\n",
        b"1\n2\n",
        b"\xff\n",
        b"18446744073709551616\n",
        &[b'0'; 33],
    ] {
        fs::write(&path, bytes).unwrap();
        assert!(
            matches!(ws.generation(), Err(WorkspaceError::Corrupt(_))),
            "{bytes:?}"
        );
    }
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(matches!(ws.generation(), Err(WorkspaceError::Unsafe(_))));
}

#[test]
fn generation_transitions_and_overflow_preserve_state() {
    let root = Temp::new();
    let ws = workspace(&root);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    assert_eq!(guard.generation().unwrap(), 0);
    assert!(matches!(
        guard.finish(),
        Err(WorkspaceError::NotStarted { generation: 0 })
    ));
    assert_eq!(guard.begin().unwrap(), 1);
    assert!(matches!(
        guard.begin(),
        Err(WorkspaceError::Unfinished { generation: 1 })
    ));
    assert_eq!(guard.finish().unwrap(), 2);
    assert!(matches!(
        guard.finish(),
        Err(WorkspaceError::NotStarted { generation: 2 })
    ));
    assert_eq!(guard.begin().unwrap(), 3);
    drop(guard);
    assert_eq!(ws.generation().unwrap(), 3, "drop must not auto-complete");
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    assert!(matches!(
        guard.begin(),
        Err(WorkspaceError::Unfinished { generation: 3 })
    ));
    let path = root.0.join(".ziyuan/write.generation");
    fs::write(&path, format!("{}\n", u64::MAX - 1)).unwrap();
    assert_eq!(guard.begin().unwrap(), u64::MAX);
    let before = fs::read(&path).unwrap();
    assert!(matches!(guard.finish(), Err(WorkspaceError::Corrupt(_))));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_no_temps(&root);
}

#[test]
fn concurrent_readers_observe_200_complete_cycles_without_io_errors() {
    use std::sync::atomic::AtomicBool;
    let root = Temp::new();
    let ws = workspace(&root);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let done = Arc::new(AtomicBool::new(false));
    let reader_ws = ws.clone();
    let reader_barrier = barrier.clone();
    let reader_done = done.clone();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        reader_barrier.wait();
        assert_eq!(reader_ws.generation().unwrap(), 0);
        ready_tx.send(()).unwrap();
        let mut count = 0;
        while !reader_done.load(Ordering::Acquire) {
            let generation = reader_ws.generation().unwrap();
            assert!(generation <= 400);
            count += 1;
        }
        count
    });
    barrier.wait();
    ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    for cycle in 0..200 {
        assert_eq!(guard.begin().unwrap(), cycle * 2 + 1);
        assert_eq!(guard.finish().unwrap(), cycle * 2 + 2);
    }
    done.store(true, Ordering::Release);
    assert!(reader.join().unwrap() > 0);
    assert_eq!(ws.generation().unwrap(), 400);
    assert_no_temps(&root);
}

#[test]
fn non_directory_control_root_and_nonfile_lock_are_refused() {
    let root = Temp::new();
    let ws = workspace(&root);
    let dir = root.0.join(".ziyuan");
    fs::write(&dir, "").unwrap();
    assert!(matches!(ws.generation(), Err(WorkspaceError::Unsafe(_))));
    assert!(matches!(
        ws.lock(LockScope::Workspace),
        Err(WorkspaceError::Unsafe(_))
    ));
    fs::remove_file(&dir).unwrap();
    fs::create_dir(&dir).unwrap();
    let lock = dir.join("write.lock");
    fs::create_dir(&lock).unwrap();
    assert!(matches!(
        ws.lock(LockScope::Workspace),
        Err(WorkspaceError::Unsafe(_))
    ));
    fs::remove_dir(&lock).unwrap();
    fs::write(&lock, "fixed lock identity").unwrap();
    drop(ws.lock(LockScope::Workspace).unwrap());
    assert_eq!(fs::read(&lock).unwrap(), b"fixed lock identity");
}

#[test]
fn atomic_replace_failure_keeps_target_and_cleans_own_temp() {
    let root = Temp::new();
    let dir = root.0.join(".ziyuan");
    fs::create_dir(&dir).unwrap();
    let target = dir.join("write.generation");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("sentinel"), "unchanged").unwrap();
    assert!(atomic_replace(&target, b"2\n").is_err());
    assert_eq!(fs::read(target.join("sentinel")).unwrap(), b"unchanged");
    assert_no_temps(&root);
}

#[cfg(unix)]
#[test]
fn symlinked_control_directory_and_files_are_refused() {
    use std::os::unix::fs::symlink;
    let root = Temp::new();
    let target = Temp::new();
    let ws = workspace(&root);
    let dir = root.0.join(".ziyuan");
    symlink(&target.0, &dir).unwrap();
    assert!(matches!(ws.generation(), Err(WorkspaceError::Unsafe(_))));
    assert!(matches!(
        ws.lock(LockScope::Workspace),
        Err(WorkspaceError::Unsafe(_))
    ));
    fs::remove_file(&dir).unwrap();
    fs::create_dir(&dir).unwrap();
    let outside = target.0.join("outside");
    fs::write(&outside, "1\n").unwrap();
    for name in ["write.lock", "write-protocol", "write.generation"] {
        let path = dir.join(name);
        symlink(&outside, &path).unwrap();
        if name == "write.generation" {
            assert!(matches!(ws.generation(), Err(WorkspaceError::Unsafe(_))));
            let mut guard = ws.lock(LockScope::Workspace).unwrap();
            assert!(matches!(guard.begin(), Err(WorkspaceError::Unsafe(_))));
        } else {
            assert!(matches!(
                ws.lock(LockScope::Workspace),
                Err(WorkspaceError::Unsafe(_))
            ));
        }
        fs::remove_file(&path).unwrap();
    }
    assert_eq!(fs::read(&outside).unwrap(), b"1\n");
    drop(ws.lock(LockScope::Workspace).unwrap());
}

#[cfg(windows)]
#[test]
fn junction_control_directory_is_refused_without_touching_target() {
    struct Junction(PathBuf);
    impl Drop for Junction {
        fn drop(&mut self) {
            fs::remove_dir(&self.0).unwrap();
        }
    }
    let root = Temp::new();
    let target = Temp::new();
    fs::write(target.0.join("sentinel"), "untouched").unwrap();
    let dir = root.0.join(".ziyuan");
    let output = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&dir)
        .arg(&target.0)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "mklink failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let junction = Junction(dir);
    let ws = workspace(&root);
    assert!(matches!(ws.generation(), Err(WorkspaceError::Unsafe(_))));
    assert!(matches!(
        ws.lock(LockScope::Workspace),
        Err(WorkspaceError::Unsafe(_))
    ));
    drop(junction);
    assert_eq!(fs::read(target.0.join("sentinel")).unwrap(), b"untouched");
    assert_eq!(fs::read_dir(&target.0).unwrap().count(), 1);
    drop(ws.lock(LockScope::Workspace).unwrap());
}

#[test]
fn error_sources_are_generic_and_io_is_preserved() {
    use std::error::Error;
    let io = WorkspaceError::from(io::Error::other("example"));
    assert!(io.source().is_some());
    for error in [
        WorkspaceError::Timeout {
            waited: Duration::ZERO,
        },
        WorkspaceError::Unsafe("path".into()),
        WorkspaceError::Corrupt("bytes".into()),
        WorkspaceError::Newer { found: 2 },
        WorkspaceError::Unfinished { generation: 1 },
        WorkspaceError::NotStarted { generation: 0 },
    ] {
        assert!(error.source().is_none());
        assert!(!error.to_string().is_empty());
        // 原先这里断言消息里不含 "recover"：那时消息是英文，而这几支本不该谈恢复记录。
        // 现在消息一律写成中文提示，并**故意**点出收尾命令（`ziyuan text recovery status`）
        // 作为下一步，所以改守另一条更要紧的规矩：这几句话会原样嵌进用户可见提示，
        // 不得带路径分隔符。
        assert!(
            !error.to_string().contains('/') && !error.to_string().contains('\\'),
            "{error}"
        );
    }
}

pub(super) fn assert_no_temps(root: &Temp) {
    for entry in fs::read_dir(root.0.join(".ziyuan")).unwrap() {
        assert!(
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".tmp-")
        );
    }
}

pub(super) fn workspace(root: &Temp) -> Workspace {
    Workspace::open(&root.0)
        .unwrap()
        .with_lock_timeout(Duration::from_millis(80))
}

#[test]
fn independent_handles_exclude_and_drop_releases() {
    let root = Temp::new();
    let ws = workspace(&root);
    let guard = ws
        .clone()
        .with_lock_timeout(Duration::ZERO)
        .lock(LockScope::Workspace)
        .unwrap();
    assert_eq!(guard.workspace().root(), ws.root());
    let start = std::time::Instant::now();
    assert!(matches!(
        workspace(&root).lock(LockScope::Workspace),
        Err(WorkspaceError::Timeout { .. })
    ));
    assert!(start.elapsed() >= Duration::from_millis(60));
    let other = Temp::new();
    let unrelated = workspace(&other).lock(LockScope::Workspace).unwrap();
    drop(unrelated);
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let waiting = ws.with_lock_timeout(Duration::from_secs(2));
    let thread = std::thread::spawn(move || {
        started_tx.send(()).unwrap();
        let guard = waiting.lock(LockScope::Workspace).unwrap();
        done_tx.send(()).unwrap();
        drop(guard);
    });
    started_rx.recv().unwrap();
    assert!(done_rx.recv_timeout(Duration::from_millis(80)).is_err());
    drop(guard);
    done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    thread.join().unwrap();
    drop(workspace(&root).lock(LockScope::Workspace).unwrap());
}

#[test]
fn protocol_is_strict_and_errors_release_reservation() {
    let root = Temp::new();
    let ws = workspace(&root);
    drop(ws.lock(LockScope::Workspace).unwrap());
    let marker = root.0.join(".ziyuan/write-protocol");
    assert_eq!(fs::read(&marker).unwrap(), b"1\n");
    let modified = fs::metadata(&marker).unwrap().modified().unwrap();
    drop(ws.lock(LockScope::Workspace).unwrap());
    assert_eq!(fs::metadata(&marker).unwrap().modified().unwrap(), modified);
    for bytes in [b"3\n".as_slice(), b"03\n", b"18446744073709551615\n"] {
        fs::write(&marker, bytes).unwrap();
        assert!(matches!(
            ws.ensure_writable(),
            Err(WorkspaceError::Newer { .. })
        ));
        assert!(matches!(
            ws.lock(LockScope::Workspace),
            Err(WorkspaceError::Newer { .. })
        ));
    }
    for bytes in [
        b"".as_slice(),
        b"0\n",
        b"01\n",
        b"02\n",
        b"1",
        b"1\r\n",
        b"2",
        b"2\r\n",
        b"+2\n",
        b"garbage\n",
        &[b'9'; 33],
    ] {
        fs::write(&marker, bytes).unwrap();
        assert!(matches!(
            ws.ensure_writable(),
            Err(WorkspaceError::Corrupt(_))
        ));
        assert!(
            matches!(
                ws.lock(LockScope::Workspace),
                Err(WorkspaceError::Corrupt(_))
            ),
            "{bytes:?}"
        );
    }
    fs::remove_file(&marker).unwrap();
    fs::create_dir(&marker).unwrap();
    assert!(matches!(
        ws.lock(LockScope::Workspace),
        Err(WorkspaceError::Unsafe(_))
    ));
    fs::remove_dir(&marker).unwrap();
    drop(ws.lock(LockScope::Workspace).unwrap());
    assert_eq!(fs::read_dir(root.0.join(".ziyuan")).unwrap().count(), 2);
}

#[test]
fn explicit_protocol_upgrade_persists_without_upgrading_ordinary_workspaces() {
    let root = Temp::new();
    let ws = workspace(&root);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    let marker = root.0.join(".ziyuan/write-protocol");
    assert_eq!(fs::read(&marker).unwrap(), b"1\n");
    assert_eq!(ws.write_protocol().unwrap(), Some(1));
    fs::write(root.0.join("sentinel"), b"unchanged").unwrap();
    guard.upgrade_write_protocol().unwrap();
    assert_eq!(fs::read(&marker).unwrap(), b"2\n");
    assert_eq!(ws.write_protocol().unwrap(), Some(2));
    assert_eq!(ws.generation().unwrap(), 0);
    assert!(ws.pending_record().unwrap().is_none());
    assert_eq!(fs::read(root.0.join("sentinel")).unwrap(), b"unchanged");
    let modified = fs::metadata(&marker).unwrap().modified().unwrap();
    guard.upgrade_write_protocol().unwrap();
    drop(guard);
    let reopened = Workspace::open(&root.0).unwrap();
    let mut guard = reopened.lock(LockScope::Workspace).unwrap();
    reopened.ensure_writable().unwrap();
    guard.upgrade_write_protocol().unwrap();
    assert_eq!(fs::metadata(&marker).unwrap().modified().unwrap(), modified);
    assert_eq!(guard.begin().unwrap(), 1);
    assert_eq!(guard.finish().unwrap(), 2);
    assert_eq!(
        fs::read(&marker).unwrap(),
        b"2\n",
        "never downgrade on lock/begin/finish"
    );
    assert_no_temps(&root);
}

#[test]
fn protocol_upgrade_refuses_unfinished_generations_and_every_recovery_state() {
    for state in [
        None,
        Some(RecordState::Prepared),
        Some(RecordState::Published),
        Some(RecordState::Completed),
        Some(RecordState::Abandoned),
    ] {
        let root = Temp::new();
        let ws = workspace(&root);
        let mut guard = ws.lock(LockScope::Workspace).unwrap();
        if let Some(state) = state {
            let initial = match state {
                RecordState::Completed => RecordState::Published,
                RecordState::Abandoned => RecordState::Prepared,
                other => other,
            };
            let record = record(&ws, initial);
            guard.publish(&record).unwrap();
            match state {
                RecordState::Completed => {
                    guard.complete(&record.operation_id).unwrap();
                }
                RecordState::Abandoned => {
                    guard.abandon(&record.operation_id).unwrap();
                }
                _ => {}
            }
        } else {
            guard.begin().unwrap();
        }
        let before = ws.pending_record().unwrap();
        let generation = ws.generation().unwrap();
        assert!(guard.upgrade_write_protocol().is_err(), "{state:?}");
        assert_eq!(
            fs::read(root.0.join(".ziyuan/write-protocol")).unwrap(),
            b"1\n"
        );
        assert_eq!(ws.pending_record().unwrap(), before);
        assert_eq!(ws.generation().unwrap(), generation);
        assert_no_temps(&root);
    }
    // A marker changed after acquiring the guard must still be validated.
    let root = Temp::new();
    let ws = workspace(&root);
    let mut guard = ws.lock(LockScope::Workspace).unwrap();
    let marker = root.0.join(".ziyuan/write-protocol");
    for bytes in [b"3\n".as_slice(), b"02\n"] {
        fs::write(&marker, bytes).unwrap();
        assert!(guard.upgrade_write_protocol().is_err());
        assert_eq!(fs::read(&marker).unwrap(), bytes);
    }
    assert_eq!(ws.generation().unwrap(), 0);
}
