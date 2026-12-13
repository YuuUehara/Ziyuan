use super::*;
use ziyuan_core::{CourtEvent, TaskId};

pub(super) const WORKSPACE: &str = r"D:\projects\ziyuan";
pub(super) const CREATED_SHA: &str =
    "3b1f0f4d2c5a6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f7";
const REWRITTEN_BEFORE_SHA: &str =
    "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";
const REWRITTEN_AFTER_SHA: &str =
    "5a4b3c2d1e0f9a8b7c6d5e4f3a2b1c0d5a4b3c2d1e0f9a8b7c6d5e4f3a2b1c0d";
pub(super) const HISTORY_SHA: &str =
    "9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c5b4a39281706f5e4d3c2b1a0";
pub(super) const CHANGES_VERSION: &str = "v1";
// 由独立的 Python json.dumps（固定字段序、紧凑分隔）与 hashlib.sha256 核对，
// 不是调用待测编码器生成；文件行尾不属于恢复信封的编码字节。
const FIRST_FORMAT_GOLDEN: &str = include_str!("../recovery-first-format.json");

pub(super) fn fixture() -> RecoveryRecord {
    let applied = CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: Vec::new(),
    };
    RecoveryRecord {
        operation_id: "a1b2c3d4e5f60718293a4b5c6d7e8f90".into(),
        workspace: PathBuf::from(WORKSPACE),
        generation_before: 4,
        generation_after: 6,
        state: RecordState::Prepared,
        application: ApplicationSource {
            task: 7,
            changes_version: CHANGES_VERSION.into(),
            skipped: Vec::new(),
        },
        events: EventBatch {
            expected_events: 12,
            expected_bytes: 4096,
            history_sha256: HISTORY_SHA.into(),
            encoded_events: vec![
                crate::codec::encode_event(&CourtEvent::Clock(1_700_000_000)),
                crate::codec::encode_event(&applied),
            ],
        },
        targets: vec![
            TargetState {
                path: "docs/notes.md".into(),
                before: FileState::Absent,
                after: FileState::Present(CREATED_SHA.into()),
            },
            TargetState {
                path: "src/lib.rs".into(),
                before: FileState::Present(REWRITTEN_BEFORE_SHA.into()),
                after: FileState::Present(REWRITTEN_AFTER_SHA.into()),
            },
        ],
    }
}

#[test]
fn fixture_record_round_trips() {
    let record = fixture();
    let bytes = encode_record(&record).expect("编码");
    assert!(bytes.len() <= MAX_RECORD_BYTES);
    let text = String::from_utf8(bytes.clone()).expect("UTF-8");
    assert!(text.contains("\"format_version\":1"), "{text}");
    assert_eq!(decode_record(&bytes).expect("解码"), record);
}

#[test]
fn first_format_matches_independent_golden() {
    let mut expected = fixture();
    expected.application.skipped = vec![2, 9];
    expected.events.encoded_events[1] = "v1\tAPPLIED\t7\t2,9".into();
    let golden = FIRST_FORMAT_GOLDEN
        .trim_end_matches(['\r', '\n'])
        .as_bytes();
    assert_eq!(decode_record(golden).expect("读取第一版定本"), expected);
    assert_eq!(encode_record(&expected).expect("编码第一版"), golden);
}

#[test]
fn every_state_round_trips() {
    for state in [
        RecordState::Prepared,
        RecordState::Published,
        RecordState::Completed,
        RecordState::Abandoned,
    ] {
        let mut record = fixture();
        record.state = state;
        let bytes = encode_record(&record).expect("编码");
        assert_eq!(decode_record(&bytes).expect("解码"), record);
    }
}

#[test]
fn record_with_every_hunk_skipped_has_no_targets() {
    let mut record = fixture();
    record.targets.clear();
    record.application.skipped = vec![1, 2, 3];
    record.events.encoded_events = vec![crate::codec::encode_event(&CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: vec![1, 2, 3],
    })];
    let bytes = encode_record(&record).expect("编码");
    assert_eq!(decode_record(&bytes).expect("解码"), record);
}

#[test]
fn whitespace_reformat_keeps_checksum_valid() {
    let record = fixture();
    let bytes = encode_record(&record).expect("编码");
    let value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    let pretty = serde_json::to_vec_pretty(&value).expect("格式化");
    assert_ne!(pretty, bytes);
    assert_eq!(decode_record(&pretty).expect("解码"), record);
}

