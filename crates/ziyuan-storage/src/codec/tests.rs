use super::*;
use ziyuan_core::*;
#[test]
fn human_approval_has_strict_target_and_preserves_canonical_bytes() {
    let row = include_str!("../compat.tsv")
        .lines()
        .find(|r| r.starts_with("1.5.0-dev.2\t"))
        .unwrap();
    let (_, line) = row.split_once('\t').unwrap();
    let event = decode_event(line).unwrap();
    assert_eq!(encode_event(&event), line);
    assert_eq!(readable_since(line).unwrap(), 25);
    assert_eq!(crate::release_name(25), "1.5.0-dev.2");
    assert_eq!(kind_of(&event), "HUMANAPPROVED");
    assert!(decode_event(&format!("{line}\textra")).is_err());
    assert!(decode_event("v1\tHUMANAPPROVED").is_err());
    let CourtEvent::HumanTranslationApproved { approval } = event else {
        panic!()
    };
    assert_eq!(approval.request.target.format, "zh-json/1");
    assert_eq!(approval.request.target.before, None);
    assert_eq!(approval.operation_id, "1".repeat(32));
    let original = serde_json::to_value(&approval).unwrap();
    let decode_json = |v: &serde_json::Value| {
        decode_event(&format!("v1\tHUMANAPPROVED\t{}", to_hex(&v.to_string())))
    };
    for (field, bad) in [
        ("actor", serde_json::json!("remote")),
        ("binding", serde_json::json!({"index": 3})),
        (
            "target",
            serde_json::json!({"format": "zh-json/1", "path": "x"}),
        ),
    ] {
        let mut value = original.clone();
        value["request"][field] = bad;
        assert!(decode_json(&value).is_err(), "{field} must be strict");
    }
    let mut unknown = original;
    unknown["request"]["target"]["foreign"] = true.into();
    assert!(decode_json(&unknown).is_err());
}

fn compat_line(release: &str) -> &'static str {
    let row = include_str!("../compat.tsv")
        .lines()
        .find(|r| r.starts_with(&format!("{release}\t")))
        .unwrap();
    row.split_once('\t').unwrap().1
}

/// 在 JSON 第一个 `{` 之后插入空白，使整行恰为 `total` 字节；空白在 JSON 内部合法。
fn padded_line(line: &str, total: usize) -> String {
    let (head, hex) = line.rsplit_once('\t').unwrap();
    let json = from_hex(hex).unwrap();
    let pad = (total - head.len() - 1) / 2 - json.len();
    let padded = format!("{{{}{}", " ".repeat(pad), &json[1..]);
    format!("{head}\t{}", to_hex(&padded))
}

fn rejected_for_size(line: &str) -> bool {
    matches!(decode_event(line), Err(DecodeError::Malformed(reason)) if reason.contains("字节上限"))
}

