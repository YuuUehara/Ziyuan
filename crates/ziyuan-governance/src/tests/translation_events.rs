use super::*;

#[test]
fn human_bindings_check_integrity_scope_and_replay_without_approval() {
    use ziyuan_core::{
        DraftBasis, HumanActor, HumanBindingRequest, HumanSubmissionBinding, TranslationSource,
    };
    let request = HumanBindingRequest {
        project: PROJECT.into(),
        block: BLOCK.into(),
        request_id: "bind-1".into(),
        actor: HumanActor::Local,
        submission_id: "submit-7".into(),
        revision: "d".repeat(32),
        basis: DraftBasis {
            project_hash: "a".repeat(64),
            source_hash: "b".repeat(64),
            context_version: 3,
            zhupi_hash: "c".repeat(64),
            translation_hash: None,
        },
        // Governance owns the envelope, not the app's candidate schema.
        candidate: "{}\n".into(),
        candidate_hash: "ca3d163bab055381827226140568f3bef7eaac187cebd76878e0b63e9e442356".into(),
        previous: TranslationSource::None {},
    };
    // Independently calculated SHA-256 of the domain/version/ordered request JSON.
    assert_eq!(
        human_binding_request_hash(&request),
        "3864b2134d8fceebb737f2604a9c23f918d226a6dbec9016cfe4a6c7f135fc50"
    );
    let binding = HumanSubmissionBinding {
        request_hash: human_binding_request_hash(&request),
        request,
    };
    let mut events = founding_events(1);
    let mut court = Court::replay(&events).unwrap();
    let event = court
        .propose_human_submission_binding(binding.clone())
        .unwrap();
    court.apply(&event).unwrap();
    events.push(event.clone());
    assert_eq!(
        court.human_submission_binding(PROJECT, BLOCK, "bind-1"),
        Some(&binding)
    );
    assert!(court.translation_signoff(PROJECT, BLOCK).is_none());
    assert_eq!(court.translation_tasks(PROJECT, BLOCK).count(), 0);
    assert!(
        court.apply(&event).is_err(),
        "duplicate log events must not create two receipts"
    );
    let from_log = Court::replay(&events).unwrap();
    let from_snapshot: Court =
        serde_json::from_slice(&serde_json::to_vec(&court).unwrap()).unwrap();
    for restored in [from_log, from_snapshot] {
        assert_eq!(
            restored.human_submission_binding(PROJECT, BLOCK, "bind-1"),
            Some(&binding)
        );
        assert!(
            restored
                .propose_human_submission_binding(binding.clone())
                .is_err()
        );
    }
    for edit in 0..4 {
        let mut changed = binding.clone();
        match edit {
            0 => changed.request.candidate.push(' '),
            1 => changed.request.actor = HumanActor::Web,
            2 => changed.request.basis.context_version += 1,
            _ => {
                changed.request.previous = TranslationSource::Model {
                    task: TaskId(9),
                    changes_version: format!("sha256:{}", "e".repeat(64)),
                    event: ziyuan_core::EventReference {
                        index: 3,
                        hash: "f".repeat(64),
                    },
                }
            }
        }
        assert_ne!(
            human_binding_request_hash(&changed.request),
            binding.request_hash
        );
        assert!(
            Court::replay(&founding_events(1))
                .unwrap()
                .propose_human_submission_binding(changed.clone())
                .is_err()
        );
        changed.request_hash = human_binding_request_hash(&changed.request);
        assert!(
            court.propose_human_submission_binding(changed).is_err(),
            "same scoped ID cannot be rebound"
        );
    }
    let mut another_block = binding.clone();
    another_block.request.block = "c0002-b0001".into();
    another_block.request_hash = human_binding_request_hash(&another_block.request);
    court
        .apply(
            &court
                .propose_human_submission_binding(another_block)
                .unwrap(),
        )
        .unwrap();

    let digest = |text: &str| {
        ring::digest::digest(&ring::digest::SHA256, text.as_bytes())
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    for (candidate, allowed) in [("a".repeat(800_000), true), ("\0".repeat(800_000), false)] {
        let mut large = binding.clone();
        large.request.request_id = "capacity".into();
        large.request.candidate_hash = digest(&candidate);
        large.request.candidate = candidate;
        large.request_hash = human_binding_request_hash(&large.request);
        assert_eq!(
            court.propose_human_submission_binding(large).is_ok(),
            allowed,
            "real escaped/hex event size, not character count"
        );
    }
}

#[test]
fn human_approvals_record_receipts_without_writing_or_signoff() {
    use ziyuan_core::{
        DraftBasis, EventReference, HumanActor, HumanApproval, HumanApprovalRequest,
        HumanApprovalTarget, HumanBindingRequest, HumanSubmissionBinding, TranslationSource,
    };
    let previous = TranslationSource::Human {
        operation_id: "0123456789abcdef0123456789abcdef".into(),
        event: EventReference {
            index: 1,
            hash: "a".repeat(64),
        },
    };
    let binding_request = HumanBindingRequest {
        project: PROJECT.into(),
        block: BLOCK.into(),
        request_id: "bind-1".into(),
        actor: HumanActor::Local,
        submission_id: "submit-7".into(),
        revision: "d".repeat(32),
        basis: DraftBasis {
            project_hash: "a".repeat(64),
            source_hash: "b".repeat(64),
            context_version: 3,
            zhupi_hash: "c".repeat(64),
            translation_hash: None,
        },
        candidate: "{}\n".into(),
        candidate_hash: "ca3d163bab055381827226140568f3bef7eaac187cebd76878e0b63e9e442356".into(),
        previous: previous.clone(),
    };
    let binding = HumanSubmissionBinding {
        request_hash: human_binding_request_hash(&binding_request),
        request: binding_request,
    };
    let out = format!("translations/{PROJECT}/{BLOCK}/zh.json");
    let request = HumanApprovalRequest {
        project: PROJECT.into(),
        block: BLOCK.into(),
        request_id: "approve-1".into(),
        actor: HumanActor::Local,
        submission_id: "bind-1".into(),
        binding: EventReference {
            index: 3,
            hash: "b".repeat(64),
        },
        previous,
        target: HumanApprovalTarget {
            format: "zh-json/1".into(),
            path: out,
            before: None,
            after: "f".repeat(64),
        },
    };
    // Independently calculated from the ordered domain/version/request JSON.
    assert_eq!(
        human_approval_request_hash(&request),
        "28209133f97d3a919693b4c36242e643b72428ec5c4c9c83bf71e24d76d69acd"
    );
    let make = |request: HumanApprovalRequest| HumanApproval {
        request_hash: human_approval_request_hash(&request),
        request,
        operation_id: "1".repeat(32),
    };
    let mut court = Court::replay(&founding_events(1)).unwrap();
    assert!(
        court
            .propose_human_translation_approved(make(request.clone()))
            .is_err(),
        "approval cannot invent frozen material without a binding"
    );
    let bind = court.propose_human_submission_binding(binding).unwrap();
    court.apply(&bind).unwrap();
    let expected = make(request.clone());
    let event = court
        .propose_human_translation_approved(expected.clone())
        .unwrap();
    court.apply(&event).unwrap();
    assert_eq!(
        court.human_approval(PROJECT, BLOCK, "approve-1"),
        Some(&expected)
    );
    assert_eq!(court.human_approvals(PROJECT, BLOCK).count(), 1);
    assert!(court.translation_signoff(PROJECT, BLOCK).is_none());
    assert!(court.translation_tasks(PROJECT, BLOCK).next().is_none());
    assert!(
        court.apply(&event).is_err(),
        "duplicate log events must not create two receipts"
    );
    assert!(
        court
            .propose_human_translation_approved(expected.clone())
            .is_err(),
        "same scoped request cannot be published twice"
    );

    let restored: Court = serde_json::from_slice(&serde_json::to_vec(&court).unwrap()).unwrap();
    assert_eq!(
        restored.human_approval(PROJECT, BLOCK, "approve-1"),
        Some(&expected)
    );

    // 负例放在只有送审绑定、尚无任何批准的朝廷上，避免被“同请求已入簿”的守卫掩盖。
    let mut fresh = Court::replay(&founding_events(1)).unwrap();
    fresh.apply(&bind).unwrap();
    let rejected =
        |approval: HumanApproval| match fresh.propose_human_translation_approved(approval) {
            Err(GovernanceError::Translation(reason)) => reason,
            other => panic!("应为 Translation 错误，却是 {other:?}"),
        };
    type Edit = fn(&mut HumanApprovalRequest);
    let edits: [(&str, Edit); 5] = [
        (
            "人工准奏目标路径须为 translations/0123456789abcdef0123456789abcdef/c0001-b0001/zh.json",
            |r| r.target.path = "translations/other/zh.json".into(),
        ),
        (
            "人工准奏目标格式须为 1–64 位字母、数字或 . - / _",
            |r| r.target.format = "zh json".into(),
        ),
        (
            "准奏前目标摘要须为 SHA-256（64 位小写十六进制）：\"abc\"",
            |r| r.target.before = Some("abc".into()),
        ),
        (
            "人工准奏的前一来源与送审绑定时不一致",
            |r| r.previous = TranslationSource::None {},
        ),
        ("人工准奏须引用本块已入簿的送审绑定", |r| {
            r.submission_id = "bind-9".into()
        }),
    ];
    for (reason, edit) in edits {
        let mut changed = request.clone();
        edit(&mut changed);
        assert_eq!(rejected(make(changed)), reason);
    }
    let mut forged = make(request.clone());
    forged.request_hash = "0".repeat(64);
    assert_eq!(rejected(forged), "人工准奏请求摘要不符");
    let mut bad_operation = make(request.clone());
    bad_operation.operation_id = "x".repeat(32);
    assert_eq!(
        rejected(bad_operation),
        "人工准奏操作须为 32 位小写十六进制"
    );
    // 同一朝廷上未改动的请求仍可通过：上面每个拒绝都只由所改的那一处触发。
    assert!(
        fresh
            .propose_human_translation_approved(make(request))
            .is_ok()
    );
}
#[test]
fn translation_references_validate_proposals_and_replay() {
    use ziyuan_core::ReferenceBinding;
    let mut court = Court::replay(&founding_events(1)).unwrap();
    let out = format!("translations/{PROJECT}/{BLOCK}/zh.json");
    let binding = ReferenceBinding {
        submission: "submission_1-A".into(),
        request_hash: "a".repeat(64),
        snapshot: "opaque\t快照\nnot parsed as JSON".into(),
    };
    let mut writers = Vec::new();
    for kind in [TranslationKind::Translate, TranslationKind::Revise] {
        let task = issue(&mut court, Department::Works, translation_seal(true));
        assert_eq!(court.task(task).unwrap().references, None);
        assert!(
            court
                .propose_translation_references(task, binding.clone())
                .is_err()
        );
        let event = court
            .propose_translation_link(task, translation_link(kind, &out))
            .unwrap();
        court.apply(&event).unwrap();
        writers.push(task);
    }
    let task = writers[0];
    let reject = |court: &mut Court, task, bad: ReferenceBinding| {
        assert!(
            court
                .propose_translation_references(task, bad.clone())
                .is_err()
        );
        assert!(
            court
                .apply(&CourtEvent::TranslationReferencesBound { task, binding: bad })
                .is_err()
        );
        assert_eq!(court.task(task).unwrap().references, None);
    };
    for submission in [
        "".into(),
        "a".repeat(129),
        "中文".into(),
        "a/b".into(),
        "a b".into(),
    ] {
        reject(
            &mut court,
            task,
            ReferenceBinding {
                submission,
                ..binding.clone()
            },
        );
    }
    for request_hash in ["A".repeat(64), "a".repeat(63), "g".repeat(64)] {
        reject(
            &mut court,
            task,
            ReferenceBinding {
                request_hash,
                ..binding.clone()
            },
        );
    }
    for snapshot in [String::new(), "a".repeat(32769), "中".repeat(10923)] {
        reject(
            &mut court,
            task,
            ReferenceBinding {
                snapshot,
                ..binding.clone()
            },
        );
    }
    let review = issue(&mut court, Department::Works, translation_seal(false));
    let event = court
        .propose_translation_link(review, translation_link(TranslationKind::ReviewStyle, ""))
        .unwrap();
    court.apply(&event).unwrap();
    reject(&mut court, review, binding.clone());
    assert!(
        court
            .apply(&CourtEvent::TranslationReferencesBound {
                task: TaskId(u64::MAX),
                binding: binding.clone()
            })
            .is_err()
    );

    let event = court
        .propose_translation_references(task, binding.clone())
        .unwrap();
    let mut replayed = court.clone();
    replayed.apply(&event).unwrap();
    assert_eq!(
        replayed.task(task).unwrap().references.as_ref(),
        Some(&binding)
    );
    assert!(replayed.apply(&event).is_err());
    assert!(
        replayed
            .propose_translation_references(
                task,
                ReferenceBinding {
                    submission: "new".into(),
                    ..binding.clone()
                }
            )
            .is_err()
    );
    // Submission IDs are unique across tasks, even after the first task closes.
    replayed.tasks.get_mut(&task).unwrap().status = TaskStatus::Cancelled;
    reject(&mut replayed, writers[1], binding.clone());
    let boundary = ReferenceBinding {
        submission: "a".repeat(128),
        snapshot: "a".repeat(32768),
        ..binding.clone()
    };
    let event = replayed
        .propose_translation_references(writers[1], boundary.clone())
        .unwrap();
    replayed.apply(&event).unwrap();
    assert_eq!(
        replayed.task(writers[1]).unwrap().references.as_ref(),
        Some(&boundary)
    );
    for status in [
        TaskStatus::Assigned(AgentId(1)),
        TaskStatus::Cancelled,
        TaskStatus::Failed {
            worker: None,
            reason: "failed".into(),
        },
        TaskStatus::Completed {
            worker: AgentId(1),
            summary: "done".into(),
        },
    ] {
        court.tasks.get_mut(&task).unwrap().status = status;
        reject(&mut court, task, binding.clone());
    }
}

#[test]
fn translation_links_are_validated_and_folded_into_tasks() {
    let mut court = Court::replay(&founding_events(1)).unwrap();
    let mut log = founding_events(1);
    let translate = issue(&mut court, Department::Works, translation_seal(true));
    log.push(CourtEvent::EdictIssued(Box::new(
        court.task(translate).unwrap().edict.clone(),
    )));
    let out = format!("translations/{PROJECT}/{BLOCK}/zh.json");
    let invalid = |court: &Court, task: TaskId, link: TranslationLink| {
        matches!(
            court.propose_translation_link(task, link),
            Err(GovernanceError::Translation(_))
        )
    };
    let with = |f: &dyn Fn(&mut TranslationLink)| {
        let mut link = translation_link(TranslationKind::Translate, &out);
        f(&mut link);
        link
    };
    assert!(invalid(
        &court,
        translate,
        with(&|l| l.project = "ABCDEF".into())
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| l.project = PROJECT.to_uppercase())
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| l.block = "c1-b1".into())
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| l.block = "c0001/b0001".into())
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| l.source_hash = "A".repeat(64))
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| l.source_hash = "a".repeat(63))
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| l.output_path = String::new())
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| l.output_path = "zh.json".into())
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| { l.output_path = format!("translations/{PROJECT}/c0001-b0002/zh.json") })
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| { l.output_path = format!("translations/{PROJECT}/{BLOCK}/../zh.json") })
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| { l.output_path = format!("translations\\{PROJECT}\\{BLOCK}\\zh.json") })
    ));
    assert!(invalid(
        &court,
        translate,
        with(&|l| { l.output_path = format!("translations/{PROJECT}/{BLOCK}/") })
    ));
    assert!(invalid(
        &court,
        translate,
        translation_link(TranslationKind::ReviewFidelity, "")
    ));
    assert_eq!(
        court.propose_translation_link(
            TaskId(99),
            translation_link(TranslationKind::Translate, &out)
        ),
        Err(GovernanceError::UnknownEdict(TaskId(99)))
    );

    let link = translation_link(TranslationKind::Translate, &out);
    let event = court
        .propose_translation_link(translate, link.clone())
        .unwrap();
    assert_eq!(
        event,
        CourtEvent::TranslationLinked {
            task: translate,
            project: PROJECT.into(),
            block: BLOCK.into(),
            kind: TranslationKind::Translate,
            source_hash: "a".repeat(64),
            context_version: 0,
            output_path: out.clone(),
            zhupi_hash: "b".repeat(64),
        }
    );
    court.apply(&event).unwrap();
    log.push(event.clone());
    assert_eq!(
        court.task(translate).unwrap().translation,
        Some(link.clone())
    );
    // 一件诏令只关联一次。
    assert!(invalid(&court, translate, link.clone()));
    assert!(matches!(
        court.apply(&event),
        Err(GovernanceError::Translation(_))
    ));

    // 审校须只读，且不写译稿。
    let review = issue(&mut court, Department::Works, translation_seal(false));
    log.push(CourtEvent::EdictIssued(Box::new(
        court.task(review).unwrap().edict.clone(),
    )));
    assert!(invalid(
        &court,
        review,
        translation_link(TranslationKind::ReviewStyle, &out)
    ));
    assert!(invalid(
        &court,
        review,
        translation_link(TranslationKind::Revise, &out)
    ));
    let event = court
        .propose_translation_link(review, translation_link(TranslationKind::ReviewStyle, ""))
        .unwrap();
    court.apply(&event).unwrap();
    log.push(event);
    let writing = issue(&mut court, Department::Works, translation_seal(true));
    assert!(invalid(
        &court,
        writing,
        translation_link(TranslationKind::ReviewFidelity, "")
    ));
    // 初译、修订须为工部诏令。
    let rites = issue(&mut court, Department::Rites, Seal::default());
    assert!(invalid(
        &court,
        rites,
        translation_link(TranslationKind::Revise, &out)
    ));
    // 已结束的诏令不得关联。
    court
        .apply(&CourtEvent::TaskCancelled { task: writing })
        .unwrap();
    assert_eq!(
        court.propose_translation_link(writing, translation_link(TranslationKind::Revise, &out)),
        Err(GovernanceError::TaskFinished(writing))
    );

    let linked: Vec<TaskId> = court
        .translation_tasks(PROJECT, BLOCK)
        .map(|t| t.edict.id)
        .collect();
    assert_eq!(linked, [translate, review]);
    assert_eq!(court.translation_tasks(PROJECT, "c0001-b0002").count(), 0);

    // 回放得同一结果。
    let replayed = Court::replay(&log).unwrap();
    assert_eq!(replayed.task(translate).unwrap().translation, Some(link));
    assert_eq!(replayed.translation_tasks(PROJECT, BLOCK).count(), 2);
}