fn corrupt_reason(result: Result<RecoveryRecord, RecoveryError>) -> String {
    match result {
        Err(RecoveryError::Corrupt(reason)) => reason,
        other => panic!("期望 Corrupt，却是 {other:?}"),
    }
}

fn assert_rejected(record: &RecoveryRecord, reason: &str) {
    match encode_record(record) {
        Ok(_) => panic!("不应通过校验: {reason}"),
        Err(RecoveryError::Corrupt(found)) => assert_eq!(found, reason),
        Err(other) => panic!("期望 Corrupt，却是 {other}"),
    }
}

#[test]
fn tampered_digest_is_rejected() {
    let bytes = encode_record(&fixture()).expect("编码");
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    value["sha256"] = serde_json::json!(format!("sha256:{}", "0".repeat(64)));
    let tampered = serde_json::to_vec(&value).expect("JSON");
    assert_eq!(corrupt_reason(decode_record(&tampered)), "校验和不符");
}

#[test]
fn tampered_payload_is_rejected() {
    let bytes = encode_record(&fixture()).expect("编码");
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    value["record"]["application"]["task"] = serde_json::json!(8);
    let tampered = serde_json::to_vec(&value).expect("JSON");
    assert_eq!(corrupt_reason(decode_record(&tampered)), "校验和不符");
}

#[test]
fn digest_formats_are_rejected() {
    let bytes = encode_record(&fixture()).expect("编码");
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    let good: String = serde_json::from_value(value["sha256"].clone()).expect("字符串");
    let digest = good.trim_start_matches("sha256:");
    for bad in [
        digest.to_owned(),
        format!("sha256:{}", digest.to_uppercase()),
        format!("sha256:{}", &digest[..63]),
        format!("md5:{}", digest[..32].to_owned()),
    ] {
        value["sha256"] = serde_json::json!(bad);
        let tampered = serde_json::to_vec(&value).expect("JSON");
        assert!(matches!(
            decode_record(&tampered),
            Err(RecoveryError::Corrupt(_))
        ));
    }
}

#[test]
fn malformed_json_is_rejected() {
    for bad in [
        &b""[..],
        &b"not json"[..],
        &b"[]"[..],
        &b"null"[..],
        &b"{"[..],
    ] {
        assert!(matches!(decode_record(bad), Err(RecoveryError::Corrupt(_))));
    }
}

#[test]
fn unknown_fields_and_states_are_rejected() {
    let bytes = encode_record(&fixture()).expect("编码");
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    value["extra"] = serde_json::json!(1);
    let extra = serde_json::to_vec(&value).expect("JSON");
    assert!(matches!(
        decode_record(&extra),
        Err(RecoveryError::Corrupt(_))
    ));

    let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    value["record"]["state"] = serde_json::json!("rolled_back");
    let unknown_state = serde_json::to_vec(&value).expect("JSON");
    assert!(matches!(
        decode_record(&unknown_state),
        Err(RecoveryError::Corrupt(_))
    ));

    let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    value["record"]["targets"][0]["note"] = serde_json::json!("x");
    let extra_target = serde_json::to_vec(&value).expect("JSON");
    assert!(matches!(
        decode_record(&extra_target),
        Err(RecoveryError::Corrupt(_))
    ));
}

#[test]
fn first_format_does_not_discard_source_tags() {
    for kind in ["model", "human"] {
        let mut value: serde_json::Value =
            serde_json::from_str(FIRST_FORMAT_GOLDEN).expect("定本 JSON");
        value["record"]["application"]["kind"] = serde_json::json!(kind);
        // 保留旧校验和：若错误地丢掉未知 kind，旧记录的校验和仍会匹配，
        // 因而这里必须由严格的来源字段解析拒绝，而非碰巧因摘要不同失败。
        let bytes = serde_json::to_vec(&value).expect("JSON");
        assert!(matches!(
            decode_record(&bytes),
            Err(RecoveryError::Corrupt(_))
        ));
    }
}

