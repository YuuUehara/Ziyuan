//! Approval in one managed transaction: helpers drive the public API exactly as the CLI does.

use super::*;
use ziyuan_app::translation::{
    TARGET_FORMAT_MARKED, TARGET_FORMAT_PLAIN, VersionState, human_approve_request_id,
    human_submit_request_id, read_approved_target,
};
use ziyuan_core::{HumanApproval, HumanSubmissionBinding};
use ziyuan_storage::{EventStore, WriteGuard};

fn founded(f: &Fixture) {
    if EventLog::new(&f.root).load().unwrap().is_empty() {
        drop(ziyuan_app::Session::found(EventLog::new(&f.root)).unwrap());
    }
}

fn guard(f: &Fixture) -> WriteGuard {
    let workspace = Workspace::open(&f.root).unwrap();
    let mut guard = workspace.lock(LockScope::Workspace).unwrap();
    guard.upgrade_write_protocol().unwrap();
    TextProjects::new(&f.root)
        .upgrade_project_protocol(&f.project.id, &guard)
        .unwrap();
    guard
}

fn plain_request(f: &Fixture) -> DraftSave {
    let mut request = f.marked_request();
    for paragraph in &mut request.paragraphs {
        paragraph.marks.clear();
    }
    request
}

#[test]
fn signed_off_srt_export_is_exact_and_refuses_overwrite_and_foreign_ids() {
    let f = Fixture::new();
    let revision = save(&f, plain_request(&f), "srt-final");
    submit(&f, &revision);
    approve(&f).unwrap();
    finalize(&f).unwrap();
    let cues=f.project.chapters[0].paragraphs.iter().enumerate().map(|(i,p)|serde_json::json!({"index":i+1,"start":format!("00:00:{:02},000",i*2),"end":format!("00:00:{:02},000",i*2+1),"text":p.text})).collect::<Vec<_>>();
    fs::write(
        f.root
            .join(".ziyuan/text-projects")
            .join(&f.project.id)
            .join("srt.json"),
        serde_json::to_vec(&cues).unwrap(),
    )
    .unwrap();
    assert_eq!(f.service().tm_build(&f.project.id).unwrap(), 3);
    let output = f.root.join("finished.srt");
    assert_eq!(f.service().export_srt(&f.project.id, &output).unwrap(), 3);
    let bytes = fs::read(&output).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("00:00:02,000 --> 00:00:03,000"));
    assert!(text.contains("船长莲"));
    assert!(f.service().export_srt(&f.project.id, &output).is_err());
    assert_eq!(fs::read(&output).unwrap(), bytes);
    let path = f.service().block_dir(&f.project.id, BLOCK).join("zh.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["paragraphs"][0]["id"] = serde_json::json!("foreign");
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(
        f.service()
            .export_srt(&f.project.id, &f.root.join("bad.srt"))
            .is_err()
    );
    assert!(!f.root.join("bad.srt").exists());
}

#[test]
fn finished_html_keeps_ruby_emphasis_dots_and_overlapping_styles_without_active_content() {
    let f = Fixture::new();
    let mut request = f.marked_request();
    request.paragraphs[0].marks.push(TargetMark {
        start: 3,
        end: 9,
        kind: TargetMarkKind::Strong {},
    });
    let revision = save(&f, request, "html-export");
    submit(&f, &revision);
    approve(&f).unwrap();
    finalize(&f).unwrap();
    let mut session = ziyuan_app::Session::open(EventLog::new(&f.root)).unwrap();
    let options = ziyuan_app::translation::ExportOptions {
        format: ziyuan_app::translation::ExportFormat::Html,
        ..Default::default()
    };
    let bundle = session
        .export_finished(&f.root, &f.project.id, &options)
        .unwrap();
    let text = String::from_utf8(bundle.files[0].bytes.clone()).unwrap();
    assert!(bundle.files[0].name.ends_with(".html"));
    assert!(text.contains("<ruby>"));
    assert!(text.contains("<strong>"));
    assert!(text.contains("text-emphasis"));
    assert!(!text.contains("<script"));
    assert!(
        f.service()
            .delivery_preflight(&f.project.id, &options)
            .unwrap()
            .export_ready
    );
}

fn save(f: &Fixture, mut request: DraftSave, id: &str) -> String {
    let view = f.service().human_draft(&f.project.id, BLOCK).unwrap();
    request.request_id = id.into();
    request.expected_revision = view.draft.map(|d| d.revision);
    request.basis = view.basis;
    f.service()
        .save_human_draft(&f.project.id, BLOCK, &request)
        .unwrap()
        .revision
}