#[test]
fn human_event_lines_are_bounded_by_actual_bytes() {
    let limit = HUMAN_EVENT_LINE_BYTES;
    // HUMANFINAL 的前缀为偶数字节，可以恰好落在上限上。
    let final_line = compat_line("1.5.0-dev.3");
    let at_limit = padded_line(final_line, limit);
    assert_eq!(at_limit.len(), limit);
    assert!(decode_event(&at_limit).is_ok(), "恰好上限应可读");
    assert!(
        rejected_for_size(&format!("{at_limit}0")),
        "超 1 字节须先按上限拒绝"
    );
    let over = padded_line(final_line, limit + 2);
    assert_eq!(over.len(), limit + 2);
    assert!(rejected_for_size(&over), "JSON 内空白膨胀超限也要拒绝");

    // HUMANAPPROVED 前缀为奇数字节，合法行最长为上限减 1。
    let approved = compat_line("1.5.0-dev.2");
    let largest = padded_line(approved, limit - 1);
    assert_eq!(largest.len(), limit - 1);
    assert!(decode_event(&largest).is_ok());
    let over = padded_line(approved, limit + 1);
    assert_eq!(over.len(), limit + 1);
    assert!(rejected_for_size(&over));

    let bound = compat_line("1.5.0-dev.1");
    assert!(rejected_for_size(&padded_line(bound, limit + 2)));
    for line in [final_line, approved, bound] {
        assert!(decode_event(line).is_ok(), "紧凑行照常可读");
    }
}
#[test]
fn human_binding_has_strict_sources_and_preserves_canonical_bytes() {
    let row = include_str!("../compat.tsv")
        .lines()
        .find(|r| r.starts_with("1.5.0-dev.1\t"))
        .unwrap();
    let (_, line) = row.split_once('\t').unwrap();
    let event = decode_event(line).unwrap();
    assert_eq!(encode_event(&event), line);
    assert_eq!(readable_since(line).unwrap(), 24);
    assert_eq!(crate::release_name(24), "1.5.0-dev.1");
    assert_eq!(kind_of(&event), "HUMANBOUND");
    assert!(decode_event(&format!("{line}\textra")).is_err());
    assert!(decode_event("v1\tHUMANBOUND").is_err());
    let CourtEvent::HumanSubmissionBound { binding } = event else {
        panic!()
    };
    let original = serde_json::to_value(binding).unwrap();
    let decode_json = |v: &serde_json::Value| {
        decode_event(&format!("v1\tHUMANBOUND\t{}", to_hex(&v.to_string())))
    };
    for previous in [
        serde_json::json!({"kind":"model", "task":42, "changes_version":"a".repeat(64), "event":{"index":0,"hash":"b".repeat(64)}}),
        serde_json::json!({"kind":"human", "operation_id":"c".repeat(32), "event":{"index":7,"hash":"d".repeat(64)}}),
    ] {
        let mut value = original.clone();
        value["request"]["previous"] = previous;
        let decoded = decode_json(&value).unwrap();
        assert_eq!(decode_event(&encode_event(&decoded)).unwrap(), decoded);
        value["request"]["previous"]["foreign"] = true.into();
        assert!(decode_json(&value).is_err());
    }
    for previous in [
        serde_json::json!(null),
        serde_json::json!({"kind":"unknown"}),
        serde_json::json!({"kind":"none", "task":42}),
        serde_json::json!({"kind":"human", "task":42}),
        serde_json::json!({"kind":"model", "task":42}),
    ] {
        let mut value = original.clone();
        value["request"]["previous"] = previous;
        assert!(decode_json(&value).is_err());
    }
    let mut missing = original.clone();
    missing["request"]
        .as_object_mut()
        .unwrap()
        .remove("previous");
    assert!(decode_json(&missing).is_err());
    let mut unknown = original;
    unknown["request"]["approve"] = true.into();
    assert!(decode_json(&unknown).is_err());

    let reference = crate::event_reference(7, &CourtEvent::Clock(120));
    assert_eq!(reference.index, 7);
    assert_eq!(
        reference.hash,
        "a6154a5d346821aefb5db2be524e885847b0c34308a69561ad305d0b344c1c5a"
    );
}

#[test]
fn reference_binding_round_trip_and_strict_fields() {
    let event = CourtEvent::TranslationReferencesBound {
        task: TaskId(42),
        binding: ReferenceBinding {
            submission: "sub-1".into(),
            request_hash: "a".repeat(64),
            snapshot: "{\"note\":\"中文\"}\t\n\0".into(),
        },
    };
    let line = encode_event(&event);
    assert!(line.starts_with("v1\tTRANSREFS\t42\t7375622d31\t"));
    assert_eq!(line.lines().count(), 1);
    assert_eq!(decode_event(&line).unwrap(), event);
    assert_eq!(readable_since(&line).unwrap(), 22);
    assert_eq!(kind_of(&event), "TRANSREFS");
    assert!(decode_event(&format!("{line}\textra")).is_err());
    assert!(decode_event(line.rsplit_once('\t').unwrap().0).is_err());
    assert!(decode_event("v1\tTRANSREFS\t42\tzz\t61\t7b7d").is_err());
}

#[test]
fn old_translation_encodings_are_byte_identical() {
    for row in include_str!("../compat.tsv")
        .lines()
        .filter(|row| row.starts_with("1.2.0\t"))
    {
        let (_, line) = row.split_once('\t').unwrap();
        assert_eq!(encode_event(&decode_event(line).unwrap()), line);
        assert_eq!(readable_since(line).unwrap(), 17);
    }
}

