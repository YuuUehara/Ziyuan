//! Public draft behavior, with actual files and an independently launched reader/writer.
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    },
};
use ziyuan_app::{
    text_project::{NewProject, Project, Provenance, TextProjects},
    translation::{
        DraftParagraph, DraftSave, DraftSubmit, HumanSubmission, ReviewCandidate, ReviewFormat,
        TargetMark, TargetMarkKind, TranslationError, Translations,
    },
};
use ziyuan_storage::{EventLog, JsonFileError, LockScope, Workspace};

const BLOCK: &str = "c0001-b0001";
struct Fixture {
    root: PathBuf,
    project: Project,
}
impl Fixture {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "ziyuan-drafts-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        // macOS temp_dir() can include a system symlink such as /var.
        let root = root.canonicalize().unwrap();
        let texts = TextProjects::new(&root);
        let project = texts
            .create(NewProject {
                title: "灯港".into(),
                source_language: "ja".into(),
                target_language: "zh-CN".into(),
                provenance: Provenance::default(),
            })
            .unwrap();
        // Minimal N0 excerpt, kept self-contained when this crate is packaged.
        let path = root.join("chapter.txt");
        fs::write(&path, "港では、名を明かさない女が灯台を見ていた。\n\n船長の蓮は言った。「今夜は出ない。」\n\n薬師の蓮は、船長とは別人だった。").unwrap();
        let project = texts.import(&project.id, &[path]).unwrap();
        Self { root, project }
    }
    fn service(&self) -> Translations {
        Translations::new(&self.root)
    }
    fn request(&self) -> DraftSave {
        let view = self.service().human_draft(&self.project.id, BLOCK).unwrap();
        DraftSave {
            request_id: "save-17".into(),
            expected_revision: view.draft.map(|d| d.revision),
            basis: view.basis,
            paragraphs: vec![
                DraftParagraph {
                    id: "c0001-p0001".into(),
                    text: "港口，一个不肯透露姓名的女人望着灯塔。".into(),
                    marks: Vec::new(),
                },
                DraftParagraph {
                    id: "c0001-p0002".into(),
                    text: String::new(),
                    marks: Vec::new(),
                },
            ],
        }
    }
    fn marked_request(&self) -> DraftSave {
        let mut request = self.request();
        request.paragraphs[0].text = "甲月舟乙".into();
        // Deliberately not range-sorted. Ruby's base is the two middle characters.
        request.paragraphs[0].marks = vec![
            TargetMark {
                start: 3,
                end: 9,
                kind: TargetMarkKind::Ruby {
                    reading: "ねがい".into(),
                },
            },
            TargetMark {
                start: 3,
                end: 9,
                kind: TargetMarkKind::EmphasisDots {},
            },
            TargetMark {
                start: 9,
                end: 12,
                kind: TargetMarkKind::Emphasis {},
            },
            TargetMark {
                start: 0,
                end: 3,
                kind: TargetMarkKind::Strong {},
            },
        ];
        request.paragraphs[1].text = "船长莲".into();
        request.paragraphs.push(DraftParagraph {
            id: "c0001-p0003".into(),
            text: "药师莲".into(),
            marks: Vec::new(),
        });
        request
    }
    fn path(&self) -> PathBuf {
        self.root
            .join(".ziyuan/text-projects")
            .join(&self.project.id)
            .join("human-drafts")
            .join(format!("{BLOCK}.json"))
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn draft_process_worker() {
    let Some(root) = std::env::var_os("ZIYUAN_DRAFT_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let project = std::env::var("ZIYUAN_DRAFT_TEST_PROJECT").unwrap();
    let request: DraftSave =
        serde_json::from_slice(&fs::read(root.join("request.json")).unwrap()).unwrap();
    let expected = serde_json::from_slice::<ziyuan_app::translation::DraftReceipt>(
        &fs::read(root.join("receipt.json")).unwrap(),
    )
    .unwrap();
    let service = Translations::new(&root);
    assert_eq!(
        service
            .human_draft(&project, BLOCK)
            .unwrap()
            .draft
            .unwrap()
            .paragraphs,
        request.paragraphs
    );
    assert_eq!(
        service.save_human_draft(&project, BLOCK, &request).unwrap(),
        expected
    );
    if root.join("submission.json").exists() {
        let submission: HumanSubmission =
            serde_json::from_slice(&fs::read(root.join("submission.json")).unwrap()).unwrap();
        assert_eq!(
            service.human_submissions(&project, BLOCK).unwrap(),
            vec![submission.clone()]
        );
        assert_eq!(
            service
                .submit_human_draft(
                    &project,
                    BLOCK,
                    &DraftSubmit {
                        request_id: submission.request_id.clone(),
                        expected_revision: submission.draft.revision.clone(),
                    }
                )
                .unwrap(),
            submission
        );
    }
}

mod approval;
mod drafts_and_locks;
mod markup_and_targets;
mod submissions;
