use super::*;

#[test]
fn bound_literary_candidate_survives_lost_drafts_without_becoming_approved() {
    use ziyuan_core::{HumanActor, TranslationSource};
    let f = Fixture::new();
    let request = f.marked_request();
    let saved = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    let submission = f
        .service()
        .submit_human_draft(
            &f.project.id,
            BLOCK,
            &DraftSubmit {
                request_id: "literary-submission".into(),
                expected_revision: saved.revision,
            },
        )
        .unwrap();
    let binding = submission
        .prepare_binding(
            "bind-1".into(),
            HumanActor::Local,
            TranslationSource::None {},
        )
        .unwrap();
    let mut forged = submission.clone();
    forged.candidate_hash = "0".repeat(64);
    assert!(
        forged
            .prepare_binding(
                "bind-1".into(),
                HumanActor::Local,
                TranslationSource::None {}
            )
            .is_err()
    );
    assert_eq!(
        binding.request.candidate.as_bytes(),
        submission.candidate().unwrap().serialized().unwrap()
    );

    let session = ziyuan_app::Session::found(EventLog::new(&f.root)).unwrap();
    let workspace = Workspace::open(&f.root).unwrap();
    let mut guard = workspace.lock(LockScope::Workspace).unwrap();
    guard.upgrade_write_protocol().unwrap();
    TextProjects::new(&f.root)
        .upgrade_project_protocol(&f.project.id, &guard)
        .unwrap();
    drop(session);
    assert!(f.service().publish_human_binding(&guard, &binding).unwrap());
    drop(guard);
    fs::remove_file(f.path()).unwrap();
    let guard = workspace.lock(LockScope::Workspace).unwrap();
    let before = fs::read(f.root.join(".ziyuan/court.log")).unwrap();
    assert!(!f.service().publish_human_binding(&guard, &binding).unwrap());
    assert_eq!(fs::read(f.root.join(".ziyuan/court.log")).unwrap(), before);
    drop(guard);
    let reopened = ziyuan_app::Session::open(EventLog::new(&f.root)).unwrap();
    let frozen = reopened
        .court()
        .human_submission_binding(&f.project.id, BLOCK, "bind-1")
        .unwrap();
    assert_eq!(frozen, &binding);
    let candidate = ReviewCandidate::from_binding(frozen).unwrap();
    assert_eq!(
        candidate.paragraphs, request.paragraphs,
        "ruby, dots, bold and italic survive in their original order"
    );
    assert_eq!(
        candidate.serialized().unwrap(),
        binding.request.candidate.as_bytes()
    );
    assert!(
        reopened
            .court()
            .translation_signoff(&f.project.id, BLOCK)
            .is_none()
    );
    assert_eq!(
        reopened
            .court()
            .translation_tasks(&f.project.id, BLOCK)
            .count(),
        0
    );
    assert!(
        f.service()
            .read_translation(&f.project.id, BLOCK)
            .unwrap()
            .is_none()
    );
    assert_eq!(Workspace::open(&f.root).unwrap().generation().unwrap(), 0);
    assert!(!f.path().exists());

    let reseal = |b: &mut ziyuan_core::HumanSubmissionBinding| {
        b.request.candidate_hash = ziyuan_storage::content_sha256(b.request.candidate.as_bytes());
        b.request_hash = ziyuan_governance::human_binding_request_hash(&b.request);
    };
    for change in 0..4 {
        let mut invalid = binding.clone();
        match change {
            0 => {
                invalid.request.candidate.pop();
            } // Missing canonical final LF.
            1 => {
                invalid.request.candidate = invalid
                    .request
                    .candidate
                    .replace("\"schema_version\": 2", "\"schema_version\": 99")
            }
            2 => invalid.request.candidate = invalid.request.candidate.replace("ねがい", " "),
            _ => invalid.request.block = "c0002-b0001".into(),
        }
        reseal(&mut invalid); // Even self-consistent hashes cannot legalize bad material.
        assert!(ReviewCandidate::from_binding(&invalid).is_err());
    }
    let mut reading_changed = binding.clone();
    reading_changed.request.candidate = reading_changed
        .request
        .candidate
        .replace("ねがい", "つきふね");
    reseal(&mut reading_changed);
    assert_ne!(
        reading_changed.request.candidate_hash,
        binding.request.candidate_hash
    );
    assert_ne!(reading_changed.request_hash, binding.request_hash);
    assert!(ReviewCandidate::from_binding(&reading_changed).is_ok());
}