#[test]
fn source_validation_is_required_even_with_a_matching_checksum() {
    for invalid_task in [true, false] {
        let mut record = fixture();
        if invalid_task {
            record.application.task = 0;
            record.events.encoded_events[1] = "v1\tAPPLIED\t0".into();
        } else {
            // 恢复协议版本不是模型提案的内容摘要，不能互换。
            record.application.changes_version = format!("sha256:{HISTORY_SHA}");
        }
        // 绕过编码器的预检，构造摘要确实自洽、只有来源语义不合法的输入。
        let payload = serde_json::to_vec(&record).expect("记录 JSON");
        let value = serde_json::json!({
            "format_version": 1,
            "sha256": format!("sha256:{}", crate::content_sha256(&payload)),
            "record": record,
        });
        let bytes = serde_json::to_vec(&value).expect("信封 JSON");
        assert!(matches!(
            decode_record(&bytes),
            Err(RecoveryError::Corrupt(_))
        ));
    }
}

#[test]
fn malformed_version_headers_are_not_guessed() {
    for header in [
        "",
        r#""format_version":null,"#,
        r#""format_version":"1","#,
        r#""format_version":1.0,"#,
        r#""format_version":-1,"#,
        r#""format_version":true,"#,
        r#""format_version":1,"format_version":2,"#,
        r#""format_version":2,"format_version":1,"#,
    ] {
        // 其余内容全部有效，避免因缺正文而让错误的版本推断也通过测试。
        let bytes = FIRST_FORMAT_GOLDEN.replacen(r#""format_version":1,"#, header, 1);
        assert!(matches!(
            decode_record(bytes.as_bytes()),
            Err(RecoveryError::Corrupt(_))
        ));
    }
}

fn version_only_record(version: u64) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "format_version": version })).expect("JSON")
}

#[test]
fn unsupported_versions_are_told_apart() {
    for bytes in [
        version_only_record(2),
        serde_json::to_vec(&serde_json::json!({
            "format_version": 2,
            "sha256": "future",
            "record": { "unknown_layout": true }
        }))
        .expect("JSON"),
    ] {
        match decode_record(&bytes) {
            Err(RecoveryError::Newer { found, supported }) => {
                assert_eq!((found, supported), (2, RECOVERY_FORMAT));
            }
            other => panic!("期望 Newer，却是 {other:?}"),
        }
    }
    for version in [0, RECOVERY_FORMAT] {
        assert!(matches!(
            decode_record(&version_only_record(version)),
            Err(RecoveryError::Corrupt(_))
        ));
    }
    // 即使后半段是完整可读的旧模型布局，也不能忽略新格式号后回退读取。
    for version in [2, 3] {
        let mut value: serde_json::Value =
            serde_json::from_str(FIRST_FORMAT_GOLDEN).expect("定本 JSON");
        value["format_version"] = serde_json::json!(version);
        let bytes = serde_json::to_vec(&value).expect("JSON");
        assert!(matches!(
            decode_record(&bytes),
            Err(RecoveryError::Newer { found, supported: 1 }) if found == version
        ));
    }
}

fn more_targets_than_limit_allows(record: &mut RecoveryRecord) {
    // 每个目标约 1 KiB 有效路径；一万个足以越过 8 MiB。
    for i in 0..10_000u32 {
        record.targets.push(TargetState {
            path: format!("docs/{i:05}-{}.md", "a".repeat(1000)),
            before: FileState::Absent,
            after: FileState::Present(CREATED_SHA.into()),
        });
    }
}

#[test]
fn oversized_valid_record_is_rejected_without_encoding() {
    let mut record = fixture();
    more_targets_than_limit_allows(&mut record);
    match encode_record(&record) {
        Err(RecoveryError::TooLarge { limit }) => assert_eq!(limit, MAX_RECORD_BYTES),
        Ok(bytes) => panic!("不应编码成功，却得到 {} 字节", bytes.len()),
        Err(other) => panic!("期望 TooLarge，却是 {other}"),
    }
}

#[test]
fn double_ended_record_is_rejected() {
    let bytes = encode_record(&fixture()).expect("编码");
    let mut extra = bytes.clone();
    extra.extend_from_slice(b"{}");
    assert!(matches!(
        decode_record(&extra),
        Err(RecoveryError::Corrupt(_))
    ));
}

#[test]
fn bounded_serialization_stops_at_the_limit() {
    // 直接压小上限，验证「写出过程中越界即停」不依赖 8 MiB 的大样本。
    let record = fixture();
    let full = serde_json::to_vec(&record).expect("JSON");
    assert!(to_bounded(&record, full.len()).is_ok());
    for limit in [0, 1, full.len() - 1] {
        match to_bounded(&record, limit) {
            Err(RecoveryError::TooLarge { limit: found }) => assert_eq!(found, limit),
            other => panic!("上限 {limit} 时应为 TooLarge，却是 {other:?}"),
        }
    }
}

