use super::*;
use serde::{Deserialize, Serializer};
use std::fs::{self, File, OpenOptions};
use std::time::Instant;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Counter {
    n: u64,
    note: String,
}

const LIMIT: u64 = 1 << 16;
const CHILD_ENV: &str = "ZIYUAN_JSON_FILE_CHILD";
const CHILD_ROUNDS: u64 = 20;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ziyuan-json-file-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn counter_file(dir: &Path) -> JsonFile<Counter> {
    JsonFile::new(dir.join("state.json"), 1, LIMIT)
}

fn bump(file: &JsonFile<Counter>) -> Result<Stored<Counter>, JsonFileError> {
    file.update(|current| {
        let mut value = current.map(|s| s.value).unwrap_or_default();
        value.n += 1;
        Ok::<_, JsonFileError>((value, ()))
    })
    .map(|(stored, ())| stored)
}

fn set_note(file: &JsonFile<Counter>, note: &str) -> Result<Stored<Counter>, JsonFileError> {
    file.update(|current| {
        let mut value = current.map(|s| s.value).unwrap_or_default();
        value.note = note.to_owned();
        Ok::<_, JsonFileError>((value, ()))
    })
    .map(|(stored, ())| stored)
}

fn leftovers(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".tmp"))
        .collect()
}