#[test]
fn translation_signoff_follows_the_last_finalize_or_reopen() {
    let mut court = Court::replay(&founding_events(1)).unwrap();
    assert_eq!(court.translation_signoff(PROJECT, BLOCK), None);
    let bad =
        |r: Result<CourtEvent, GovernanceError>| matches!(r, Err(GovernanceError::Translation(_)));
    let hash = "b".repeat(64);
    assert!(bad(court.propose_translation_finalized(
        "x".into(),
        BLOCK.into(),
        hash.clone(),
        1,
        2
    )));
    assert!(bad(court.propose_translation_finalized(
        PROJECT.into(),
        "b0001".into(),
        hash.clone(),
        1,
        2
    )));
    assert!(bad(court.propose_translation_finalized(
        PROJECT.into(),
        BLOCK.into(),
        "zz".into(),
        1,
        2
    )));
    assert!(bad(court.propose_translation_reopened(
        PROJECT.into(),
        BLOCK.into(),
        "  ".into()
    )));
    assert!(bad(court.propose_translation_reopened(
        PROJECT.into(),
        BLOCK.into(),
        "一\n二".into()
    )));
    assert!(bad(court.propose_translation_reopened(
        PROJECT.into(),
        BLOCK.into(),
        "长".repeat(501)
    )));

    let finalize = court
        .propose_translation_finalized(PROJECT.into(), BLOCK.into(), hash.clone(), 3, 2)
        .unwrap();
    court.apply(&finalize).unwrap();
    assert_eq!(
        court.translation_signoff(PROJECT, BLOCK),
        Some(&Signoff::Finalized {
            translation_hash: hash.clone(),
            context_version: 3,
            zhupi_version: 2,
        })
    );
    let reopen = court
        .propose_translation_reopened(PROJECT.into(), BLOCK.into(), "人名前后不一".into())
        .unwrap();
    court.apply(&reopen).unwrap();
    assert_eq!(
        court.translation_signoff(PROJECT, BLOCK),
        Some(&Signoff::Reopened {
            reason: "人名前后不一".into()
        })
    );
    assert_eq!(court.translation_signoff(PROJECT, "c0001-b0002"), None);
    let signed: Vec<&str> = court
        .translation_signoffs(PROJECT)
        .map(|(b, _)| b)
        .collect();
    assert_eq!(signed, [BLOCK]);
    // 回放时同样校验。
    assert!(matches!(
        court.apply(&CourtEvent::TranslationReopened {
            project: PROJECT.into(),
            block: BLOCK.into(),
            reason: String::new(),
        }),
        Err(GovernanceError::Translation(_))
    ));
}