fn prepare(f: &Fixture, revision: &str) -> HumanSubmissionBinding {
    founded(f);
    let id = human_submit_request_id(revision);
    f.service()
        .prepare_human_submission(&f.project.id, BLOCK, &id, &id, revision)
        .unwrap()
}

fn submit(f: &Fixture, revision: &str) -> HumanSubmissionBinding {
    let binding = prepare(f, revision);
    let guard = guard(f);
    assert!(f.service().publish_human_binding(&guard, &binding).unwrap());
    binding
}

/// Publish a binding the admission path would refuse, to reach the approval's own checks.
fn force_bind(f: &Fixture, binding: HumanSubmissionBinding) {
    let mut log = EventLog::new(&f.root);
    let history = log.load().unwrap();
    let court = ziyuan_governance::Court::replay(&history).unwrap();
    let event = court.propose_human_submission_binding(binding).unwrap();
    log.append_if_unchanged(&history, &[event]).unwrap();
}

fn reseal(binding: &mut HumanSubmissionBinding) {
    binding.request.candidate_hash =
        ziyuan_storage::content_sha256(binding.request.candidate.as_bytes());
    binding.request_hash = ziyuan_governance::human_binding_request_hash(&binding.request);
}

fn approve(f: &Fixture) -> Result<bool, TranslationError> {
    let mut guard = guard(f);
    f.service()
        .approve_human_submission(&mut guard, &f.project.id, BLOCK)
}

fn finalize(f: &Fixture) -> Result<bool, TranslationError> {
    let guard = guard(f);
    f.service()
        .finalize_human_translation(&guard, &f.project.id, BLOCK)
}

#[test]
fn full_backup_preserves_marked_drafts_approvals_and_export_gate_after_migration() {
    let f = Fixture::new();
    let revision = save(&f, f.marked_request(), "backup-marked");
    submit(&f, &revision);
    approve(&f).unwrap();
    finalize(&f).unwrap();
    let bundle = f.service().backup_workspace().unwrap();
    let destination = f.root.join("migrated");
    ziyuan_app::translation::restore_backup(&bundle.bytes, &destination).unwrap();
    let restored = Translations::new(&destination);
    assert_eq!(
        restored.human_draft(&f.project.id, BLOCK).unwrap().draft,
        f.service().human_draft(&f.project.id, BLOCK).unwrap().draft
    );
    let mut session = ziyuan_app::Session::open(EventLog::new(&destination)).unwrap();
    assert!(matches!(
        session
            .translation_status(&destination, &f.project.id)
            .unwrap()[0]
            .state,
        ziyuan_app::translation::BlockState::HumanFinalized { .. }
    ));
    assert!(
        session
            .export_finished(&destination, &f.project.id, &Default::default())
            .is_err(),
        "不支持的文学标记仍须拒绝导出，不能因迁机丢失标记而放行"
    );
}

