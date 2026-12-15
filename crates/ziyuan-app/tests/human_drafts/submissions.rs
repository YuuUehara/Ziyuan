use super::*;

#[test]
fn submissions_survive_new_drafts_and_restart_without_becoming_approved() {
    for marked in [false, true] {
        let f = Fixture::new();
        let _session = ziyuan_app::Session::found(ziyuan_storage::EventLog::new(&f.root)).unwrap();
        let events_before = fs::read(f.root.join(".ziyuan/court.log")).unwrap();
        let mut request = f.request();
        request.paragraphs[1].text = "船长莲说：今晚不出海。".into();
        request.paragraphs.push(DraftParagraph {
            id: "c0001-p0003".into(),
            text: "药师莲和船长并非同一人。".into(),
            marks: Vec::new(),
        });
        if marked {
            request = f.marked_request();
        }
        let receipt = f
            .service()
            .save_human_draft(&f.project.id, BLOCK, &request)
            .unwrap();
        let submit = DraftSubmit {
            request_id: "review-3".into(),
            expected_revision: receipt.revision,
        };
        let submission = f
            .service()
            .submit_human_draft(&f.project.id, BLOCK, &submit)
            .unwrap();
        assert_eq!(submission.draft.paragraphs, request.paragraphs);
        let candidate = submission.candidate().unwrap().serialized().unwrap();
        assert_eq!(
            TextProjects::new(&f.root)
                .check(&f.project.id, BLOCK, &candidate)
                .unwrap()
                .valid,
            !marked,
            "marked v2 must remain outside the legacy model candidate protocol"
        );
        let hash: String = ring::digest::digest(&ring::digest::SHA256, &candidate)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(submission.candidate_hash, hash);
        let mut next = f.request();
        next.request_id = "after-submit".into();
        next.paragraphs[0].text = "仍在修改中的下一稿".into();
        let next_receipt = f
            .service()
            .save_human_draft(&f.project.id, BLOCK, &next)
            .unwrap();
        // Historical retry is a receipt lookup, even after material changes.
        f.service()
            .set_zhupi(&f.project.id, BLOCK, "c0001-p0001", "待复核称谓")
            .unwrap();
        let before = fs::read(f.path()).unwrap();
        assert_eq!(
            f.service()
                .submit_human_draft(&f.project.id, BLOCK, &submit)
                .unwrap(),
            submission
        );
        assert!(matches!(
            f.service().submit_human_draft(
                &f.project.id,
                BLOCK,
                &DraftSubmit {
                    expected_revision: next_receipt.revision.clone(),
                    ..submit.clone()
                }
            ),
            Err(TranslationError::DraftRequestConflict)
        ));
        for (name, bytes) in [
            ("request.json", serde_json::to_vec(&next).unwrap()),
            ("receipt.json", serde_json::to_vec(&next_receipt).unwrap()),
            ("submission.json", serde_json::to_vec(&submission).unwrap()),
        ] {
            fs::write(f.root.join(name), bytes).unwrap();
        }
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "draft_process_worker", "--nocapture"])
            .env("ZIYUAN_DRAFT_TEST_ROOT", &f.root)
            .env("ZIYUAN_DRAFT_TEST_PROJECT", &f.project.id)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(fs::read(f.path()).unwrap(), before);
        assert_eq!(Workspace::open(&f.root).unwrap().generation().unwrap(), 0);
        assert!(
            f.service()
                .read_translation(&f.project.id, BLOCK)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            fs::read(f.root.join(".ziyuan/court.log")).unwrap(),
            events_before
        );
    }
}