#[test]
fn material_writers_wait_for_admission_lock_and_refuse_interrupted_writes() {
    use std::{sync::mpsc, time::Duration};
    let f = Fixture::new();
    let t = f.service();
    t.set_zhupi(&f.project.id, BLOCK, "c0001-p0001", "原批")
        .unwrap();
    t.ensure_context_draft(&f.project.id).unwrap();
    let workspace = Workspace::open(&f.root).unwrap();
    let guard = workspace.lock(LockScope::Workspace).unwrap();
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let workers: Vec<_> = (0..3)
        .map(|op| {
            let root = f.root.clone();
            let project = f.project.id.clone();
            let started = started_tx.clone();
            let done = done_tx.clone();
            std::thread::spawn(move || {
                let t = Translations::new(root);
                started.send(()).unwrap();
                let result = match op {
                    0 => t.set_zhupi(&project, BLOCK, "c0001-p0002", "新批"),
                    1 => t.clear_zhupi(&project, BLOCK, "c0001-p0001"),
                    _ => t.approve_context(&project),
                };
                done.send(result).unwrap();
            })
        })
        .collect();
    for _ in 0..3 {
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    let blocked = done_rx.recv_timeout(Duration::from_millis(150));
    drop(guard);
    for worker in workers {
        worker.join().unwrap();
    }
    assert!(
        matches!(blocked, Err(mpsc::RecvTimeoutError::Timeout)),
        "material cannot change while admission holds the lock"
    );
    for _ in 0..3 {
        assert!(
            done_rx
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .is_ok()
        );
    }
    assert_eq!(t.zhupi_version(&f.project.id).unwrap(), 3);
    assert_eq!(t.context_version(&f.project.id).unwrap(), 1);
    let before = t.zhupi(&f.project.id, BLOCK).unwrap();
    let mut guard = workspace.lock(LockScope::Workspace).unwrap();
    guard.begin().unwrap();
    drop(guard);
    assert!(
        t.set_zhupi(&f.project.id, BLOCK, "c0001-p0002", "不该写入")
            .is_err()
    );
    assert!(t.clear_zhupi(&f.project.id, BLOCK, "c0001-p0002").is_err());
    assert!(
        t.approve_context(&f.project.id).is_err(),
        "even an identical snapshot must honor recovery blocking"
    );
    assert_eq!(t.zhupi(&f.project.id, BLOCK).unwrap(), before);
    assert_eq!(t.context_version(&f.project.id).unwrap(), 1);
    workspace
        .lock(LockScope::Workspace)
        .unwrap()
        .finish()
        .unwrap();
}

#[test]
fn project_barrier_preserves_marked_drafts_basis_and_frozen_submission_retries() {
    let f = Fixture::new();
    let request = f.marked_request();
    let receipt = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    let submit = DraftSubmit {
        request_id: "review-before-project-upgrade".into(),
        expected_revision: receipt.revision.clone(),
    };
    let submission = f
        .service()
        .submit_human_draft(&f.project.id, BLOCK, &submit)
        .unwrap();
    let bytes = fs::read(f.path()).unwrap();
    let view = f.service().human_draft(&f.project.id, BLOCK).unwrap();
    let workspace = Workspace::open(&f.root).unwrap();
    let mut guard = workspace.lock(LockScope::Workspace).unwrap();
    guard.upgrade_write_protocol().unwrap();
    f.service()
        .texts()
        .upgrade_project_protocol(&f.project.id, &guard)
        .unwrap();
    drop(guard);
    assert_eq!(f.service().human_draft(&f.project.id, BLOCK).unwrap(), view);
    assert_eq!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &request)
            .unwrap(),
        receipt
    );
    assert_eq!(
        f.service()
            .submit_human_draft(&f.project.id, BLOCK, &submit)
            .unwrap(),
        submission
    );
    assert_eq!(fs::read(f.path()).unwrap(), bytes);
    let mut next = request;
    next.request_id = "after-project-upgrade".into();
    next.expected_revision = Some(receipt.revision);
    next.paragraphs[0].marks[0].kind = TargetMarkKind::Ruby {
        reading: "新读音".into(),
    };
    f.service()
        .save_human_draft(&f.project.id, BLOCK, &next)
        .unwrap();
    assert_eq!(
        f.service()
            .human_draft(&f.project.id, BLOCK)
            .unwrap()
            .draft
            .unwrap()
            .paragraphs,
        next.paragraphs
    );
    assert_eq!(workspace.generation().unwrap(), 0);
    assert!(workspace.pending_record().unwrap().is_none());
    assert!(
        f.service()
            .read_translation(&f.project.id, BLOCK)
            .unwrap()
            .is_none()
    );
    assert!(!f.root.join(".ziyuan/court.log").exists());
}

