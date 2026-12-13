use super::tests::{CHANGES_VERSION, CREATED_SHA, HISTORY_SHA, WORKSPACE, fixture};
use super::*;
use ziyuan_core::{CourtEvent, TaskId};

fn human_record() -> RecoveryRecordV2 {
    use ziyuan_core::{
        EventReference, HumanActor, HumanApproval, HumanApprovalRequest, HumanApprovalTarget,
    };
    let project = "0123456789abcdef0123456789abcdef";
    let block = "c0001-b0001";
    let path = format!("translations/{project}/{block}/zh.json");
    let request = HumanApprovalRequest {
        project: project.into(),
        block: block.into(),
        request_id: "approve-1".into(),
        actor: HumanActor::Local,
        submission_id: "bind-1".into(),
        // 前缀 3 条（5 − 批次 2），绑定须落在其中。
        binding: EventReference {
            index: 2,
            hash: "b".repeat(64),
        },
        previous: TranslationSource::None {},
        target: HumanApprovalTarget {
            format: "zh-json/1".into(),
            path: path.clone(),
            before: None,
            after: "f".repeat(64),
        },
    };
    let approval = HumanApproval {
        request,
        request_hash: "c".repeat(64),
        operation_id: "a1b2c3d4e5f60718293a4b5c6d7e8f90".into(),
    };
    RecoveryRecordV2 {
        operation_id: "a1b2c3d4e5f60718293a4b5c6d7e8f90".into(),
        workspace: PathBuf::from(WORKSPACE),
        generation_before: 4,
        generation_after: 6,
        state: RecordState::Published,
        application: ApplicationV2::Human(HumanApplication {
            project: project.into(),
            block: block.into(),
            approval_request_id: "approve-1".into(),
            approval_request_hash: "c".repeat(64),
            previous: TranslationSource::None {},
            target_format: "zh-json/1".into(),
            logical_path: path.clone(),
            before: None,
            after: "f".repeat(64),
        }),
        events: EventBatch {
            expected_events: 5,
            expected_bytes: 512,
            history_sha256: HISTORY_SHA.into(),
            encoded_events: vec![
                crate::codec::encode_event(&CourtEvent::Clock(1_700_000_000)),
                crate::codec::encode_event(&CourtEvent::HumanTranslationApproved {
                    approval: Box::new(approval),
                }),
            ],
        },
        targets: vec![TargetState {
            path,
            before: FileState::Absent,
            after: FileState::Present("f".repeat(64)),
        }],
    }
}

#[test]
fn second_format_human_round_trips_without_changing_v1_readers() {
    let record = human_record();
    let bytes = encode_record_v2(&record).expect("编码第二版");
    match decode_record_any(&bytes).expect("解码第二版") {
        DecodedRecovery::V2(found) => assert_eq!(found, record),
        other => panic!("应为第二版，却是 {other:?}"),
    }
    assert!(matches!(
        decode_record(&bytes),
        Err(RecoveryError::Newer {
            found: 2,
            supported: 1
        })
    ));
    let v1 = encode_record(&fixture()).expect("编码第一版");
    assert!(matches!(decode_record_any(&v1), Ok(DecodedRecovery::V1(_))));

    let mut future: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    future["format_version"] = 3.into();
    let future = serde_json::to_vec(&future).expect("JSON");
    assert!(matches!(
        decode_record_any(&future),
        Err(RecoveryError::Newer {
            found: 3,
            supported: 2
        })
    ));
}

#[test]
fn second_format_model_branch_keeps_the_old_application_event() {
    let applied = CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: Vec::new(),
    };
    let record = RecoveryRecordV2 {
        operation_id: "a1b2c3d4e5f60718293a4b5c6d7e8f90".into(),
        workspace: PathBuf::from(WORKSPACE),
        generation_before: 4,
        generation_after: 6,
        state: RecordState::Prepared,
        application: ApplicationV2::Model(ModelApplication {
            task: 7,
            changes_version: CHANGES_VERSION.into(),
            skipped: Vec::new(),
        }),
        events: EventBatch {
            expected_events: 12,
            expected_bytes: 4096,
            history_sha256: HISTORY_SHA.into(),
            encoded_events: vec![crate::codec::encode_event(&applied)],
        },
        targets: vec![TargetState {
            path: "docs/notes.md".into(),
            before: FileState::Absent,
            after: FileState::Present(CREATED_SHA.into()),
        }],
    };
    let bytes = encode_record_v2(&record).expect("编码第二版模型来源");
    assert_eq!(
        decode_record_any(&bytes).expect("解码"),
        DecodedRecovery::V2(record)
    );
}