#[test]
fn missing_file_initializes_then_reopens_and_updates() {
    let dir = temp_dir("create");
    let file = counter_file(&dir);
    assert_eq!(file.load().unwrap(), None);
    assert!(!dir.exists(), "纯读取不应建目录");
    fs::create_dir_all(&dir).unwrap();
    assert_eq!(file.load().unwrap(), None);
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        0,
        "缺失状态读取也不创建锁"
    );

    let first = bump(&file).unwrap();
    assert_eq!(
        first,
        Stored {
            schema_version: 1,
            revision: 1,
            value: Counter {
                n: 1,
                note: String::new()
            }
        }
    );
    let reopened = counter_file(&dir);
    assert_eq!(reopened.load().unwrap(), Some(first.clone()));

    let (second, seen) = reopened
        .update(|current| {
            let current = current.unwrap();
            let mut value = current.value.clone();
            value.n += 10;
            Ok::<_, JsonFileError>((value, current.revision))
        })
        .unwrap();
    assert_eq!(seen, 1);
    assert_eq!(second.revision, 2);
    assert_eq!(second.value.n, 11);
    assert_eq!(file.load().unwrap(), Some(second));
    let text = fs::read_to_string(file.path()).unwrap();
    assert!(text.contains("\"schema_version\": 1"), "{text}");
    assert!(text.contains("\"revision\": 2"), "{text}");
    assert!(leftovers(&dir).is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn closure_error_writes_nothing() {
    let dir = temp_dir("abort");
    let file = counter_file(&dir);
    let err = file
        .update(|_| Err::<(Counter, ()), _>(JsonFileError::Corrupt("abort".into())))
        .unwrap_err();
    assert!(matches!(err, JsonFileError::Corrupt(_)));
    assert!(!file.path().exists());
    bump(&file).unwrap();
    let before = fs::read(file.path()).unwrap();
    let _ = file.update(|_| Err::<(Counter, ()), _>(JsonFileError::Corrupt("abort".into())));
    assert_eq!(fs::read(file.path()).unwrap(), before);
    assert_eq!(file.load().unwrap().unwrap().revision, 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn corrupt_files_are_errors_and_never_reset() {
    let dir = temp_dir("corrupt");
    let file = counter_file(&dir);
    fs::create_dir_all(&dir).unwrap();
    let cases = [
        "",
        "{not json",
        "[]",
        r#"{"revision":1,"data":{"n":1,"note":""}}"#,
        r#"{"schema_version":"1","revision":1,"data":{"n":1,"note":""}}"#,
        r#"{"schema_version":0,"revision":1,"data":{"n":1,"note":""}}"#,
        r#"{"schema_version":1,"revision":0,"data":{"n":1,"note":""}}"#,
        r#"{"schema_version":1,"revision":-1,"data":{"n":1,"note":""}}"#,
        r#"{"schema_version":1,"revision":1}"#,
        r#"{"schema_version":1,"revision":1,"data":{"n":"x","note":""}}"#,
        r#"{"schema_version":1,"revision":18446744073709551615,"data":{"n":1,"note":""}}"#,
    ];
    for (i, case) in cases.iter().enumerate() {
        fs::write(file.path(), case).unwrap();
        if i + 1 < cases.len() {
            let err = file.load().unwrap_err();
            assert!(matches!(err, JsonFileError::Corrupt(_)), "{case}: {err:?}");
        }
        let err = bump(&file).unwrap_err();
        assert!(matches!(err, JsonFileError::Corrupt(_)), "{case}: {err:?}");
        assert_eq!(fs::read_to_string(file.path()).unwrap(), *case);
    }
    assert!(leftovers(&dir).is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn newer_schema_is_rejected_and_older_is_upgraded_on_save() {
    let dir = temp_dir("schema");
    fs::create_dir_all(&dir).unwrap();
    let file: JsonFile<Counter> = JsonFile::new(dir.join("state.json"), 2, LIMIT);
    let newer = r#"{"schema_version":3,"revision":4,"data":{"n":1,"note":""}}"#;
    fs::write(file.path(), newer).unwrap();
    assert!(matches!(
        file.load().unwrap_err(),
        JsonFileError::Newer {
            found: 3,
            supported: 2
        }
    ));
    let err = bump(&file).unwrap_err();
    assert!(matches!(err, JsonFileError::Newer { .. }), "{err:?}");
    assert!(err.to_string().contains("升级"), "{err}");
    assert_eq!(fs::read_to_string(file.path()).unwrap(), newer);

    let older = r#"{"schema_version":1,"revision":4,"data":{"n":1,"note":""}}"#;
    fs::write(file.path(), older).unwrap();
    assert_eq!(file.load().unwrap().unwrap().schema_version, 1);
    let saved = bump(&file).unwrap();
    assert_eq!(
        (saved.schema_version, saved.revision, saved.value.n),
        (2, 5, 2)
    );
    assert_eq!(file.load().unwrap(), Some(saved));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn byte_limit_applies_equally_to_reads_and_writes() {
    let dir = temp_dir("limit");
    let roomy = counter_file(&dir);
    let note = "x".repeat(100);
    set_note(&roomy, &note).unwrap();
    let exact = fs::metadata(roomy.path()).unwrap().len();

    // 恰好等于上限：写得进，重开读得出。
    let tight: JsonFile<Counter> = JsonFile::new(roomy.path(), 1, exact);
    let saved = set_note(&tight, &note).unwrap();
    assert_eq!(fs::metadata(tight.path()).unwrap().len(), exact);
    let reopened: JsonFile<Counter> = JsonFile::new(roomy.path(), 1, exact);
    assert_eq!(reopened.load().unwrap(), Some(saved.clone()));

    // 多一个字节：写入被拒，旧状态原样保留。
    let before = fs::read(tight.path()).unwrap();
    let err = set_note(&tight, &format!("{note}y")).unwrap_err();
    assert!(
        matches!(err, JsonFileError::TooLarge { limit } if limit == exact),
        "{err:?}"
    );
    assert_eq!(fs::read(tight.path()).unwrap(), before);
    assert_eq!(tight.load().unwrap(), Some(saved));
    assert!(leftovers(&dir).is_empty());

    // 文件比上限多一个字节（尾随空白仍是合法 JSON）：读取与更新都被拒，不改动文件。
    let mut grown = before.clone();
    grown.push(b' ');
    fs::write(tight.path(), &grown).unwrap();
    assert!(matches!(
        reopened.load().unwrap_err(),
        JsonFileError::TooLarge { .. }
    ));
    assert!(matches!(
        bump(&tight).unwrap_err(),
        JsonFileError::TooLarge { .. }
    ));
    assert_eq!(fs::read(tight.path()).unwrap(), grown);
    assert_eq!(roomy.load().unwrap().unwrap().value.note, note);
    fs::remove_dir_all(dir).unwrap();
}

#[derive(Debug, Deserialize)]
struct Picky {
    fail: bool,
}
impl Serialize for Picky {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.fail {
            return Err(serde::ser::Error::custom("refused"));
        }
        #[derive(Serialize)]
        struct Plain {
            fail: bool,
        }
        Plain { fail: false }.serialize(s)
    }
}

#[test]
fn serialization_failure_preserves_old_state() {
    let dir = temp_dir("serialize");
    let file: JsonFile<Picky> = JsonFile::new(dir.join("state.json"), 1, LIMIT);
    file.update(|_| Ok::<_, JsonFileError>((Picky { fail: false }, ())))
        .unwrap();
    let before = fs::read(file.path()).unwrap();
    let err = file
        .update(|_| Ok::<_, JsonFileError>((Picky { fail: true }, ())))
        .unwrap_err();
    assert!(matches!(err, JsonFileError::Serialize(_)), "{err:?}");
    assert_eq!(fs::read(file.path()).unwrap(), before);
    assert_eq!(file.load().unwrap().unwrap().revision, 1);
    assert!(leftovers(&dir).is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn failures_at_temp_and_replace_preserve_original() {
    let dir = temp_dir("faults");
    let mut file = counter_file(&dir);
    bump(&file).unwrap();
    let before = fs::read(file.path()).unwrap();
    for fault in [Fault::CreateTemp, Fault::WriteTemp, Fault::Replace] {
        file.fault = Some(fault);
        let err = bump(&file).unwrap_err();
        assert!(matches!(err, JsonFileError::Io(_)), "{fault:?}: {err:?}");
        assert_eq!(fs::read(file.path()).unwrap(), before, "{fault:?}");
        assert!(
            leftovers(&dir).is_empty(),
            "{fault:?}: {:?}",
            leftovers(&dir)
        );
    }
    file.fault = None;
    assert_eq!(bump(&file).unwrap().revision, 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn size_preflight_matches_update_without_touching_disk() {
    const MIB8: u64 = 8 * 1024 * 1024;
    let dir = temp_dir("preflight");
    let probe = counter_file(&dir);
    set_note(&probe, "").unwrap();
    let base = fs::metadata(probe.path()).unwrap().len();
    let file: JsonFile<Counter> = JsonFile::new(probe.path(), 1, MIB8);
    let exact = Counter {
        n: 0,
        note: "x".repeat((MIB8 - base) as usize),
    };
    let mut over = exact.clone();
    over.note.push('x');
    let before = fs::read(file.path()).unwrap();
    let next = file.load().unwrap().unwrap().revision + 1;
    file.check_size(next, &exact).unwrap();
    let err = file.check_size(next, &over).unwrap_err();
    assert!(
        matches!(err, JsonFileError::TooLarge { limit } if limit == MIB8),
        "{err:?}"
    );
    assert_eq!(fs::read(file.path()).unwrap(), before, "预查不得写盘");
    let err = set_note(&file, &over.note).unwrap_err();
    assert!(
        matches!(err, JsonFileError::TooLarge { limit } if limit == MIB8),
        "{err:?}"
    );
    assert_eq!(fs::read(file.path()).unwrap(), before);
    let saved = set_note(&file, &exact.note).unwrap();
    assert_eq!(saved.revision, next);
    assert_eq!(fs::metadata(file.path()).unwrap().len(), MIB8);
    fs::remove_dir_all(&dir).unwrap();

    let fresh = temp_dir("preflight-fresh");
    let file = counter_file(&fresh);
    file.check_size(1, &Counter::default()).unwrap();
    assert!(matches!(
        file.check_size(
            1,
            &Counter {
                n: 0,
                note: "x".repeat(LIMIT as usize)
            }
        ),
        Err(JsonFileError::TooLarge { .. })
    ),);
    assert!(!fresh.exists(), "预查不得建目录或锁");
}

const ABORT_DIR_ENV: &str = "ZIYUAN_JSON_FILE_ABORT_DIR";
const ABORT_AT_ENV: &str = "ZIYUAN_JSON_FILE_ABORT_AT";
const ABORT_CODE: i32 = 86;
const OLD_NOTE: &str = "旧正文与旧回执";
const NEW_NOTE: &str = "新正文与新回执";

/// Run by [`process_exit_around_rename_leaves_old_or_new_whole`]; does nothing directly.
#[test]
fn child_exits_during_publication() {
    let Some(dir) = std::env::var_os(ABORT_DIR_ENV) else {
        return;
    };
    let mut file = counter_file(Path::new(&dir));
    file.fault = Some(match std::env::var(ABORT_AT_ENV).unwrap().as_str() {
        "before" => Fault::ExitBeforeRename,
        "after" => Fault::ExitAfterRename,
        other => panic!("unknown abort point {other}"),
    });
    let _ = set_note(&file, NEW_NOTE);
    panic!("子进程未命中中断点");
}

fn exit_child(dir: &Path, at: &str) -> std::process::Output {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "json_file::tests::child_exits_during_publication",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ABORT_DIR_ENV, dir)
        .env(ABORT_AT_ENV, at)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(ABORT_CODE),
        "{at}: {stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let marker = if at == "before" {
        "JSON_FILE_EXIT:ExitBeforeRename"
    } else {
        "JSON_FILE_EXIT:ExitAfterRename"
    };
    assert!(stdout.contains(marker), "{at}: {stdout}");
    output
}

#[test]
fn process_exit_around_rename_leaves_old_or_new_whole() {
    let dir = temp_dir("exit-before");
    let file = counter_file(&dir);
    let old = set_note(&file, OLD_NOTE).unwrap();
    exit_child(&dir, "before");
    assert_eq!(counter_file(&dir).load().unwrap(), Some(old.clone()));
    let orphans = leftovers(&dir);
    assert_eq!(orphans.len(), 1, "{orphans:?}");
    let written: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join(&orphans[0])).unwrap()).unwrap();
    assert_eq!(
        written["data"]["note"], NEW_NOTE,
        "子进程须在临时文件写完后中断"
    );
    let next = set_note(&counter_file(&dir), "之后").unwrap();
    assert_eq!(next.revision, old.revision + 1);
    fs::remove_dir_all(&dir).unwrap();

    let dir = temp_dir("exit-after");
    let file = counter_file(&dir);
    let old = set_note(&file, OLD_NOTE).unwrap();
    exit_child(&dir, "after");
    let reopened = counter_file(&dir).load().unwrap().unwrap();
    assert_eq!(reopened.revision, old.revision + 1);
    assert_eq!(reopened.value.note, NEW_NOTE);
    assert!(leftovers(&dir).is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn faults_keep_the_complete_old_value_or_no_file() {
    let dir = temp_dir("faults-whole");
    let mut file = counter_file(&dir);
    for fault in [Fault::CreateTemp, Fault::WriteTemp, Fault::Replace] {
        file.fault = Some(fault);
        assert!(matches!(bump(&file).unwrap_err(), JsonFileError::Io(_)));
        assert!(
            !file.path().exists(),
            "{fault:?}: 首次发布失败不得留下半个状态文件"
        );
        file.fault = None;
        assert_eq!(file.load().unwrap(), None, "{fault:?}");
        assert!(leftovers(&dir).is_empty(), "{fault:?}");
    }
    let old = set_note(&file, "正文与回执").unwrap();
    for fault in [Fault::CreateTemp, Fault::WriteTemp, Fault::Replace] {
        file.fault = Some(fault);
        assert!(matches!(
            set_note(&file, &"新".repeat(1000)).unwrap_err(),
            JsonFileError::Io(_)
        ));
        file.fault = None;
        assert_eq!(file.load().unwrap(), Some(old.clone()), "{fault:?}");
        assert!(leftovers(&dir).is_empty(), "{fault:?}");
    }
    let new = set_note(&file, "新").unwrap();
    assert_eq!(new.revision, old.revision + 1);
    assert_eq!(file.load().unwrap(), Some(new));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn load_never_creates_a_missing_lock_file() {
    let dir = temp_dir("load-no-lock");
    let file = counter_file(&dir);
    bump(&file).unwrap();
    fs::remove_file(file.lock_path()).unwrap();
    assert_eq!(file.load().unwrap().unwrap().value.n, 1);
    assert!(!file.lock_path().exists(), "纯读取不应建锁文件");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn lock_file_is_fixed_and_separate_from_data() {
    let dir = temp_dir("lockfile");
    let file = counter_file(&dir);
    assert_eq!(file.lock_path(), dir.join("state.json.lock"));
    bump(&file).unwrap();
    let lock = File::open(file.lock_path()).unwrap();
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt;
        lock.metadata().unwrap().ino()
    };
    for _ in 0..3 {
        bump(&file).unwrap();
    }
    assert_eq!(fs::metadata(file.lock_path()).unwrap().len(), 0);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(fs::metadata(file.lock_path()).unwrap().ino(), inode);
    }
    drop(lock);
    assert_eq!(file.load().unwrap().unwrap().revision, 4);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn lock_wait_is_bounded() {
    let dir = temp_dir("timeout");
    let file = counter_file(&dir).with_lock_timeout(Duration::from_millis(150));
    bump(&file).unwrap();
    let before = fs::read(file.path()).unwrap();

    let holder = OpenOptions::new()
        .write(true)
        .open(file.lock_path())
        .unwrap();
    holder.lock().unwrap();
    let started = Instant::now();
    let err = bump(&file).unwrap_err();
    assert!(matches!(err, JsonFileError::LockTimeout { .. }), "{err:?}");
    assert!(matches!(
        file.load().unwrap_err(),
        JsonFileError::LockTimeout { .. }
    ));
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(300), "{waited:?}");
    assert!(waited < Duration::from_secs(5), "{waited:?}");
    holder.unlock().unwrap();

    // 共享锁之间不互斥：别人在读时照样能读，但不能写。
    holder.lock_shared().unwrap();
    assert_eq!(file.load().unwrap().unwrap().revision, 1);
    assert!(matches!(
        bump(&file).unwrap_err(),
        JsonFileError::LockTimeout { .. }
    ));
    drop(holder);
    assert_eq!(fs::read(file.path()).unwrap(), before);
    assert_eq!(bump(&file).unwrap().revision, 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn concurrent_handles_do_not_lose_updates() {
    let dir = temp_dir("threads");
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let file = counter_file(&dir).with_lock_timeout(Duration::from_secs(30));
                for _ in 0..25 {
                    bump(&file).unwrap();
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    let stored = counter_file(&dir).load().unwrap().unwrap();
    assert_eq!((stored.revision, stored.value.n), (100, 100));
    assert!(leftovers(&dir).is_empty());
    fs::remove_dir_all(dir).unwrap();
}

/// 由 [`concurrent_processes_do_not_lose_updates`] 以子进程运行；直接运行时什么都不做。
#[test]
fn child_process_increments() {
    let Some(dir) = std::env::var_os(CHILD_ENV) else {
        return;
    };
    let file = counter_file(Path::new(&dir)).with_lock_timeout(Duration::from_secs(60));
    for _ in 0..CHILD_ROUNDS {
        bump(&file).unwrap();
    }
}

#[test]
fn concurrent_processes_do_not_lose_updates() {
    let dir = temp_dir("processes");
    let exe = std::env::current_exe().unwrap();
    let children: Vec<_> = (0..3)
        .map(|_| {
            std::process::Command::new(&exe)
                .args([
                    "--exact",
                    "json_file::tests::child_process_increments",
                    "--test-threads=1",
                ])
                .env(CHILD_ENV, &dir)
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    let file = counter_file(&dir).with_lock_timeout(Duration::from_secs(60));
    for _ in 0..CHILD_ROUNDS {
        bump(&file).unwrap();
    }
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let stored = file.load().unwrap().unwrap();
    assert_eq!(stored.revision, 4 * CHILD_ROUNDS);
    assert_eq!(stored.value.n, 4 * CHILD_ROUNDS);
    assert!(leftovers(&dir).is_empty());
    fs::remove_dir_all(dir).unwrap();
}
