use super::*;
use crate::text_project::{BlockParagraph, NewProject, PromptBlock, Provenance};
use crate::{AppError, Session};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use ziyuan_core::{
    Capability, CourtEvent, Department, FileChange, TaskId, TranslationKind, TranslationLink,
};
use ziyuan_governance::{ChangeState, TaskStatus};
use ziyuan_storage::EventLog;

const B1: &str = "c0001-b0001";
const B2: &str = "c0002-b0001";
const B3: &str = "c0003-b0001";

struct Fx {
    root: PathBuf,
    project: String,
}

impl Fx {
    fn new(name: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        // 与其他测试共用同一个临时目录时，别的测试进程留下的事件簿与受管写入记录会让本测试
        // 打不开或写不进去：用一个只属于本测试的目录名。
        let root = std::env::temp_dir().join(format!(
            "ziyuan-translation-{name}-{}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Session::found(EventLog::new(&root)).unwrap();
        let texts = TextProjects::new(&root);
        let project = texts
            .create(NewProject {
                title: "作品".into(),
                source_language: "ja".into(),
                target_language: "zh-CN".into(),
                provenance: Provenance::default(),
            })
            .unwrap();
        let c1: String = (1..=6).map(|i| format!("第{i}段の文。\n\n")).collect();
        let files = [
            ("c1.txt", c1.as_str()),
            ("c2.txt", "二章一。\n\n二章二。\n"),
            ("c3.txt", "三章。\n"),
        ];
        let mut paths = Vec::new();
        for (name, body) in files {
            let path = root.join(name);
            fs::write(&path, body).unwrap();
            paths.push(path);
        }
        texts.import(&project.id, &paths).unwrap();
        Self {
            root,
            project: project.id,
        }
    }
    fn session(&self) -> Session<EventLog> {
        Session::open(EventLog::new(&self.root)).unwrap()
    }
    fn t(&self) -> Translations {
        Translations::new(&self.root)
    }
    fn block(&self, block: &str) -> PromptBlock {
        let p = self.t().project(&self.project).unwrap();
        find_block(&p, block).unwrap().2.clone()
    }
    /// 候选稿：每段译作「译：原文」，再经 `edit` 调整段落。
    fn candidate(&self, block: &str, edit: impl FnOnce(&mut Vec<BlockParagraph>)) -> String {
        let mut b = self.block(block);
        for p in &mut b.paragraphs {
            p.text = format!("译：{}", p.text);
        }
        edit(&mut b.paragraphs);
        String::from_utf8(b.serialized().unwrap()).unwrap()
    }
    fn zh_path(&self, block: &str) -> PathBuf {
        self.root.join(output_rel(&self.project, block))
    }
    fn zh_change(&self, block: &str, after: String) -> FileChange {
        FileChange {
            path: output_rel(&self.project, block),
            before: fs::read_to_string(self.zh_path(block)).ok(),
            after,
            deleted: false,
        }
    }
    fn status(&self, s: &Session<EventLog>, block: &str) -> BlockStatus {
        s.translation_status(&self.root, &self.project)
            .unwrap()
            .into_iter()
            .find(|b| b.block == block)
            .unwrap()
    }
    fn write_glossary(&self, body: &str) {
        let path = self
            .root
            .join(context_dir_rel(&self.project))
            .join(GLOSSARY_FILE);
        // 修复测试故意写坏的草稿不应先读取旧内容；首次仍照常初始化草稿。
        if !path.exists() {
            self.t().ensure_context_draft(&self.project).unwrap();
        }
        fs::write(path, body).unwrap();
    }
    fn write_summary(&self, chapter: &str, body: &str) {
        self.t().ensure_context_draft(&self.project).unwrap();
        fs::write(
            self.root
                .join(context_dir_rel(&self.project))
                .join(format!("summaries/{chapter}.md")),
            body,
        )
        .unwrap();
    }
}

impl Drop for Fx {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// 模拟一次执行：指派、呈报 `files`（可空）、完成。
fn complete(s: &mut Session<EventLog>, task: TaskId, files: Vec<FileChange>, summary: &str) {
    let worker = s
        .court()
        .route(&s.court().task(task).unwrap().edict)
        .unwrap()
        .worker;
    s.commit(|_| {
        let mut events = vec![CourtEvent::TaskAssigned {
            task,
            worker,
            model: None,
        }];
        if !files.is_empty() {
            events.push(CourtEvent::ChangesProposed {
                task,
                changes: files.clone(),
            });
        }
        events.push(CourtEvent::TaskCompleted {
            task,
            worker,
            summary: summary.into(),
        });
        Ok(events)
    })
    .unwrap();
}

/// 下初译并完成，呈报一份完整候选稿（不准奏）。
fn translated(fx: &Fx, s: &mut Session<EventLog>, block: &str) -> TaskId {
    let edict = s.issue_translation(&fx.root, &fx.project, block).unwrap();
    let change = fx.zh_change(block, fx.candidate(block, |_| {}));
    complete(s, edict.id, vec![change], "译毕");
    edict.id
}

fn apply_error<T: std::fmt::Debug>(result: std::result::Result<T, AppError>) -> String {
    match result {
        Err(AppError::Apply(msg)) => msg,
        other => panic!("应被门控拒绝：{other:?}"),
    }
}

mod human_and_qa;
mod lifecycle_export;
mod refs_and_verify;
mod workflow;
