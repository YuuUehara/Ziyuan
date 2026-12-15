use super::*;

#[test]
fn incomplete_marked_submissions_retain_drafts_and_do_not_publish() {
    let f = Fixture::new();
    let complete = f.marked_request();
    for n in 0..4 {
        let mut request = complete.clone();
        request.request_id = format!("unfinished-{n}");
        request.expected_revision = f
            .service()
            .human_draft(&f.project.id, BLOCK)
            .unwrap()
            .draft
            .map(|d| d.revision);
        match n {
            0 | 1 => {
                request.paragraphs[0].marks[0].kind = TargetMarkKind::Ruby {
                    reading: if n == 0 { "" } else { " \t　" }.into(),
                }
            }
            2 => {
                request.paragraphs.pop();
            }
            _ => request.paragraphs[2].text = "　 \t".into(),
        }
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
                        request_id: "never-published".into(),
                        expected_revision: receipt.revision,
                    }
                )
                .is_err()
        );
        let draft = f
            .service()
            .human_draft(&f.project.id, BLOCK)
            .unwrap()
            .draft
            .unwrap();
        assert_eq!(draft.paragraphs, request.paragraphs);
        if n < 2 {
            let incomplete = ReviewCandidate {
                schema_version: 2,
                block_id: BLOCK.into(),
                paragraphs: draft.paragraphs,
            };
            assert!(incomplete.serialized().is_err());
            assert!(incomplete.check_format(ReviewFormat::ReviewJson).is_err());
        }
        assert!(
            f.service()
                .human_submissions(&f.project.id, BLOCK)
                .unwrap()
                .is_empty()
        );
        assert_eq!(fs::read(f.path()).unwrap(), before);
    }
}

#[test]
fn mark_only_concurrent_edits_conflict_instead_of_overwriting_each_other() {
    let f = Fixture::new();
    let mut request = f.marked_request();
    let first = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    request.expected_revision = Some(first.revision);
    let barrier = Arc::new(Barrier::new(2));
    let requests: Vec<_> = (0..2)
        .map(|n| {
            let mut next = request.clone();
            next.request_id = format!("marks-window-{n}");
            if n == 0 {
                next.paragraphs[0].marks[0].kind = TargetMarkKind::Ruby {
                    reading: "つきぶね".into(),
                };
            } else {
                next.paragraphs[0].marks.remove(1);
            }
            next
        })
        .collect();
    let threads: Vec<_> = requests
        .iter()
        .cloned()
        .map(|next| {
            let root = f.root.clone();
            let project = f.project.id.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                Translations::new(root).save_human_draft(&project, BLOCK, &next)
            })
        })
        .collect();
    let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(TranslationError::DraftConflict { .. })))
            .count(),
        1
    );
    let winner = results.iter().position(|r| r.is_ok()).unwrap();
    assert_ne!(
        results[winner].as_ref().unwrap().content_hash,
        first.content_hash
    );
    assert_eq!(
        f.service()
            .human_draft(&f.project.id, BLOCK)
            .unwrap()
            .draft
            .unwrap()
            .paragraphs,
        requests[winner].paragraphs
    );
    let before = fs::read(f.path()).unwrap();
    assert!(matches!(
        f.service().save_human_draft(&f.project.id, BLOCK, &request),
        Err(TranslationError::DraftRequestConflict)
    ));
    assert_eq!(fs::read(f.path()).unwrap(), before);
}