#[test]
fn source_revision_keeps_approved_translation_but_invalidates_its_signoff() {
    let f = Fixture::new();
    let revision = save(&f, plain_request(&f), "source-revision");
    submit(&f, &revision);
    approve(&f).unwrap();
    finalize(&f).unwrap();
    let before = target(&f).unwrap();
    let original = f.project.chapters[0]
        .paragraphs
        .iter()
        .map(|p| p.text.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    let input = ziyuan_app::translation::SourceUpdate {
        chapter: Some("c0001".into()),
        name: "revision.txt".into(),
        text: original.replace("灯台", "港町"),
        package_base64: None,
    };
    let preview = f
        .service()
        .preview_source_update(&f.project.id, &input)
        .unwrap();
    f.service()
        .apply_source_update(&f.project.id, &input, &preview.fingerprint)
        .unwrap();
    assert_eq!(target(&f).unwrap(), before);
    let session = ziyuan_app::Session::open(EventLog::new(&f.root)).unwrap();
    assert!(matches!(
        session.translation_status(&f.root, &f.project.id).unwrap()[0].state,
        ziyuan_app::translation::BlockState::HumanStale { .. }
    ));
}

#[test]
fn delivery_preflight_separates_signoff_from_open_and_stale_issues() {
    let f = Fixture::new();
    let revision = save(&f, plain_request(&f), "delivery");
    submit(&f, &revision);
    approve(&f).unwrap();
    finalize(&f).unwrap();
    let report = f
        .service()
        .delivery_preflight(&f.project.id, &Default::default())
        .unwrap();
    assert!(report.export_ready, "{:?}", report.blockers);
    let list = f.service().issues(&f.project.id).unwrap();
    let input = ziyuan_app::translation::IssueInput {
        paragraph: "c0001-p0001".into(),
        related: vec!["c0001-p0002".into()],
        rule: "称呼".into(),
        body: "自编待查".into(),
    };
    f.service()
        .add_issue(&f.project.id, &input, &list.fingerprint)
        .unwrap();
    let report = f
        .service()
        .delivery_preflight(&f.project.id, &Default::default())
        .unwrap();
    assert!(report.export_ready);
    assert_eq!(report.open_issues, 1);
    assert!(!report.warnings.is_empty());
}

fn target(f: &Fixture) -> Option<Vec<u8>> {
    f.service().read_translation(&f.project.id, BLOCK).unwrap()
}

fn generation(f: &Fixture) -> u64 {
    Workspace::open(&f.root).unwrap().generation().unwrap()
}

/// Byte snapshot of everything an approval may touch.
fn evidence(f: &Fixture) -> Vec<Option<Vec<u8>>> {
    [
        f.root.join(".ziyuan/court.log"),
        f.root.join(".ziyuan/write.generation"),
        f.root.join(".ziyuan/recovery.json"),
        f.root
            .join("translations")
            .join(&f.project.id)
            .join(BLOCK)
            .join("zh.json"),
    ]
    .iter()
    .map(|path| fs::read(path).ok())
    .collect()
}

fn approval(f: &Fixture, binding: &HumanSubmissionBinding) -> HumanApproval {
    let session = ziyuan_app::Session::open(EventLog::new(&f.root)).unwrap();
    session
        .court()
        .human_approval(
            &f.project.id,
            BLOCK,
            &human_approve_request_id(&binding.request.request_id),
        )
        .unwrap()
        .clone()
}

#[test]
fn auto_snapshots_record_draft_approval_and_finalization() {
    let f = Fixture::new();
    let revision = save(&f, plain_request(&f), "save-snapshot");
    let versions = f
        .service()
        .list_translation_versions(&f.project.id, BLOCK)
        .unwrap();
    assert!(versions.iter().any(|v| v.state == VersionState::Draft));

    submit(&f, &revision);
    assert!(approve(&f).unwrap());
    assert!(finalize(&f).unwrap());

    let versions = f
        .service()
        .list_translation_versions(&f.project.id, BLOCK)
        .unwrap();
    assert!(versions.iter().any(|v| v.state == VersionState::Draft));
    assert!(versions.iter().any(|v| v.state == VersionState::Approved));
    assert!(versions.iter().any(|v| v.state == VersionState::Finalized));
    // 草稿与准奏译文相同：自动快照可逐段比较且没有差异。
    let draft = versions
        .iter()
        .find(|v| v.state == VersionState::Draft)
        .unwrap();
    let changes = f
        .service()
        .compare_version(&f.project.id, BLOCK, &draft.id, true)
        .unwrap();
    assert!(changes.is_empty(), "{changes:?}");
}

#[test]
fn approval_lands_plain_and_marked_targets_and_new_rounds_finalize_again() {
    let f = Fixture::new();
    // Round 1: plain text lands as the first format, byte-compatible with legacy zh.json.
    let revision = save(&f, plain_request(&f), "save-a");
    let binding = submit(&f, &revision);
    assert_eq!(binding.request.request_id, format!("submit-r{revision}"));
    let generation_before = generation(&f);
    assert!(approve(&f).unwrap());
    let bytes = target(&f).expect("approval writes zh.json");
    let expected = ReviewCandidate::from_binding(&binding)
        .unwrap()
        .approved_target()
        .unwrap();
    assert_eq!(bytes, expected.bytes().unwrap());
    assert_eq!(
        read_approved_target(&bytes, BLOCK).unwrap().format(),
        TARGET_FORMAT_PLAIN
    );
    assert_eq!(generation(&f), generation_before + 2);
    assert!(!f.root.join(".ziyuan/recovery.json").exists());
    let first = approval(&f, &binding);
    assert_eq!(first.request.target.before, None);
    assert_eq!(
        first.request.target.after,
        ziyuan_storage::content_sha256(&bytes)
    );
    let settled = evidence(&f);
    assert!(!approve(&f).unwrap(), "same round is idempotent");
    assert_eq!(evidence(&f), settled, "idempotent approval writes nothing");
    assert!(finalize(&f).unwrap());
    assert!(!finalize(&f).unwrap());

    // Round 2: a marked draft under a new revision replaces the target and finalizes anew.
    let revision = save(&f, f.marked_request(), "save-b");
    let binding = submit(&f, &revision);
    assert!(approve(&f).unwrap());
    let marked = target(&f).unwrap();
    assert_eq!(marked, binding.request.candidate.as_bytes());
    assert_eq!(
        read_approved_target(&marked, BLOCK).unwrap().format(),
        TARGET_FORMAT_MARKED
    );
    let second = approval(&f, &binding);
    assert_eq!(
        second.request.target.before,
        Some(ziyuan_storage::content_sha256(&bytes))
    );
    assert!(
        finalize(&f).unwrap(),
        "an earlier round's signoff gives way"
    );
    assert!(!finalize(&f).unwrap());

    // Round 3: same bytes again; zero targets, zh.json untouched, still a new approval.
    let revision = save(&f, f.marked_request(), "save-c");
    let binding = submit(&f, &revision);
    let generation_before = generation(&f);
    assert!(approve(&f).unwrap());
    assert_eq!(target(&f).unwrap(), marked);
    assert_eq!(generation(&f), generation_before + 2);
    let third = approval(&f, &binding);
    assert_eq!(
        third.request.target.before.as_deref(),
        Some(third.request.target.after.as_str())
    );
    assert!(finalize(&f).unwrap());
}

#[test]
fn unmarked_second_version_candidate_lands_as_the_first_format() {
    let f = Fixture::new();
    let revision = save(&f, plain_request(&f), "save-a");
    let plain = prepare(&f, &revision);
    let mut candidate = ReviewCandidate::from_binding(&plain).unwrap();
    candidate.schema_version = 2;
    let mut binding = plain.clone();
    binding.request.candidate = String::from_utf8(candidate.serialized().unwrap()).unwrap();
    reseal(&mut binding);
    assert_ne!(binding.request.candidate, plain.request.candidate);
    force_bind(&f, binding.clone());
    assert!(approve(&f).unwrap());
    let bytes = target(&f).unwrap();
    let legacy = ReviewCandidate::from_binding(&plain)
        .unwrap()
        .approved_target()
        .unwrap()
        .bytes()
        .unwrap();
    assert_eq!(bytes, legacy, "an unmarked v2 candidate keeps legacy bytes");
    assert_eq!(
        approval(&f, &binding).request.target.format,
        TARGET_FORMAT_PLAIN
    );
    assert!(finalize(&f).unwrap());
}

#[test]
fn approval_refuses_changed_disk_or_material_without_writing() {
    let f = Fixture::new();
    let revision = save(&f, plain_request(&f), "save-a");
    submit(&f, &revision);
    let dir = f.root.join("translations").join(&f.project.id).join(BLOCK);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("zh.json"), b"outside edit\n").unwrap();
    let before = evidence(&f);
    let error = approve(&f).unwrap_err().to_string();
    assert!(error.contains("已被改动"), "{error}");
    assert!(error.contains("ziyuan text human submit"), "{error}");
    assert_eq!(evidence(&f), before);
    fs::remove_file(dir.join("zh.json")).unwrap();

    f.service()
        .set_zhupi(&f.project.id, BLOCK, "c0001-p0001", "朱批")
        .unwrap();
    let before = evidence(&f);
    let error = approve(&f).unwrap_err().to_string();
    assert!(error.contains("朱批已变"), "{error}");
    assert_eq!(evidence(&f), before);
}