#[test]
fn incomplete_stale_and_conflicting_submissions_do_not_publish() {
    let f = Fixture::new();
    let mut request = f.request();
    assert!(
        f.service()
            .submit_human_draft(
                &f.project.id,
                BLOCK,
                &DraftSubmit {
                    request_id: "no-draft".into(),
                    expected_revision: "missing".into(),
                }
            )
            .is_err()
    );
    // Missing paragraph and complete-but-whitespace must both fail the existing gate.
    for paragraphs in [
        vec![request.paragraphs[0].clone()],
        vec![
            request.paragraphs[0].clone(),
            DraftParagraph {
                id: "c0001-p0002".into(),
                text: " \n\t".into(),
                marks: Vec::new(),
            },
            DraftParagraph {
                id: "c0001-p0003".into(),
                text: "药师是另一人".into(),
                marks: Vec::new(),
            },
        ],
    ] {
        request.paragraphs = paragraphs;
        request.request_id.push('x');
        let receipt = f
            .service()
            .save_human_draft(&f.project.id, BLOCK, &request)
            .unwrap();
        let before = fs::read(f.path()).unwrap();
        assert!(
            f.service()
                .submit_human_draft(
                    &f.project.id,
                    BLOCK,
                    &DraftSubmit {
                        request_id: "incomplete".into(),
                        expected_revision: receipt.revision.clone(),
                    }
                )
                .is_err()
        );
        assert!(
            f.service()
                .human_submissions(&f.project.id, BLOCK)
                .unwrap()
                .is_empty()
        );
        assert_eq!(fs::read(f.path()).unwrap(), before);
        request.expected_revision = Some(receipt.revision);
    }
    request.request_id = "complete".into();
    request.paragraphs[1].text = "船长说不出海".into();
    let receipt = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    let before = fs::read(f.path()).unwrap();
    assert!(matches!(
        f.service().submit_human_draft(
            &f.project.id,
            BLOCK,
            &DraftSubmit {
                request_id: "old-window".into(),
                expected_revision: request.expected_revision.unwrap(),
            }
        ),
        Err(TranslationError::DraftConflict { .. })
    ));
    f.service()
        .set_zhupi(&f.project.id, BLOCK, "c0001-p0001", "材料变化")
        .unwrap();
    let submit = DraftSubmit {
        request_id: "stale".into(),
        expected_revision: receipt.revision,
    };
    assert!(matches!(
        f.service()
            .submit_human_draft(&f.project.id, BLOCK, &submit),
        Err(TranslationError::DraftBasisChanged)
    ));
    let workspace = Workspace::open(&f.root).unwrap();
    let mut guard = workspace.lock(LockScope::Workspace).unwrap();
    guard.begin().unwrap();
    drop(guard);
    assert!(
        f.service()
            .submit_human_draft(&f.project.id, BLOCK, &submit)
            .is_err()
    );
    assert_eq!(fs::read(f.path()).unwrap(), before);
}

#[test]
fn legacy_read_is_non_mutating_and_new_format_blocks_old_readers_and_corrupt_snapshots() {
    let f = Fixture::new();
    let mut request = f.request();
    request.paragraphs[1].text = "船长莲拒绝出航".into();
    request.paragraphs.push(DraftParagraph {
        id: "c0001-p0003".into(),
        text: "药师莲是另一个人".into(),
        marks: Vec::new(),
    });
    let receipt = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    // Exact legacy shapes: empty marks must not alter old receipt hashes.
    let mut legacy: serde_json::Value =
        serde_json::from_slice(&fs::read(f.path()).unwrap()).unwrap();
    for schema in [1, 2, 3] {
        legacy["schema_version"] = schema.into();
        if schema == 1 {
            legacy["data"]
                .as_object_mut()
                .unwrap()
                .remove("submissions");
        } else {
            legacy["data"]["submissions"] = serde_json::json!({});
        }
        let original = serde_json::to_vec(&legacy).unwrap();
        fs::write(f.path(), &original).unwrap();
        assert!(
            f.service()
                .human_submissions(&f.project.id, BLOCK)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            f.service()
                .save_human_draft(&f.project.id, BLOCK, &request)
                .unwrap(),
            receipt
        );
        assert_eq!(fs::read(f.path()).unwrap(), original);
    }
    let submit = DraftSubmit {
        request_id: "first-v2".into(),
        expected_revision: receipt.revision,
    };
    let submission = f
        .service()
        .submit_human_draft(&f.project.id, BLOCK, &submit)
        .unwrap();
    let good = fs::read(f.path()).unwrap();
    for supported in [1, 2, 3] {
        let old_reader = ziyuan_storage::JsonFile::<serde_json::Value>::new(
            f.path(),
            supported,
            8 * 1024 * 1024,
        );
        assert!(matches!(
            old_reader.load(),
            Err(JsonFileError::Newer { found: 4, .. })
        ));
        let result = old_reader
            .update::<(), JsonFileError>(|_| panic!("old writer must never reach publication"));
        assert!(matches!(result, Err(JsonFileError::Newer { .. })));
    }
    assert_eq!(fs::read(f.path()).unwrap(), good);
    let mut corrupt: serde_json::Value = serde_json::from_slice(&good).unwrap();
    corrupt["data"]["submissions"]["first-v2"]["draft"]["paragraphs"][0]["text"] =
        "undocumented change".into();
    let corrupt = serde_json::to_vec(&corrupt).unwrap();
    fs::write(f.path(), &corrupt).unwrap();
    assert!(matches!(
        f.service().human_submissions(&f.project.id, BLOCK),
        Err(TranslationError::Storage(JsonFileError::Corrupt(_)))
    ));
    assert!(
        f.service()
            .submit_human_draft(&f.project.id, BLOCK, &submit)
            .is_err()
    );
    assert!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &request)
            .is_err()
    );
    assert_eq!(fs::read(f.path()).unwrap(), corrupt);
    fs::write(f.path(), &good).unwrap();
    // Failed oversized publication retains both snapshot and original retry receipt.
    request = f.request();
    request.request_id = "large-complete".into();
    request.paragraphs = submission.draft.paragraphs.clone();
    request.paragraphs[0].text = "x"
        .repeat(256 * 1024 - request.paragraphs[1].text.len() - request.paragraphs[2].text.len());
    let large = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    let mut failures = 0;
    for n in 0..40 {
        let before = fs::read(f.path()).unwrap();
        match f.service().submit_human_draft(
            &f.project.id,
            BLOCK,
            &DraftSubmit {
                request_id: format!("large-{n}"),
                expected_revision: large.revision.clone(),
            },
        ) {
            Ok(_) => {}
            Err(TranslationError::Storage(JsonFileError::TooLarge { .. })) => {
                assert_eq!(fs::read(f.path()).unwrap(), before);
                failures += 1;
                break;
            }
            other => panic!("unexpected submit result: {other:?}"),
        }
    }
    assert_eq!(failures, 1);
    assert_eq!(
        f.service()
            .submit_human_draft(&f.project.id, BLOCK, &submit)
            .unwrap(),
        submission
    );
}