#[test]
fn oversized_input_is_rejected_first() {
    let bytes = encode_record(&fixture()).expect("编码");
    let mut oversized = bytes.clone();
    oversized.resize(MAX_RECORD_BYTES + 1, b' ');
    match decode_record(&oversized) {
        Err(RecoveryError::TooLarge { limit }) => assert_eq!(limit, MAX_RECORD_BYTES),
        other => panic!("期望 TooLarge，却是 {other:?}"),
    }
    // 即便前面是「更新版本」，超出上限也先报 TooLarge。
    let mut newer = version_only_record(9);
    newer.resize(MAX_RECORD_BYTES + 1, b' ');
    assert!(matches!(
        decode_record(&newer),
        Err(RecoveryError::TooLarge { .. })
    ));
}

#[test]
fn operation_id_must_be_32_lowercase_hex() {
    let mut record = fixture();
    for bad in [
        "A1B2C3D4E5F60718293A4B5C6D7E8F90",
        "a1b2c3d4e5f60718293a4b5c6d7e8f9",
        "a1b2c3d4e5f60718293a4b5c6d7e8f9g",
        "a1b2c3d4-e5f6-0718-293a-4b5c6d7e8f90",
    ] {
        record.operation_id = bad.into();
        assert_rejected(&record, "操作编号须为 32 位小写十六进制");
    }
    record.operation_id = "a1b2c3d4e5f60718293a4b5c6d7e8f90".into();
    assert!(encode_record(&record).is_ok());
}

#[test]
fn workspace_must_be_absolute() {
    let mut record = fixture();
    for bad in ["projects\\ziyuan", "", "."] {
        record.workspace = PathBuf::from(bad);
        assert_rejected(&record, "工作区须为绝对路径");
    }
    record.workspace = PathBuf::from("/tmp/ziyuan");
    assert!(encode_record(&record).is_ok());
}

#[test]
fn application_task_must_be_nonzero() {
    let mut record = fixture();
    record.application.task = 0;
    assert_rejected(&record, "任务编号不得为 0");
}

#[test]
fn application_hashes_must_be_valid() {
    let mut record = fixture();
    record.application.changes_version = String::new();
    assert_rejected(&record, "改动版本不合法");
    record.application.changes_version = CHANGES_VERSION.into();
    record.events.history_sha256 = "not-a-hash".into();
    assert_rejected(&record, "事件簿校验和不合法");
    record.events.history_sha256 = HISTORY_SHA.to_uppercase();
    assert_rejected(&record, "事件簿校验和不合法");
}

#[test]
fn generation_must_advance_by_two() {
    let mut record = fixture();
    record.generation_after = 5;
    assert_rejected(&record, "代次须为偶数且前进 2");
    record.generation_before = 5;
    record.generation_after = 7;
    assert_rejected(&record, "代次须为偶数且前进 2");
    record.generation_before = 4;
    record.generation_after = 8;
    assert_rejected(&record, "代次须为偶数且前进 2");
    record.generation_before = u64::MAX - 1;
    record.generation_after = u64::MAX;
    assert_rejected(&record, "代次须为偶数且前进 2");
    record.generation_before = 0;
    record.generation_after = 2;
    assert!(encode_record(&record).is_ok());
}

#[test]
fn skipped_segments_are_unique() {
    let mut record = fixture();
    record.application.skipped = vec![2, 1, 2];
    record.events.encoded_events = vec![crate::codec::encode_event(&CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: vec![2, 1, 2],
    })];
    assert_rejected(&record, "驳回段号重复");
}

#[test]
fn target_paths_must_be_unique_portable_relative() {
    let mut record = fixture();
    let base = record.targets[0].clone();
    record.targets = vec![base.clone(), base.clone()];
    assert_rejected(&record, "目标路径重复");
    for bad in [
        "",
        "/abs/path",
        "dir//file",
        "dir/./file",
        "dir/../file",
        "../escape",
        "dir\\file",
        "C:/file",
        "a\0b",
        "trailing/",
    ] {
        let mut target = base.clone();
        target.path = bad.into();
        record.targets = vec![target];
        assert_rejected(&record, "目标路径须为安全的相对路径");
    }
    // 全角斜杠不是平台分隔符，不会被拆成上级目录，可作文件名的一部分。
    let mut target = base.clone();
    target.path = "docs/a\u{ff0f}b.md".into();
    record.targets = vec![target];
    assert!(encode_record(&record).is_ok());
    let mut target = base.clone();
    target.path = "目录/文件.md".into();
    record.targets = vec![target];
    assert!(encode_record(&record).is_ok());
}