#[test]
fn target_markup_rejects_bad_boundaries_overlaps_and_unknown_shapes_without_writing() {
    use serde_json::json;
    let f = Fixture::new();
    for (case, (text, marks, valid)) in [
        ("甲乙丙", json!([{"start":0,"end":3,"kind":{"type":"strong"}}, {"start":3,"end":9,"kind":{"type":"emphasis"}}]), true),
        ("e\u{301}", json!([{"start":0,"end":3,"kind":{"type":"emphasis_dots"}}]), true),
        ("👩‍👧", json!([{"start":0,"end":11,"kind":{"type":"ruby","reading":"おやこ"}}]), true),
        ("甲乙丙", json!([{"start":1,"end":3,"kind":{"type":"strong"}}]), false),
        ("甲乙丙", json!([{"start":3,"end":3,"kind":{"type":"strong"}}]), false),
        ("甲乙丙", json!([{"start":6,"end":3,"kind":{"type":"strong"}}]), false),
        ("甲乙丙", json!([{"start":0,"end":99,"kind":{"type":"strong"}}]), false),
        ("e\u{301}", json!([{"start":0,"end":1,"kind":{"type":"strong"}}]), false),
        ("👩‍👧", json!([{"start":0,"end":4,"kind":{"type":"strong"}}]), false),
        ("甲\n乙", json!([{"start":0,"end":7,"kind":{"type":"strong"}}]), false),
        ("甲乙丙", json!([{"start":0,"end":3,"kind":{"type":"ruby","reading":"か\nな"}}]), false),
        ("甲乙丙", json!([{"start":0,"end":6,"kind":{"type":"strong"}}, {"start":3,"end":9,"kind":{"type":"emphasis"}}]), false),
        ("甲乙丙", json!([{"start":0,"end":9,"kind":{"type":"ruby","reading":"甲乙丙"}}, {"start":3,"end":6,"kind":{"type":"emphasis_dots"}}]), false),
        ("甲乙丙", json!([{"start":0,"end":3,"kind":{"type":"ruby","reading":"a"}}, {"start":0,"end":3,"kind":{"type":"strong"}}, {"start":0,"end":3,"kind":{"type":"ruby","reading":"b"}}]), false),
        ("甲乙丙", json!([{"start":0,"end":3,"kind":{"type":"underline"}}]), false),
        ("甲乙丙", json!([{"start":0,"end":3,"kind":{"type":"strong","reading":"unexpected"}}]), false),
        ("甲乙丙", json!([{"start":0,"end":3,"byte_start":25,"kind":{"type":"strong"}}]), false),
        ("甲乙丙", json!([{"start":0,"end":3,"kind":{"type":"ruby","reading":"a","children":[]}}]), false),
    ].into_iter().enumerate() {
        let before = fs::read(f.path()).ok();
        let mut input = serde_json::to_value(f.request()).unwrap();
        input["request_id"] = format!("case-{case}").into();
        input["paragraphs"][0]["text"] = text.into();
        input["paragraphs"][0]["marks"] = marks;
        let result = serde_json::from_value::<DraftSave>(input).map_err(|e| e.to_string())
            .and_then(|r| f.service().save_human_draft(&f.project.id, BLOCK, &r).map_err(|e| e.to_string()));
        assert_eq!(result.is_ok(), valid, "case={case}, text={text:?}: {result:?}");
        if !valid { assert_eq!(fs::read(f.path()).ok(), before); }
    }
}

#[test]
fn markup_limits_include_readings_and_all_paragraph_marks_and_pending_writes() {
    let f = Fixture::new();
    let mut request = f.marked_request();
    // 12 + 9 + 9 bytes of base text; reading alone is below the bound on both sides.
    request.paragraphs[0].marks[0].kind = TargetMarkKind::Ruby {
        reading: "x".repeat(256 * 1024 - 30),
    };
    let first = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    let before = fs::read(f.path()).unwrap();
    request.expected_revision = Some(first.revision);
    request.request_id = "reading-over-limit".into();
    if let TargetMarkKind::Ruby { reading } = &mut request.paragraphs[0].marks[0].kind {
        reading.push('字');
    }
    assert!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &request)
            .is_err()
    );
    assert_eq!(fs::read(f.path()).unwrap(), before);
    request.request_id = "nodes-at-limit".into();
    request.paragraphs[0].text = "x".repeat(2048);
    request.paragraphs[1].text = "y".repeat(2049);
    for paragraph in &mut request.paragraphs[..2] {
        paragraph.marks = (0..2048)
            .map(|start| TargetMark {
                start,
                end: start + 1,
                kind: TargetMarkKind::EmphasisDots {},
            })
            .collect();
    }
    let at_limit = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    let before = fs::read(f.path()).unwrap();
    request.expected_revision = Some(at_limit.revision);
    request.request_id = "nodes-over-limit".into();
    request.paragraphs[1].marks.push(TargetMark {
        start: 2048,
        end: 2049,
        kind: TargetMarkKind::Strong {},
    });
    assert!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &request)
            .is_err()
    );
    assert_eq!(fs::read(f.path()).unwrap(), before);
    request.paragraphs[1].marks.pop();
    let workspace = Workspace::open(&f.root).unwrap();
    let mut guard = workspace.lock(LockScope::Workspace).unwrap();
    guard.begin().unwrap();
    drop(guard);
    assert!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &request)
            .is_err()
    );
    assert_eq!(fs::read(f.path()).unwrap(), before);
}