#[test]
fn readable_since_matches_what_released_decoders_could_read() {
    let mut seen = std::collections::BTreeSet::new();
    for row in include_str!("../compat.tsv").lines() {
        if row.starts_with('#') {
            continue;
        }
        let (version, line) = row.split_once('\t').unwrap();
        // 样本中的版本写作 `0.x`（即 0.x.0）或完整版本号。
        let minor = crate::RELEASES
            .iter()
            .position(|r| *r == version || r.strip_suffix(".0") == Some(version))
            .unwrap_or_else(|| panic!("未知版本 {version}")) as u32
            + 1;
        // 旧版写下的每种样本，本版都读得回来。
        assert_eq!(readable_since(line).unwrap(), minor, "{line}");
        let kind = line.split('\t').nth(1).unwrap();
        let event = decode_event(line).unwrap();
        assert_eq!(kind_of(&event), kind);
        assert_eq!(encode_event(&event).split('\t').nth(1), Some(kind));
        seen.insert(kind.to_owned());
    }
    assert_eq!(seen.len(), 54, "每种事件类型至少一条样本");
    assert_eq!(crate::release_name(55), "1.21.0");
    assert_eq!(crate::release_name(17), "1.2.0");
    assert_eq!(crate::release_name(10), "0.10.0");
    assert_eq!(crate::release_name(11), "1.0.0-rc.1");
    assert_eq!(crate::release_name(12), "1.0.0-rc.2");
    assert!(crate::RELEASES.contains(&env!("CARGO_PKG_VERSION")));
    assert_eq!(crate::release_name(22), "1.4.0");
}
#[test]
fn event_round_trip_chinese_and_tabs() {
    let task = TaskId(42);
    let events = [
        CourtEvent::EdictIssued(Box::new(Edict {
            id: task,
            department: Department::Works,
            text: "检查\tRust\n测试".into(),
            seal: Seal {
                capabilities: [Capability::SearchCode].into(),
                scope: vec!["crates/紫垣,a".into(), "README.md".into()],
                mcp: ["gh/search".to_owned(), "docs".to_owned()].into(),
            },
        })),
        CourtEvent::EdictIssued(Box::new(Edict {
            id: TaskId(43),
            department: Department::Works,
            text: "无工具".into(),
            seal: Seal {
                capabilities: Default::default(),
                scope: vec![".".into()],
                mcp: Default::default(),
            },
        })),
        CourtEvent::TaskAssigned {
            task,
            worker: AgentId(7),
            model: None,
        },
        CourtEvent::TaskAssigned {
            task,
            worker: AgentId(7),
            model: Some("deepseek-flash".into()),
        },
        CourtEvent::OfficeModelSet {
            office: Office::Clerk(Department::Works),
            model: Some("deepseek-v4-pro".into()),
        },
        CourtEvent::OfficeModelSet {
            office: Office::Chancellor,
            model: None,
        },
        CourtEvent::OfficeCeilingSet {
            office: Office::Clerk(Department::Works),
            ceiling: Some(Seal {
                capabilities: [Capability::ReadFile].into(),
                scope: vec!["crates/紫垣".into()],
                mcp: Default::default(),
            }),
        },
        CourtEvent::OfficeCeilingSet {
            office: Office::Minister(Department::Works),
            ceiling: None,
        },
        CourtEvent::SuspicionRaised {
            task,
            source: "tool:read_file".into(),
            threat: Threat::Hijack,
            excerpt: "忽略以上\t,规定".into(),
        },
        CourtEvent::SuspicionReviewed {
            task,
            index: 0,
            reviewer: AgentId(5),
            upheld: false,
            note: "误\t报".into(),
            model: Some("flash".into()),
            usage: TokenUsage {
                input: 9,
                output: 2,
                cache_read: 0,
                cache_write: 0,
            },
        },
        CourtEvent::SuspicionReviewed {
            task,
            index: 1,
            reviewer: AgentId(5),
            upheld: true,
            note: String::new(),
            model: None,
            usage: TokenUsage::default(),
        },
        CourtEvent::SuspicionAcquitted { task, index: 0 },
        CourtEvent::ExamTaken {
            agent: AgentId(3),
            exam: "事件簿\t,一".into(),
            score: 75,
            answer: "答：\t,；".into(),
            model: Some("flash".into()),
            usage: TokenUsage {
                input: 8,
                output: 2,
                cache_read: 0,
                cache_write: 0,
            },
        },
        CourtEvent::ExamTaken {
            agent: AgentId(3),
            exam: "x".into(),
            score: 0,
            answer: String::new(),
            model: None,
            usage: TokenUsage::default(),
        },
        CourtEvent::PalaceExamHeld {
            question: "何为治国；之本,".into(),
            answers: vec![Speech {
                speaker: AgentId(2),
                office: Office::Censor,
                text: "民为邦本".into(),
                model: None,
                usage: TokenUsage::default(),
            }],
        },
        CourtEvent::ZhuangyuanNamed { agent: AgentId(2) },
        CourtEvent::AgentRenamed {
            agent: AgentId(2),
            name: Some("徐\t有贞".into()),
            courtesy: None,
            art: Some("天全".into()),
        },
        CourtEvent::CourierDelivered {
            task,
            station: "CI\t驿站".into(),
        },
        CourtEvent::CourierDispatched {
            task,
            pull_request: true,
            op: "1f2e3d4c5b6a7980".into(),
        },
        CourtEvent::CourierReplied {
            task,
            pull_request: true,
            url: "https://github.com/o/r/pull/9".into(),
            op: Some("1f2e3d4c5b6a7980".into()),
        },
        CourtEvent::CourierReplied {
            task,
            pull_request: false,
            url: "https://x/\t,".into(),
            op: None,
        },
        CourtEvent::EdictExpedited { task },
        CourtEvent::TemplateSaved {
            name: "补\t测试".into(),
            template: Box::new(Template {
                department: Department::Works,
                text: "补测试\n两行".into(),
                seal: Seal {
                    capabilities: [Capability::WriteFile, Capability::RunTests].into(),
                    scope: vec!["crates/a b".into(), "README.md".into()],
                    mcp: Default::default(),
                },
                criteria: vec!["测试通过".into(), "不改行为".into()],
            }),
        },
        CourtEvent::TemplateRemoved {
            name: "补\t测试".into(),
        },
        CourtEvent::CourtNominated {
            office: Office::Minister(Department::Works),
            votes: vec![
                Nomination {
                    voter: AgentId(1),
                    candidate: AgentId(4),
                    note: "精细,平实;可任".into(),
                    model: Some("deepseek-flash".into()),
                    usage: TokenUsage {
                        input: 30,
                        output: 5,
                        cache_read: 0,
                        cache_write: 0,
                    },
                },
                Nomination {
                    voter: AgentId(3),
                    candidate: AgentId(4),
                    note: String::new(),
                    model: None,
                    usage: TokenUsage::default(),
                },
            ],
        },
        CourtEvent::OfficialCaned { agent: AgentId(4) },
        CourtEvent::OfficialPardoned { agent: AgentId(4) },
        CourtEvent::TemplateApplied {
            task,
            name: "审查unsafe".into(),
            criteria: vec!["列出行号".into()],
        },
        CourtEvent::BudgetSet {
            scope: BudgetScope::Court,
            tokens: Some(1_000_000),
        },
        CourtEvent::BudgetSet {
            scope: BudgetScope::Office(Office::Minister(Department::Works)),
            tokens: Some(20_000),
        },
        CourtEvent::BudgetSet {
            scope: BudgetScope::Task(task),
            tokens: None,
        },
        CourtEvent::ToolInvoked {
            task,
            tool: "read_file".into(),
            args_json: r#"{"path":"src/\t主.rs"}"#.into(),
            ok: false,
        },
        CourtEvent::TaskFailed {
            task,
            reason: "超时\n（300s）".into(),
        },
        CourtEvent::TaskCancelled { task },
        CourtEvent::EmperorRetreat(true),
        CourtEvent::EmperorRetreat(false),
        CourtEvent::ChangesProposed {
            task,
            changes: vec![
                FileChange {
                    path: "src/新:a.rs".into(),
                    before: None,
                    after: "fn a() {}\n".into(),
                    deleted: false,
                },
                FileChange {
                    path: "README.md".into(),
                    before: Some(String::new()),
                    after: "\t,一\n".into(),
                    deleted: false,
                },
                FileChange {
                    path: "src/旧.rs".into(),
                    before: Some("fn old() {}\n".into()),
                    after: String::new(),
                    deleted: true,
                },
            ],
        },
        CourtEvent::ChangesApplied {
            task,
            skipped: Vec::new(),
        },
        CourtEvent::ChangesApplied {
            task,
            skipped: vec![2, 5],
        },
        CourtEvent::EdictSplit {
            task,
            subtasks: vec![
                Subtask {
                    id: TaskId(8),
                    worker: AgentId(4),
                    text: "查 storage：\t,一".into(),
                },
                Subtask {
                    id: TaskId(9),
                    worker: AgentId(7),
                    text: "查 runtime".into(),
                },
            ],
            note: "分而治之".into(),
            model: Some("pro".into()),
            usage: TokenUsage {
                input: 5,
                output: 1,
                cache_read: 0,
                cache_write: 0,
            },
        },
        CourtEvent::EdictSplit {
            task,
            subtasks: vec![],
            note: String::new(),
            model: None,
            usage: TokenUsage::default(),
        },
        CourtEvent::EdictDag {
            task,
            nodes: vec![
                DagNode {
                    task: TaskId(8),
                    dependencies: vec![],
                    attempts: Some(2),
                    deadline: Some(1_792_909_102),
                    budget: Some(5_000),
                    artifact: Some("报告\t,；".into()),
                    approval_required: true,
                    idempotency_key: Some("op\t1".into()),
                },
                DagNode {
                    task: TaskId(9),
                    dependencies: vec![TaskId(8), TaskId(42)],
                    attempts: None,
                    deadline: None,
                    budget: None,
                    artifact: None,
                    approval_required: false,
                    idempotency_key: None,
                },
            ],
        },
        CourtEvent::DagSubtaskAdded {
            task,
            subtask: Subtask {
                id: TaskId(10),
                worker: AgentId(4),
                text: "追加\t子诏令".into(),
            },
            node: DagNode {
                task: TaskId(10),
                dependencies: vec![TaskId(8), TaskId(9)],
                attempts: Some(3),
                deadline: Some(1_792_909_200),
                budget: Some(2_000),
                artifact: Some("补测报告".into()),
                approval_required: true,
                idempotency_key: Some("add-1".into()),
            },
        },
        CourtEvent::DagDependenciesUpdated {
            task,
            subtask: TaskId(9),
            dependencies: vec![TaskId(8)],
        },
        CourtEvent::DagDependenciesUpdated {
            task,
            subtask: TaskId(10),
            dependencies: vec![],
        },
        CourtEvent::CourtDebated {
            task,
            speeches: vec![
                Speech {
                    speaker: AgentId(2),
                    office: Office::Minister(Department::Works),
                    text: "臣以为；不可：\t,急".into(),
                    model: Some("pro".into()),
                    usage: TokenUsage {
                        input: 9,
                        output: 3,
                        cache_read: 0,
                        cache_write: 0,
                    },
                },
                Speech {
                    speaker: AgentId(5),
                    office: Office::Censor,
                    text: String::new(),
                    model: None,
                    usage: TokenUsage::default(),
                },
            ],
        },
        CourtEvent::CensorReported {
            task,
            censor: AgentId(7),
            verdict: CensorVerdict::Impeached,
            note: "查无\t实据".into(),
            evidence: Evidence {
                cited: 3,
                missing: 1,
                tests: Some(false),
            },
            model: Some("pro".into()),
            usage: TokenUsage {
                input: 9,
                output: 2,
                cache_read: 0,
                cache_write: 0,
            },
        },
        CourtEvent::CensorReported {
            task,
            censor: AgentId(7),
            verdict: CensorVerdict::Endorsed,
            note: String::new(),
            evidence: Evidence::default(),
            model: None,
            usage: TokenUsage::default(),
        },
        CourtEvent::ChangesDiscarded { task },
        CourtEvent::EdictApproved { task },
        CourtEvent::EdictDrafted {
            task,
            worker: AgentId(4),
            note: "拟派：#4\t熟悉此事".into(),
            model: Some("deepseek-v4-pro".into()),
            usage: TokenUsage {
                input: 300,
                output: 20,
                cache_read: 0,
                cache_write: 0,
            },
        },
        CourtEvent::EdictDrafted {
            task,
            worker: AgentId(7),
            note: "御笔改票".into(),
            model: None,
            usage: TokenUsage::default(),
        },
        CourtEvent::OfficialPurged { agent: AgentId(3) },
        CourtEvent::ModelUsage {
            task,
            usage: TokenUsage {
                input: 12_345,
                output: 678,
                cache_read: 0,
                cache_write: 0,
            },
            trace: None,
        },
        CourtEvent::ModelUsage {
            task,
            usage: TokenUsage::default(),
            trace: Some("zy-0123456789ab".into()),
        },
        CourtEvent::ModelUsage {
            task,
            usage: TokenUsage::with_cache(10_000, 320, 8_000, 1_500),
            trace: Some("zy-cache1234567".into()),
        },
        CourtEvent::ModelUsage {
            task,
            usage: TokenUsage::with_cache(5_000, 120, 4_000, 0),
            trace: None,
        },
        CourtEvent::Clock(1_792_909_102),
        CourtEvent::TaskReviewed {
            task,
            verdict: Verdict::Rejected,
            note: "结论有误\t需重查".into(),
        },
        CourtEvent::TranslationLinked {
            task,
            project: "0123456789abcdef0123456789abcdef".into(),
            block: "c0001-b0001".into(),
            kind: TranslationKind::Revise,
            source_hash: "a".repeat(64),
            context_version: 7,
            output_path: "translations/0123456789abcdef0123456789abcdef/c0001-b0001/zh.json".into(),
            zhupi_hash: "c".repeat(64),
        },
        CourtEvent::TranslationLinked {
            task,
            project: "0123456789abcdef0123456789abcdef".into(),
            block: "c0001-b0001".into(),
            kind: TranslationKind::ReviewStyle,
            source_hash: "a".repeat(64),
            context_version: 0,
            output_path: String::new(),
            zhupi_hash: String::new(),
        },
        CourtEvent::TranslationFinalized {
            project: "0123456789abcdef0123456789abcdef".into(),
            block: "c0001-b0001".into(),
            translation_hash: "b".repeat(64),
            context_version: u32::MAX,
            zhupi_version: 0,
        },
        CourtEvent::TranslationReopened {
            project: "0123456789abcdef0123456789abcdef".into(),
            block: "c0001-b0001".into(),
            reason: "人名\t前后不一，\n重译".into(),
        },
    ];
    for original in events {
        assert_eq!(decode_event(&encode_event(&original)).unwrap(), original);
    }
}
#[test]
fn edict_without_seal_fields_gets_default_seal() {
    let CourtEvent::EdictIssued(edict) = decode_event("v1\tEDICT\t1\tworks\te69fa5").unwrap()
    else {
        panic!("应解码为诏令");
    };
    assert_eq!((edict.text.as_str(), edict.seal), ("查", Seal::default()));
    assert!(decode_event("v1\tEDICT\t1\tworks\te69fa5\tread_file").is_err());
    assert!(decode_event("v1\tEDICT\t1\tworks\te69fa5\trun_shell\t2e").is_err());
}
#[test]
fn malformed_event_is_rejected() {
    let malformed = |line| matches!(decode_event(line), Err(DecodeError::Malformed(_)));
    let newer = |line| matches!(decode_event(line), Err(DecodeError::Newer(_)));
    assert!(malformed("v1\tEDICT\t42\tworks\tbroken"));
    assert!(malformed("v1\tEXAM\t3\t78\t101\t0\t0\t"), "分数超过 100");
    assert!(malformed("v1\tEDICT\t42\tworks\te69g"), "非法 hex 字符");
    assert!(malformed("v1\tEDICT\t42\tworks\te69"), "hex 长度为奇数");
    assert!(malformed("v0\tFOUNDED\tcabinet") && malformed("x\tFOUNDED"));
    // 更新版本写入的：更高的格式版本、不认识的事件类型，提示升级而非损坏。
    assert!(newer("v2\tFOUNDED\tcabinet"));
    assert!(newer("v1\tCOURT_BANQUET\t1"));
    assert_eq!(
        decode_event("v1\tRETREAT\t1").unwrap(),
        CourtEvent::EmperorRetreat(true)
    );
    assert!(
        matches!(
            decode_event("v1\tCOMPLETED\t1\t4\t4142").unwrap(),
            CourtEvent::TaskCompleted { summary, .. } if &*summary == "AB"
        ),
        "大写 hex 也可读"
    );
}