#[test]
fn drafts_are_incomplete_private_and_retries_do_not_roll_back_newer_text() {
    let f = Fixture::new();
    let source_before = fs::read(
        f.root
            .join(".ziyuan/text-projects")
            .join(&f.project.id)
            .join("project.json"),
    )
    .unwrap();
    let request = f.request();
    let first = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    let loaded = f
        .service()
        .human_draft(&f.project.id, BLOCK)
        .unwrap()
        .draft
        .unwrap();
    assert_eq!(loaded.paragraphs, request.paragraphs);
    assert_eq!(loaded.revision, first.revision);
    // Saving a partial draft must not create an approved translation or a court.
    assert_eq!(
        f.service().read_translation(&f.project.id, BLOCK).unwrap(),
        None
    );
    assert!(!f.root.join(".ziyuan/court.log").exists());
    assert_eq!(Workspace::open(&f.root).unwrap().generation().unwrap(), 0);
    assert_eq!(
        fs::read(
            f.root
                .join(".ziyuan/text-projects")
                .join(&f.project.id)
                .join("project.json")
        )
        .unwrap(),
        source_before
    );

    let mut second = f.request();
    second.request_id = "save-18".into();
    second.paragraphs[0].text = "第二稿：女人望着灯塔。".into();
    let newer = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &second)
        .unwrap();
    let bytes = fs::read(f.path()).unwrap();
    assert_eq!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &request)
            .unwrap(),
        first
    );
    assert_eq!(
        fs::read(f.path()).unwrap(),
        bytes,
        "retry must not publish or roll back"
    );
    assert_eq!(
        f.service()
            .human_draft(&f.project.id, BLOCK)
            .unwrap()
            .draft
            .unwrap()
            .revision,
        newer.revision
    );
    let mut stale = request.clone();
    stale.request_id = "other-window".into();
    assert!(
        matches!(f.service().save_human_draft(&f.project.id, BLOCK, &stale), Err(TranslationError::DraftConflict { current: Some(r) }) if r == newer.revision)
    );
    let mut reused = request;
    reused.paragraphs[0].text = "same ID, other text".into();
    assert!(matches!(
        f.service().save_human_draft(&f.project.id, BLOCK, &reused),
        Err(TranslationError::DraftRequestConflict)
    ));
    assert_eq!(fs::read(f.path()).unwrap(), bytes);
    let output = f.service().block_dir(&f.project.id, BLOCK).join("zh.json");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    let existing = br#"{"schema_version":1,"block_id":"c0001-b0001","paragraphs":[]}"#;
    fs::write(&output, existing).unwrap();
    let mut empty = f.request();
    empty.request_id = "explicit-clear".into();
    empty.paragraphs.clear();
    f.service()
        .save_human_draft(&f.project.id, BLOCK, &empty)
        .unwrap();
    assert!(
        f.service()
            .human_draft(&f.project.id, BLOCK)
            .unwrap()
            .draft
            .unwrap()
            .paragraphs
            .is_empty()
    );
    assert_eq!(
        fs::read(output).unwrap(),
        existing,
        "drafts must not touch or copy disk translations"
    );
}

#[test]
fn concurrent_windows_have_one_winner_and_a_typed_conflict() {
    let f = Fixture::new();
    let request = f.request();
    let barrier = Arc::new(Barrier::new(2));
    let threads = (0..2)
        .map(|n| {
            let (root, project, barrier, mut request) = (
                f.root.clone(),
                f.project.id.clone(),
                barrier.clone(),
                request.clone(),
            );
            std::thread::spawn(move || {
                request.request_id = format!("window-{n}");
                request.paragraphs[0].text = format!("window {n}");
                barrier.wait();
                Translations::new(root).save_human_draft(&project, BLOCK, &request)
            })
        })
        .collect::<Vec<_>>();
    let results = threads
        .into_iter()
        .map(|t| t.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(TranslationError::DraftConflict { .. })))
            .count(),
        1
    );
    let winner = results.iter().position(|r| r.is_ok()).unwrap();
    assert_eq!(
        f.service()
            .human_draft(&f.project.id, BLOCK)
            .unwrap()
            .draft
            .unwrap()
            .paragraphs[0]
            .text,
        format!("window {winner}")
    );
}