#[test]
fn marked_submissions_are_lossless_and_old_plain_submissions_remain_immutable() {
    let f = Fixture::new();
    let mut marked = f.marked_request();
    let mut plain = marked.clone();
    plain.request_id = "plain-before-markup".into();
    plain.paragraphs[0].marks.clear();
    let first = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &plain)
        .unwrap();
    let submit = DraftSubmit {
        request_id: "plain-review".into(),
        expected_revision: first.revision.clone(),
    };
    let snapshot = f
        .service()
        .submit_human_draft(&f.project.id, BLOCK, &submit)
        .unwrap();
    // Independently fixed legacy bytes, not a second call to the new serializer.
    let legacy = r#"{
  "schema_version": 1,
  "block_id": "c0001-b0001",
  "paragraphs": [
    {
      "id": "c0001-p0001",
      "text": "甲月舟乙"
    },
    {
      "id": "c0001-p0002",
      "text": "船长莲"
    },
    {
      "id": "c0001-p0003",
      "text": "药师莲"
    }
  ]
}
"#;
    assert_eq!(
        snapshot.candidate().unwrap().serialized().unwrap(),
        legacy.as_bytes()
    );
    marked.expected_revision = Some(first.revision);
    let receipt = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &marked)
        .unwrap();
    assert_ne!(receipt.content_hash, first.content_hash);
    let draft = f
        .service()
        .human_draft(&f.project.id, BLOCK)
        .unwrap()
        .draft
        .unwrap();
    assert_eq!(draft.paragraphs, marked.paragraphs);
    assert_eq!(&draft.paragraphs[0].text[3..9], "月舟");
    let rich = f
        .service()
        .submit_human_draft(
            &f.project.id,
            BLOCK,
            &DraftSubmit {
                request_id: "rich-review".into(),
                expected_revision: receipt.revision.clone(),
            },
        )
        .unwrap();
    let candidate = rich.candidate().unwrap();
    assert_eq!(candidate.schema_version, 2);
    assert_eq!(candidate.paragraphs, marked.paragraphs);
    let bytes = candidate.serialized().unwrap();
    assert_eq!(bytes.last(), Some(&b'\n'));
    assert_eq!(
        serde_json::from_slice::<ReviewCandidate>(&bytes).unwrap(),
        candidate
    );
    assert_ne!(rich.candidate_hash, snapshot.candidate_hash);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["paragraphs"][0]["marks"],
        serde_json::json!([
            {"start":3,"end":9,"kind":{"type":"ruby","reading":"ねがい"}},
            {"start":3,"end":9,"kind":{"type":"emphasis_dots"}},
            {"start":9,"end":12,"kind":{"type":"emphasis"}},
            {"start":0,"end":3,"kind":{"type":"strong"}}
        ])
    );
    let before = fs::read(f.path()).unwrap();
    assert_eq!(
        f.service()
            .submit_human_draft(&f.project.id, BLOCK, &submit)
            .unwrap(),
        snapshot
    );
    assert_eq!(
        f.service().human_submissions(&f.project.id, BLOCK).unwrap(),
        vec![snapshot, rich.clone()]
    );
    let mut changed = marked.clone();
    changed.paragraphs[0].marks[0].kind = TargetMarkKind::Ruby {
        reading: "別の意味".into(),
    };
    assert!(matches!(
        f.service().save_human_draft(&f.project.id, BLOCK, &changed),
        Err(TranslationError::DraftRequestConflict)
    ));
    assert_eq!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &marked)
            .unwrap(),
        receipt
    );
    assert_eq!(fs::read(f.path()).unwrap(), before);
    // Only ruby changes; base text and other marks are identical.
    changed.request_id = "changed-reading".into();
    changed.expected_revision = Some(receipt.revision);
    let updated = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &changed)
        .unwrap();
    let new_rich = f
        .service()
        .submit_human_draft(
            &f.project.id,
            BLOCK,
            &DraftSubmit {
                request_id: "changed-review".into(),
                expected_revision: updated.revision,
            },
        )
        .unwrap();
    assert_ne!(new_rich.candidate_hash, rich.candidate_hash);
    assert_eq!(
        f.service()
            .submit_human_draft(
                &f.project.id,
                BLOCK,
                &DraftSubmit {
                    request_id: rich.request_id.clone(),
                    expected_revision: rich.draft.revision.clone(),
                }
            )
            .unwrap(),
        rich
    );
    assert!(
        f.service()
            .read_translation(&f.project.id, BLOCK)
            .unwrap()
            .is_none()
    );
    assert_eq!(Workspace::open(&f.root).unwrap().generation().unwrap(), 0);
}