#[cfg(unix)]
#[test]
fn static_symlinks_do_not_redirect_draft_writes() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let request = f.request();
    let sentinel = f.root.join("sentinel");
    fs::write(&sentinel, "untouched").unwrap();
    for path in [
        f.path(),
        f.path().with_file_name(format!("{BLOCK}.json.lock")),
    ] {
        symlink(&sentinel, &path).unwrap();
        assert!(
            f.service()
                .save_human_draft(&f.project.id, BLOCK, &request)
                .is_err()
        );
        assert_eq!(fs::read_to_string(&sentinel).unwrap(), "untouched");
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn approved_targets_keep_plain_bytes_and_refuse_unknown_formats() {
    use ziyuan_app::text_project::{BlockParagraph, PromptBlock};
    use ziyuan_app::translation::{
        ApprovedTarget, DraftParagraph, ReviewCandidate, TARGET_FORMAT_MARKED, TARGET_FORMAT_PLAIN,
        TargetMark, TargetMarkKind, read_approved_target,
    };
    let block = "c0001-b0001";
    let plain = ReviewCandidate {
        schema_version: 1,
        block_id: block.into(),
        paragraphs: vec![DraftParagraph {
            id: "p1".into(),
            text: "夜".into(),
            marks: Vec::new(),
        }],
    };
    let target = plain.approved_target().unwrap();
    assert_eq!(target.format(), TARGET_FORMAT_PLAIN);
    let legacy = PromptBlock {
        schema_version: 1,
        block_id: block.into(),
        paragraphs: vec![BlockParagraph {
            id: "p1".into(),
            text: "夜".into(),
            inlines: Vec::new(),
        }],
    }
    .serialized()
    .unwrap();
    let bytes = target.bytes().unwrap();
    assert_eq!(bytes, legacy, "plain targets must keep old zh.json bytes");
    assert_eq!(read_approved_target(&bytes, block).unwrap(), target);
    assert!(read_approved_target(&bytes, "c0002-b0001").is_err());

    let marked = ReviewCandidate {
        schema_version: 2,
        block_id: block.into(),
        paragraphs: vec![DraftParagraph {
            id: "p1".into(),
            text: "夜が明ける".into(),
            marks: vec![TargetMark {
                start: 0,
                end: 3,
                kind: TargetMarkKind::Ruby {
                    reading: "よ".into(),
                },
            }],
        }],
    };
    let target = marked.approved_target().unwrap();
    assert_eq!(target.format(), TARGET_FORMAT_MARKED);
    let bytes = target.bytes().unwrap();
    assert_eq!(bytes, marked.serialized().unwrap());
    match read_approved_target(&bytes, block).unwrap() {
        ApprovedTarget::Marked(read) => assert_eq!(read, marked),
        ApprovedTarget::Plain(_) => panic!("marked target must not be downgraded"),
    }

    let mixed = serde_json::json!({
        "schema_version": 1,
        "block_id": block,
        "paragraphs": [{"id": "p1", "text": "夜", "marks": []}],
    })
    .to_string();
    assert!(
        read_approved_target(mixed.as_bytes(), block).is_err(),
        "v1 must not carry marks, even empty ones"
    );

    let empty = serde_json::json!({
        "schema_version": 2,
        "block_id": block,
        "paragraphs": [{"id": "p1", "text": "夜"}],
    })
    .to_string();
    assert!(
        read_approved_target(empty.as_bytes(), block).is_err(),
        "v2 without marks is not a canonical target"
    );

    let future = serde_json::json!({
        "schema_version": 3,
        "block_id": block,
        "paragraphs": [],
    })
    .to_string();
    let error = read_approved_target(future.as_bytes(), block)
        .unwrap_err()
        .to_string();
    assert!(error.contains("第 3 版"), "{error}");

    let unknown = serde_json::json!({
        "schema_version": 2,
        "block_id": block,
        "paragraphs": [{"id": "p1", "text": "夜", "marks": [], "extra": 1}],
    })
    .to_string();
    assert!(read_approved_target(unknown.as_bytes(), block).is_err());
}

#[test]
fn markdown_capability_reports_only_losslessly_expressible_marks() {
    use ziyuan_app::translation::{
        DraftParagraph, ReviewCandidate, ReviewFormat, TargetMark, TargetMarkKind,
    };
    let block = "c0001-b0001";
    let ruby = ReviewCandidate {
        schema_version: 2,
        block_id: block.into(),
        paragraphs: vec![DraftParagraph {
            id: "p1".into(),
            text: "夜が明ける".into(),
            marks: vec![TargetMark {
                start: 0,
                end: 3,
                kind: TargetMarkKind::Ruby {
                    reading: "よ".into(),
                },
            }],
        }],
    };
    assert!(
        ruby.check_format(ReviewFormat::MarkdownHtml)
            .unwrap()
            .lossless
    );
    assert!(!ruby.check_format(ReviewFormat::PlainText).unwrap().lossless);
    assert!(
        ruby.check_format(ReviewFormat::ReviewJson)
            .unwrap()
            .lossless
    );

    let dotted = ReviewCandidate {
        schema_version: 2,
        block_id: block.into(),
        paragraphs: vec![DraftParagraph {
            id: "p1".into(),
            text: "夜".into(),
            marks: vec![TargetMark {
                start: 0,
                end: 3,
                kind: TargetMarkKind::EmphasisDots {},
            }],
        }],
    };
    let check = dotted.check_format(ReviewFormat::MarkdownHtml).unwrap();
    assert!(!check.lossless);
    assert_eq!(check.unsupported_marks.len(), 1);

    let stacked = ReviewCandidate {
        schema_version: 2,
        block_id: block.into(),
        paragraphs: vec![DraftParagraph {
            id: "p1".into(),
            text: "夜".into(),
            marks: vec![
                TargetMark {
                    start: 0,
                    end: 3,
                    kind: TargetMarkKind::Ruby {
                        reading: "よ".into(),
                    },
                },
                TargetMark {
                    start: 0,
                    end: 3,
                    kind: TargetMarkKind::Strong {},
                },
            ],
        }],
    };
    assert!(
        !stacked
            .check_format(ReviewFormat::MarkdownHtml)
            .unwrap()
            .lossless
    );
}