#[test]
fn second_format_human_rejects_mismatch_and_cross_branch_fields() {
    assert!(encode_record_v2(&human_record()).is_ok());

    let mut wrong_hash = human_record();
    if let ApplicationV2::Human(app) = &mut wrong_hash.application {
        app.approval_request_hash = "d".repeat(64);
    }
    assert!(encode_record_v2(&wrong_hash).is_err());

    let mut wrong_target = human_record();
    if let ApplicationV2::Human(app) = &mut wrong_target.application {
        app.after = "e".repeat(64);
    }
    assert!(encode_record_v2(&wrong_target).is_err());

    let mut two_targets = human_record();
    two_targets.targets.push(TargetState {
        path: "docs/other.md".into(),
        before: FileState::Absent,
        after: FileState::Present("e".repeat(64)),
    });
    assert!(encode_record_v2(&two_targets).is_err());

    let mut model_event = human_record();
    model_event.events.encoded_events =
        vec![crate::codec::encode_event(&CourtEvent::ChangesApplied {
            task: TaskId(7),
            skipped: Vec::new(),
        })];
    assert!(encode_record_v2(&model_event).is_err());

    for bad in [
        serde_json::json!({"kind": "human", "task": 7, "changes_version": "v1", "skipped": []}),
        serde_json::json!({"kind": "model", "task": 7, "changes_version": "v1", "skipped": [], "project": "x"}),
        serde_json::json!({"kind": "alien"}),
    ] {
        assert!(
            serde_json::from_value::<ApplicationV2>(bad).is_err(),
            "跨分支或未知种类必须拒绝"
        );
    }
}

#[test]
fn scene_classification_separates_absent_exact_partial_and_diverged() {
    let mut record = human_record();
    record.events.expected_events = record.events.encoded_events.len() as u64;
    record.events.expected_bytes = 0;
    record.events.history_sha256 =
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".into();
    let batch: Vec<u8> = record
        .events
        .encoded_events
        .iter()
        .flat_map(|line| {
            let mut bytes = line.as_bytes().to_vec();
            bytes.push(b'\n');
            bytes
        })
        .collect();
    assert_eq!(
        classify_scene(&record, b"").unwrap(),
        SceneEvidence::CleanAbsent
    );
    assert_eq!(
        classify_scene(&record, &batch).unwrap(),
        SceneEvidence::ExactAtSlot
    );
    assert_eq!(
        classify_scene(&record, &batch[..batch.len() / 2]).unwrap(),
        SceneEvidence::Partial
    );
    assert_eq!(
        classify_scene(&record, b"v1\tCLOCK\t1\n").unwrap(),
        SceneEvidence::Diverged
    );
    let mut changed = record.clone();
    changed.events.history_sha256 = "0".repeat(64);
    assert_eq!(
        classify_scene(&changed, b"").unwrap(),
        SceneEvidence::Diverged
    );
}

fn assert_v2_rejected(record: &RecoveryRecordV2, reason: &str) {
    match encode_record_v2(record) {
        Ok(_) => panic!("不应通过校验: {reason}"),
        Err(RecoveryError::Corrupt(found)) => assert_eq!(found, reason),
        Err(other) => panic!("期望 Corrupt，却是 {other}"),
    }
}