#[test]
fn marked_candidate_format_checks_are_explicit_and_refuse_invalid_material() {
    let f = Fixture::new();
    let mut request = f.marked_request();
    // Literal HTML and delimiters remain data in both base and literary reading.
    request.paragraphs[1].text = "<script>unsafe()</script>｜字《音》".into();
    request.paragraphs[1].marks = vec![TargetMark {
        start: 0,
        end: 8,
        kind: TargetMarkKind::Ruby {
            reading: " <&《》> ".into(),
        },
    }];
    let receipt = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    let submission = f
        .service()
        .submit_human_draft(
            &f.project.id,
            BLOCK,
            &DraftSubmit {
                request_id: "formats".into(),
                expected_revision: receipt.revision,
            },
        )
        .unwrap();
    let candidate = submission.candidate().unwrap();
    let before = fs::read(f.path()).unwrap();
    let supported = candidate.check_format(ReviewFormat::ReviewJson).unwrap();
    assert!(supported.lossless);
    assert!(supported.unsupported_marks.is_empty());
    for format in [ReviewFormat::LegacyPromptJson, ReviewFormat::PlainText] {
        let report = candidate.check_format(format).unwrap();
        assert!(!report.lossless);
        let locations: Vec<_> = report
            .unsupported_marks
            .iter()
            .map(|m| (m.paragraph_id.as_str(), m.mark_index))
            .collect();
        assert_eq!(
            locations,
            vec![
                ("c0001-p0001", 0),
                ("c0001-p0001", 1),
                ("c0001-p0001", 2),
                ("c0001-p0001", 3),
                ("c0001-p0002", 0),
            ]
        );
    }
    let decoded: ReviewCandidate =
        serde_json::from_slice(&candidate.serialized().unwrap()).unwrap();
    assert_eq!(decoded.paragraphs, request.paragraphs);
    let mut plain = candidate.clone();
    for p in &mut plain.paragraphs {
        p.marks.clear();
    }
    plain.schema_version = 1;
    for format in [
        ReviewFormat::ReviewJson,
        ReviewFormat::LegacyPromptJson,
        ReviewFormat::PlainText,
    ] {
        assert!(plain.check_format(format).unwrap().lossless);
    }
    for version in [0, 1, 3, u32::MAX] {
        let mut invalid = candidate.clone();
        invalid.schema_version = version;
        assert!(invalid.serialized().is_err());
        assert!(invalid.check_format(ReviewFormat::ReviewJson).is_err());
    }
    let mut invalid = candidate.clone();
    invalid.paragraphs[0].marks[0].start = 4; // Splits 月 in UTF-8.
    assert!(invalid.serialized().is_err());
    assert!(invalid.check_format(ReviewFormat::ReviewJson).is_err());
    let mut unknown = serde_json::to_value(&candidate).unwrap();
    unknown["paragraphs"][0]["marks"][0]["kind"]["position"] = "above".into();
    assert!(serde_json::from_value::<ReviewCandidate>(unknown).is_err());
    assert_eq!(fs::read(f.path()).unwrap(), before);
    // A corrupted candidate digest cannot be hidden by intact draft receipts.
    let mut corrupt: serde_json::Value = serde_json::from_slice(&before).unwrap();
    corrupt["data"]["submissions"]["formats"]["candidate_hash"] = "0".repeat(64).into();
    let corrupt = serde_json::to_vec(&corrupt).unwrap();
    fs::write(f.path(), &corrupt).unwrap();
    assert!(matches!(
        f.service().human_submissions(&f.project.id, BLOCK),
        Err(TranslationError::Storage(JsonFileError::Corrupt(_)))
    ));
    assert!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &request)
            .is_err()
    );
    assert_eq!(fs::read(f.path()).unwrap(), corrupt);
}