#[test]
fn approval_refuses_a_binding_whose_predecessor_was_replaced() {
    let f = Fixture::new();
    let revision = save(&f, plain_request(&f), "save-a");
    submit(&f, &revision);
    assert!(approve(&f).unwrap());
    // A binding that still names the old source after another approval landed.
    let revision = save(&f, f.marked_request(), "save-b");
    let mut binding = prepare(&f, &revision);
    assert_ne!(
        binding.request.previous,
        ziyuan_core::TranslationSource::None {}
    );
    binding.request.previous = ziyuan_core::TranslationSource::None {};
    reseal(&mut binding);
    force_bind(&f, binding);
    let before = evidence(&f);
    let error = approve(&f).unwrap_err().to_string();
    assert!(error.contains("当前来源已变"), "{error}");
    assert_eq!(evidence(&f), before);
}

#[test]
fn approval_refuses_an_unfinished_log_line_before_reserving() {
    let f = Fixture::new();
    let revision = save(&f, plain_request(&f), "save-a");
    submit(&f, &revision);
    let log = f.root.join(".ziyuan/court.log");
    let mut bytes = fs::read(&log).unwrap();
    bytes.extend_from_slice(b"v1\tCLOCK");
    fs::write(&log, &bytes).unwrap();
    let before = evidence(&f);
    assert!(approve(&f).is_err());
    assert_eq!(evidence(&f), before);
}