#[test]
fn workspace_must_be_absolute_without_lossy_text() {
    let mut record = fixture();
    for bad in ["projects", "a/b", "", ".", "C:", "C:ziyuan", "/"] {
        record.workspace = PathBuf::from(bad);
        assert_rejected(&record, "工作区须为绝对路径");
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        // 非 UTF-8 的绝对路径确实「绝对」，但记录以 JSON 存 `PathBuf`，
        // serde 要求能转成 UTF-8：这种路径**编不出记录**，而不是被有损转换成别的路径。
        // 这里钉住的是后者——宁可编码失败，也绝不悄悄改写路径。
        record.workspace = PathBuf::from(std::ffi::OsStr::from_bytes(b"/tmp/\xff"));
        assert!(
            encode_record(&record).is_err(),
            "非 UTF-8 路径不能靠有损转换编码成记录"
        );
    }
    for good in ["C:/ziyuan", "c:\\work\\ziyuan", "/tmp/ziyuan"] {
        record.workspace = PathBuf::from(good);
        assert!(encode_record(&record).is_ok(), "{good}");
    }
}

#[test]
fn changes_version_must_be_a_known_tag() {
    let mut record = fixture();
    for bad in ["", "v", "v01", "v1.0", "1", "v2 ", "vx"] {
        record.application.changes_version = bad.into();
        assert_rejected(&record, "改动版本不合法");
    }
}

#[test]
fn target_states_must_record_their_own_change() {
    let mut record = fixture();
    let mut target = record.targets[0].clone();
    target.before = FileState::Absent;
    target.after = FileState::Absent;
    record.targets = vec![target];
    assert_rejected(&record, "目标前后状态须不同");

    // 1.23.0 起允许删除（Present -> Absent）的恢复目标。
    let mut target = record.targets[0].clone();
    target.before = FileState::Present(CREATED_SHA.into());
    target.after = FileState::Absent;
    record.targets = vec![target];
    let bytes = encode_record(&record).expect("删除目标可编码");
    assert_eq!(decode_record(&bytes).expect("删除目标可解码"), record);

    let mut target = record.targets[0].clone();
    target.after = FileState::Present("bad".into());
    record.targets = vec![target];
    assert_rejected(&record, "目标哈希不合法");
}

#[test]
fn rewritten_into_same_bytes_is_rejected() {
    let mut record = fixture();
    let mut target = record.targets[1].clone();
    target.before = FileState::Present(REWRITTEN_AFTER_SHA.into());
    record.targets[1] = target;
    assert_rejected(&record, "目标前后状态须不同");
}

fn single_event(record: &mut RecoveryRecord, event: CourtEvent) {
    record.events.encoded_events = vec![crate::codec::encode_event(&event)];
    record.targets.truncate(1);
}

#[test]
fn event_batch_must_not_be_empty() {
    let mut record = fixture();
    record.events.encoded_events.clear();
    assert_rejected(&record, "恢复记录须含事件");
}

#[test]
fn events_must_not_contain_line_breaks() {
    let mut record = fixture();
    for bad in [
        "v1\tAPPLIED\t7\n",
        "v1\tAPPLIED\t7\r",
        "v1\tAPPLIED\t7\t1\n2",
    ] {
        record.events.encoded_events = vec![bad.into()];
        assert_rejected(&record, "事件行不得含换行");
    }
}

#[test]
fn events_must_decode() {
    let mut record = fixture();
    record.events.encoded_events = vec!["v1\tNOT_A_KIND".into()];
    assert_rejected(&record, "事件无法解码");
}

#[test]
fn changes_applied_must_match_the_application() {
    let mut record = fixture();
    let event = CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: vec![1],
    };
    single_event(&mut record, event);
    assert_rejected(&record, "须恰有与来源一致的应用事件");

    let event = CourtEvent::ChangesApplied {
        task: TaskId(8),
        skipped: Vec::new(),
    };
    single_event(&mut record, event);
    assert_rejected(&record, "须恰有与来源一致的应用事件");

    let event = court_event::discarded();
    single_event(&mut record, event);
    assert_rejected(&record, "事件只可为时辰或应用事件");
}