#[test]
fn process_restart_preserves_marked_text_and_original_retry_receipt() {
    let f = Fixture::new();
    let request = f.marked_request();
    let receipt = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    fs::write(
        f.root.join("request.json"),
        serde_json::to_vec(&request).unwrap(),
    )
    .unwrap();
    fs::write(
        f.root.join("receipt.json"),
        serde_json::to_vec(&receipt).unwrap(),
    )
    .unwrap();
    let before = fs::read(f.path()).unwrap();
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
}

#[test]
fn rejects_bad_ids_and_bases_but_keeps_recoverable_text() {
    let f = Fixture::new();
    let request = f.request();
    for ids in [
        vec!["foreign"],
        vec!["c0001-p0001", "c0001-p0001"],
        vec!["c0001-p0002", "c0001-p0001"],
    ] {
        let mut invalid = request.clone();
        invalid.paragraphs = ids
            .into_iter()
            .map(|id| DraftParagraph {
                id: id.into(),
                text: "x".into(),
                marks: Vec::new(),
            })
            .collect();
        assert!(
            f.service()
                .save_human_draft(&f.project.id, BLOCK, &invalid)
                .is_err()
        );
        assert!(!f.path().exists());
    }
    assert!(
        f.service()
            .save_human_draft(&f.project.id, "../escape", &request)
            .is_err()
    );
    let receipt = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    let mut next = f.request();
    next.request_id = "changed-basis".into();
    f.service()
        .set_zhupi(&f.project.id, BLOCK, "c0001-p0001", "核对称谓")
        .unwrap();
    assert!(matches!(
        f.service().save_human_draft(&f.project.id, BLOCK, &next),
        Err(TranslationError::DraftBasisChanged)
    ));
    let view = f.service().human_draft(&f.project.id, BLOCK).unwrap();
    assert_ne!(view.basis, view.draft.as_ref().unwrap().basis);
    assert_eq!(view.draft.unwrap().paragraphs, request.paragraphs);
    // A previously successful request remains a receipt lookup, not a new stale write.
    assert_eq!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &request)
            .unwrap(),
        receipt
    );
}

#[test]
fn corrupt_future_and_failed_publications_never_reset_the_previous_draft() {
    let f = Fixture::new();
    let request = f.request();
    f.service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap();
    let good = fs::read(f.path()).unwrap();
    for (bytes, newer) in [
        (b"{broken".as_slice(), false),
        (
            b"{\"schema_version\":99,\"revision\":1,\"data\":{}}".as_slice(),
            true,
        ),
    ] {
        fs::write(f.path(), bytes).unwrap();
        let result = f.service().human_draft(&f.project.id, BLOCK);
        assert!(
            matches!(
                result,
                Err(TranslationError::Storage(JsonFileError::Newer { .. }))
            ) == newer
        );
        assert!(result.is_err());
        assert!(
            f.service()
                .save_human_draft(&f.project.id, BLOCK, &request)
                .is_err()
        );
        assert_eq!(fs::read(f.path()).unwrap(), bytes);
    }
    fs::write(f.path(), &good).unwrap();
    let mut changed: serde_json::Value = serde_json::from_slice(&good).unwrap();
    changed["data"]["draft"]["paragraphs"][0]["text"] = "unrecorded edit".into();
    fs::write(f.path(), serde_json::to_vec(&changed).unwrap()).unwrap();
    assert!(matches!(
        f.service().human_draft(&f.project.id, BLOCK),
        Err(TranslationError::Storage(JsonFileError::Corrupt(_)))
    ));
    fs::write(f.path(), &good).unwrap();
    let mut next = f.request();
    next.request_id = "at-byte-limit".into();
    next.paragraphs[0].text = "字".repeat(256 * 1024 / 3) + "x";
    let at_limit = f
        .service()
        .save_human_draft(&f.project.id, BLOCK, &next)
        .unwrap();
    let good = fs::read(f.path()).unwrap();
    next.expected_revision = Some(at_limit.revision);
    next.request_id = "too-large".into();
    next.paragraphs[0].text.push('y');
    assert!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &next)
            .is_err()
    );
    assert_eq!(fs::read(f.path()).unwrap(), good);
    // A real pending managed write blocks draft publication, without erasing text.
    let workspace = Workspace::open(&f.root).unwrap();
    let mut guard = workspace.lock(LockScope::Workspace).unwrap();
    guard.begin().unwrap();
    drop(guard);
    next.paragraphs[0].text = "short valid request".into();
    assert!(
        f.service()
            .save_human_draft(&f.project.id, BLOCK, &next)
            .is_err()
    );
    assert_eq!(fs::read(f.path()).unwrap(), good);
}