#[test]
fn human_finalization_references_an_approval_receipt_and_replays() {
    use ziyuan_core::{
        DraftBasis, EventReference, HumanActor, HumanApproval, HumanApprovalRequest,
        HumanApprovalTarget, HumanBindingRequest, HumanFinalization, HumanSubmissionBinding,
        TranslationSource,
    };
    let previous = TranslationSource::None {};
    let binding_request = HumanBindingRequest {
        project: PROJECT.into(),
        block: BLOCK.into(),
        request_id: "bind-1".into(),
        actor: HumanActor::Local,
        submission_id: "submit-7".into(),
        revision: "d".repeat(32),
        basis: DraftBasis {
            project_hash: "a".repeat(64),
            source_hash: "b".repeat(64),
            context_version: 1,
            zhupi_hash: "c".repeat(64),
            translation_hash: None,
        },
        candidate: "{}\n".into(),
        candidate_hash: "ca3d163bab055381827226140568f3bef7eaac187cebd76878e0b63e9e442356".into(),
        previous: previous.clone(),
    };
    let binding = HumanSubmissionBinding {
        request_hash: human_binding_request_hash(&binding_request),
        request: binding_request,
    };
    let approval_request = HumanApprovalRequest {
        project: PROJECT.into(),
        block: BLOCK.into(),
        request_id: "approve-1".into(),
        actor: HumanActor::Local,
        submission_id: "bind-1".into(),
        binding: EventReference {
            index: 1,
            hash: "e".repeat(64),
        },
        previous,
        target: HumanApprovalTarget {
            format: "zh-json/1".into(),
            path: format!("translations/{PROJECT}/{BLOCK}/zh.json"),
            before: None,
            after: "f".repeat(64),
        },
    };
    let approval = HumanApproval {
        request_hash: human_approval_request_hash(&approval_request),
        request: approval_request,
        operation_id: "1".repeat(32),
    };
    let mut court = Court::replay(&founding_events(1)).unwrap();
    court
        .apply(&court.propose_human_submission_binding(binding).unwrap())
        .unwrap();
    let unapproved = court.clone();
    court
        .apply(&court.propose_human_translation_approved(approval).unwrap())
        .unwrap();
    let finalization = HumanFinalization {
        project: PROJECT.into(),
        block: BLOCK.into(),
        approval_request_id: "approve-1".into(),
        approval_operation_id: "1".repeat(32),
        approval_event: EventReference {
            index: 2,
            hash: "e".repeat(64),
        },
        submission_id: "bind-1".into(),
        candidate_hash: "c".repeat(64),
        source_hash: "b".repeat(64),
        context_version: 1,
        zhupi_hash: "d".repeat(64),
        target_format: "zh-json/1".into(),
        target_hash: "f".repeat(64),
    };
    let event = court
        .propose_human_translation_finalized(finalization.clone())
        .unwrap();
    court.apply(&event).unwrap();
    assert_eq!(
        court.translation_signoff(PROJECT, BLOCK),
        Some(&Signoff::HumanFinalized {
            translation_hash: "f".repeat(64),
            context_version: 1,
            zhupi_hash: "d".repeat(64),
            operation_id: "1".repeat(32),
        })
    );
    let rejected = |court: &Court, finalization: HumanFinalization| match court
        .propose_human_translation_finalized(finalization)
    {
        Err(GovernanceError::Translation(reason)) => reason,
        other => panic!("应为 Translation 错误，却是 {other:?}"),
    };
    // 只有送审绑定、没有准奏回执：定稿不能凭空引用批准。
    assert_eq!(
        rejected(&unapproved, finalization.clone()),
        "人工定稿须引用本块已入簿的准奏回执"
    );
    assert!(unapproved.translation_signoff(PROJECT, BLOCK).is_none());
    let mut foreign_request = finalization.clone();
    foreign_request.approval_request_id = "approve-9".into();
    assert_eq!(
        rejected(&court, foreign_request),
        "人工定稿须引用本块已入簿的准奏回执"
    );
    let mut wrong_submission = finalization.clone();
    wrong_submission.submission_id = "bind-9".into();
    assert_eq!(
        rejected(&court, wrong_submission),
        "人工定稿引用的准奏回执不符"
    );
    let mut wrong = finalization;
    wrong.approval_operation_id = "2".repeat(32);
    assert_eq!(rejected(&court, wrong), "人工定稿引用的准奏回执不符");
}