#[test]
fn only_one_application_event_is_allowed() {
    let mut record = fixture();
    let event = CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: Vec::new(),
    };
    record.events.encoded_events = vec![
        crate::codec::encode_event(&event),
        crate::codec::encode_event(&event),
    ];
    assert_rejected(&record, "须恰有与来源一致的应用事件");
}

#[test]
fn misplaced_or_repeated_clock_is_rejected() {
    let applied = crate::codec::encode_event(&CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: Vec::new(),
    });
    let at = |n| crate::codec::encode_event(&CourtEvent::Clock(n));
    for (lines, expected) in [
        (vec![applied.clone(), at(1)], "时辰须在应用事件之前"),
        (vec![at(1), applied.clone(), at(2)], "时辰须在应用事件之前"),
        (vec![at(1), at(2), applied.clone()], "时辰至多一条"),
    ] {
        let mut record = fixture();
        record.events.encoded_events = lines;
        assert_rejected(&record, expected);
    }
}

mod court_event {
    use super::*;
    pub fn discarded() -> CourtEvent {
        CourtEvent::ChangesDiscarded { task: TaskId(7) }
    }
}

#[test]
fn only_clock_and_changes_applied_may_appear() {
    let applied = CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: Vec::new(),
    };
    for business in [
        CourtEvent::Founded(ziyuan_core::GovernanceMode::Cabinet),
        CourtEvent::ChangesDiscarded { task: TaskId(7) },
    ] {
        let mut record = fixture();
        record.events.encoded_events = vec![
            crate::codec::encode_event(&business),
            crate::codec::encode_event(&applied),
        ];
        assert_rejected(&record, "事件只可为时辰或应用事件");
    }
}

#[test]
fn clock_may_only_lead_the_application_event() {
    let applied = CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: Vec::new(),
    };
    let clock = CourtEvent::Clock(1_700_000_000);

    let mut record = fixture();
    record.events.encoded_events = vec![crate::codec::encode_event(&applied)];
    assert!(encode_record(&record).is_ok());

    let mut record = fixture();
    record.events.encoded_events = vec![
        crate::codec::encode_event(&clock),
        crate::codec::encode_event(&applied),
    ];
    assert!(encode_record(&record).is_ok());
}

#[test]
fn display_messages_are_fixed_and_leak_nothing() {
    let record = fixture();
    let mut bad = record.clone();
    bad.workspace = PathBuf::from("secret-relative-root");
    let err = encode_record(&bad).expect_err("拒绝");
    let text = err.to_string();
    assert!(text.contains("恢复记录损坏"), "{text}");
    assert!(!text.contains("secret-relative-root"), "{text}");

    let bytes = encode_record(&record).expect("编码");
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    value["record"]["operation_id"] = serde_json::json!("泄露内容");
    let tampered = serde_json::to_vec(&value).expect("JSON");
    let text = decode_record(&tampered).expect_err("拒绝").to_string();
    assert!(!text.contains("泄露内容"), "{text}");
    assert!(!text.contains("docs/notes.md"), "{text}");

    assert_eq!(
        RecoveryError::TooLarge {
            limit: MAX_RECORD_BYTES
        }
        .to_string(),
        "恢复记录超过上限 8388608 字节"
    );
    let newer = RecoveryError::Newer {
        found: 3,
        supported: RECOVERY_FORMAT,
    };
    assert!(newer.to_string().contains("请升级"), "{newer}");
    assert!(std::error::Error::source(&newer).is_none());
}

#[test]
fn record_carries_no_file_text() {
    let record = fixture();
    let bytes = encode_record(&record).expect("编码");
    let text = String::from_utf8(bytes).expect("UTF-8");
    for field in ["\"before\"", "\"after\"", "\"content\"", "\"text\""] {
        let count = text.matches(field).count();
        let allowed = match field {
            // 目标的前后状态各出现一次/目标。
            "\"before\"" | "\"after\"" => record.targets.len(),
            _ => 0,
        };
        assert_eq!(count, allowed, "{field}: {text}");
    }
}

#[test]
fn envelope_is_keyed_by_fixed_field_order() {
    let bytes = encode_record(&fixture()).expect("编码");
    let text = String::from_utf8(bytes).expect("UTF-8");
    let order = [
        "format_version",
        "sha256",
        "record",
        "operation_id",
        "workspace",
    ];
    let mut last = 0;
    for key in order {
        let at = text.find(&format!("\"{key}\"")).expect(key);
        assert!(at >= last, "{key} 字段顺序错乱");
        last = at;
    }
}