/// 同时改写来源与批次里的准奏事件，使两者仍一致，只留下待测的那一处问题。
fn edit_human(
    record: &mut RecoveryRecordV2,
    edit: impl FnOnce(&mut HumanApplication, &mut ziyuan_core::HumanApproval),
) {
    let ApplicationV2::Human(app) = &mut record.application else {
        panic!("应为人工来源");
    };
    let slot = record
        .events
        .encoded_events
        .iter_mut()
        .find(|line| line.contains("HUMANAPPROVED"))
        .expect("批次含准奏事件");
    let CourtEvent::HumanTranslationApproved { mut approval } =
        crate::codec::decode_event(slot).expect("解码准奏事件")
    else {
        panic!("应为准奏事件");
    };
    edit(app, &mut approval);
    *slot = crate::codec::encode_event(&CourtEvent::HumanTranslationApproved { approval });
}

#[test]
fn human_binding_must_sit_inside_the_fixed_prefix() {
    assert!(encode_record_v2(&human_record()).is_ok());
    // 前缀 3 条：索引 3 起都落在本批或更后，不能当作已入簿的绑定。
    for index in [3, 4, u64::MAX] {
        let mut record = human_record();
        edit_human(&mut record, |_, approval| {
            approval.request.binding.index = index;
        });
        assert_v2_rejected(&record, "送审绑定须位于本笔事务的前缀之内");
    }
    let mut no_prefix = human_record();
    no_prefix.events.expected_events = 2;
    assert_v2_rejected(&no_prefix, "送审绑定须位于本笔事务的前缀之内");
    let mut underflow = human_record();
    underflow.events.expected_events = 1;
    assert_v2_rejected(&underflow, "事件批条数超过预期");
}

#[test]
fn zero_targets_are_only_for_same_byte_approval() {
    let mut created = human_record();
    created.targets.clear();
    assert_v2_rejected(&created, "零目标只用于同字节批准：准奏前后摘要须相同");

    let mut rewritten = human_record();
    rewritten.targets.clear();
    edit_human(&mut rewritten, |app, approval| {
        app.before = Some("e".repeat(64));
        approval.request.target.before = Some("e".repeat(64));
    });
    assert_v2_rejected(&rewritten, "零目标只用于同字节批准：准奏前后摘要须相同");

    let mut same = human_record();
    same.targets.clear();
    edit_human(&mut same, |app, approval| {
        app.before = Some(app.after.clone());
        approval.request.target.before = Some(app.after.clone());
    });
    let bytes = encode_record_v2(&same).expect("同字节批准可编码");
    assert_eq!(
        decode_record_any(&bytes).expect("解码"),
        DecodedRecovery::V2(same)
    );
}

#[test]
fn second_format_limit_counts_escaped_utf8_envelope_bytes() {
    let with_workspace = |suffix: &str| {
        let mut record = human_record();
        record.workspace = PathBuf::from(format!("/tmp/{suffix}"));
        record
    };
    let base = encode_record_v2(&with_workspace("")).expect("编码").len();
    let room = MAX_RECORD_BYTES - base;
    // 每单元原文 5 字节：3 字节汉字、反斜杠（转义成 2 字节）、U+0001（转义成 6 字节），共 11 字节。
    let unit = "紫\\\u{1}";
    let units = room / 11 - 1;
    let fill = format!("{}{}", unit.repeat(units), "a".repeat(room - units * 11));
    assert!(fill.len() < room, "原文字节须少于信封实际字节");

    let at_limit = with_workspace(&fill);
    let bytes = encode_record_v2(&at_limit).expect("恰好上限可编码");
    assert_eq!(bytes.len(), MAX_RECORD_BYTES);
    assert_eq!(
        decode_record_any(&bytes).expect("恰好上限可解码"),
        DecodedRecovery::V2(at_limit)
    );

    for over in [format!("{fill}a"), fill.replacen('a', "\u{1}", 1)] {
        match encode_record_v2(&with_workspace(&over)) {
            Err(RecoveryError::TooLarge { limit }) => assert_eq!(limit, MAX_RECORD_BYTES),
            other => panic!("超限应为 TooLarge，却是 {other:?}"),
        }
    }
    let mut padded = bytes;
    padded.push(b' ');
    assert!(matches!(
        decode_record_any(&padded),
        Err(RecoveryError::TooLarge { .. })
    ));
}
