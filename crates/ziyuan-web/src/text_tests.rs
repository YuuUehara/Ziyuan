//! 翰林院 · 译书与御笔札记的 API 测试：空状态、项目与块材料、朱批、御览、札记与观政权限。

use super::*;
use crate::tests::{TOKEN, VIEWER, call};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use ziyuan_app::Session;
use ziyuan_app::text_project::{NewProject, Project, Provenance, TextProjects};
use ziyuan_app::translation::{
    ReviewCandidate, block_dir_rel, block_source_hash, context_dir_rel, output_rel,
};
use ziyuan_core::{
    AgentId, Capability, CourtEvent, Department, FileChange, Seal, TaskId, TranslationKind,
    TranslationLink,
};
use ziyuan_governance::{Court, founding_events};
use ziyuan_runtime::{DemoBackend, Limits};
use ziyuan_storage::{EventLog, EventStore};

fn context_tree(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn visit(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let relative = path.strip_prefix(base).unwrap().to_owned();
            if path.is_dir() {
                out.insert(relative, None);
                visit(base, &path, out);
            } else {
                out.insert(relative, Some(fs::read(path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}

async fn export_get(base: &str, path: &str, token: &str) -> (u16, String, String, Vec<u8>) {
    let url = format!("{base}/api{path}");
    let token = format!("Bearer {token}");
    tokio::task::spawn_blocking(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let mut response = agent
            .get(&url)
            .header("Authorization", &token)
            .call()
            .unwrap();
        let status = response.status().as_u16();
        let get = |key: &str| {
            response
                .headers()
                .get(key)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_owned()
        };
        let mime = get("content-type");
        let disposition = get("content-disposition");
        (
            status,
            mime,
            disposition,
            response.body_mut().read_to_vec().unwrap(),
        )
    })
    .await
    .unwrap()
}

/// 在临时目录启动服务；`found` 为假时不建朝（译书与札记仍应可用）。
async fn start(name: &str, found: bool) -> (String, PathBuf) {
    let root = std::env::temp_dir().join(format!("ziyuan-web-text-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    // macOS temp_dir() can contain /var; security checks require a physical root.
    let root = root.canonicalize().unwrap();
    if found {
        Session::found(EventLog::new(&root)).unwrap();
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let config = Config {
        root: root.clone(),
        token: TOKEN.into(),
        viewer_token: Some(VIEWER.into()),
        backend: Arc::new(DemoBackend),
        limits: Limits {
            max_concurrent: 2,
            timeout: Duration::from_secs(10),
        },
        github: None,
        model_profiles: Vec::new(),
    };
    tokio::spawn(async move {
        axum::serve(listener, router(config)).await.unwrap();
    });
    (base, root)
}

/// 建一个只含一章一块的文本项目。
fn project(root: &Path, title: &str, body: &str) -> Project {
    let texts = TextProjects::new(root);
    let project = texts
        .create(NewProject {
            title: title.into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Provenance::default(),
        })
        .unwrap();
    let source = root.join("c1.txt");
    fs::write(&source, body).unwrap();
    texts
        .import(&project.id, std::slice::from_ref(&source))
        .unwrap()
}

fn sha256_hex(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 一块的候选译稿：每段译作「译：原文」。
fn candidate(project: &Project, block: &str) -> String {
    let prompt = project.chapters[0]
        .blocks
        .iter()
        .find(|b| b.block_id == block)
        .unwrap();
    let mut prompt = prompt.clone();
    for p in &mut prompt.paragraphs {
        p.text = format!("译：{}", p.text);
    }
    String::from_utf8(prompt.serialized().unwrap()).unwrap()
}

/// 初译诏令从下达到完成的各事件（逐条应用到 `court`，返回新事件）。
fn translate_events(
    court: &mut Court,
    project: &Project,
    block: &str,
    candidate: &str,
) -> (Vec<CourtEvent>, TaskId) {
    let seal = Seal {
        capabilities: BTreeSet::from([Capability::ReadFile, Capability::WriteFile]),
        scope: vec![block_dir_rel(&project.id, block)],
        mcp: Default::default(),
    };
    let edict = court
        .new_edict(Department::Works, "翰林院译书 · 初译".into(), seal)
        .unwrap();
    let task = edict.id;
    let worker: AgentId = court.route(&edict).unwrap().worker;
    let mut events = Vec::new();
    let push = |court: &mut Court, event: CourtEvent, events: &mut Vec<CourtEvent>| {
        court.apply(&event).unwrap();
        events.push(event);
    };
    push(court, CourtEvent::EdictIssued(Box::new(edict)), &mut events);
    let link = TranslationLink {
        project: project.id.clone(),
        block: block.into(),
        kind: TranslationKind::Translate,
        source_hash: block_source_hash(project, block).unwrap(),
        context_version: 0,
        output_path: output_rel(&project.id, block),
        zhupi_hash: sha256_hex(b"[]\n"),
    };
    push(
        court,
        court.propose_translation_link(task, link).unwrap(),
        &mut events,
    );
    push(
        court,
        CourtEvent::TaskAssigned {
            task,
            worker,
            model: None,
        },
        &mut events,
    );
    push(
        court,
        CourtEvent::ChangesProposed {
            task,
            changes: vec![FileChange {
                path: output_rel(&project.id, block),
                before: None,
                after: candidate.into(),
                deleted: false,
            }],
        },
        &mut events,
    );
    push(
        court,
        CourtEvent::TaskCompleted {
            task,
            worker,
            summary: "译毕".into(),
        },
        &mut events,
    );
    (events, task)
}

fn append(root: &Path, events: &[CourtEvent]) {
    let mut log = EventLog::new(root);
    let expected = log.load().unwrap().len();
    log.append(expected, events).unwrap();
}

fn first_paragraph(project: &Project, block: &str) -> String {
    project.chapters[0]
        .blocks
        .iter()
        .find(|b| b.block_id == block)
        .unwrap()
        .paragraphs[0]
        .id
        .clone()
}

/// 子进程独占提供方配置，避免并行测试修改进程环境。
#[test]
fn memory_api_local_and_disabled() {
    for provider in ["none", "local"] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "text_tests::memory_api_child", "--nocapture"])
            .env("ZIYUAN_WEB_MEMORY_TEST", "1")
            .env("ZIYUAN_MEMORY_PROVIDER", provider)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_api_child() {
    if std::env::var("ZIYUAN_WEB_MEMORY_TEST").as_deref() != Ok("1") {
        return;
    }
    let local = std::env::var("ZIYUAN_MEMORY_PROVIDER").as_deref() == Ok("local");
    let (base, root) = start("memory", true).await;
    let a = project(&root, "甲", "共有记忆甲。\n");
    let b = project(&root, "乙", "共有记忆乙。\n");
    let route = format!("/text/{}/memory", a.id);
    assert_eq!(call(&base, &route, None, None).await.0, 401);
    let (code, status) = call(&base, &route, Some(VIEWER), None).await;
    assert_eq!(code, 200, "{status}");
    assert_eq!(status["available"], json!(local));
    assert_eq!(status["records"], json!(0));
    assert_eq!(status["indexed"], json!(false));
    assert_eq!(
        call(
            &base,
            &format!("{route}/build"),
            Some(VIEWER),
            Some(json!({}))
        )
        .await
        .0,
        403
    );
    assert_eq!(
        call(&base, &format!("{route}/search?q="), Some(VIEWER), None)
            .await
            .0,
        400
    );
    assert_eq!(
        call(
            &base,
            &format!("{route}/search?q=test&projects={}", b.id),
            Some(VIEWER),
            None
        )
        .await
        .0,
        400
    );
    if !local {
        for (path, body) in [
            (format!("{route}/build"), Some(json!({}))),
            (format!("{route}/search?q=test"), None),
        ] {
            let (code, error) = call(&base, &path, Some(TOKEN), body).await;
            assert_eq!(code, 400);
            assert!(
                !error
                    .to_string()
                    .contains(&root.to_string_lossy().to_string())
            );
        }
        assert!(!root.join(".ziyuan/memory/index.json").exists());
        fs::remove_dir_all(root).unwrap();
        return;
    }
    let (code, empty) = call(
        &base,
        &format!("{route}/build"),
        Some(TOKEN),
        Some(json!({})),
    )
    .await;
    assert_eq!(code, 200, "{empty}");
    assert_eq!(empty["records"], json!(0));
    fs::write(
        root.join(".ziyuan/memory/index.json"),
        "broken private cache",
    )
    .unwrap();
    let (code, broken) = call(&base, &route, Some(VIEWER), None).await;
    assert_eq!(code, 200, "{broken}");
    assert_eq!(broken["available"], json!(true));
    assert!(broken["problem"].is_string());
    assert!(!broken.to_string().contains("broken private cache"));
    assert_eq!(
        call(
            &base,
            &format!("{route}/build"),
            Some(TOKEN),
            Some(json!({}))
        )
        .await
        .0,
        200
    );
    let mut court = Court::replay(&founding_events(7)).unwrap();
    for p in [&a, &b] {
        let block = &p.chapters[0].blocks[0].block_id;
        let text = candidate(p, block);
        let (events, task) = translate_events(&mut court, p, block, &text);
        append(&root, &events);
        fs::create_dir_all(root.join(block_dir_rel(&p.id, block))).unwrap();
        fs::write(root.join(output_rel(&p.id, block)), text).unwrap();
        let applied = CourtEvent::ChangesApplied {
            task,
            skipped: vec![],
        };
        court.apply(&applied).unwrap();
        append(&root, &[applied]);
        let (code, result) = call(
            &base,
            &format!("/text/{}/blocks/{block}/finalize", p.id),
            Some(TOKEN),
            Some(json!({})),
        )
        .await;
        assert_eq!(code, 200, "{result}");
    }
    // 先建含两个项目的缓存，证明 Web 检索不能借现成缓存跨项目。
    let s = Session::open(EventLog::new(&root)).unwrap();
    s.memory_build(
        &root,
        &BTreeSet::from([a.id.clone(), b.id.clone()]),
        &ziyuan_memory::local::LocalProvider::new(),
    )
    .unwrap();
    let (code, hits) = call(
        &base,
        &format!("{route}/search?q=%E5%85%B1%E6%9C%89"),
        Some(VIEWER),
        None,
    )
    .await;
    assert_eq!(code, 200, "{hits}");
    let hits = hits["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["project"], json!(a.id));
    assert_eq!(hits[0]["source"], json!("共有记忆甲。"));
    assert_eq!(hits[0]["translation"], json!("译：共有记忆甲。"));
    assert!(hits[0]["paragraph"].is_string());
    assert!(hits[0]["block"].is_string());
    let (code, built) = call(
        &base,
        &format!("{route}/build"),
        Some(TOKEN),
        Some(json!({})),
    )
    .await;
    assert_eq!(code, 200, "{built}");
    assert_eq!(built["records"], json!(1));
    let (_, other) = call(&base, &format!("/text/{}/memory", b.id), Some(VIEWER), None).await;
    assert_eq!(other["records"], json!(0));
    // 绕过 Web 会话追加退回事件；后续检索必须刷新，不能继续拿缓存定稿。
    let block = &a.chapters[0].blocks[0].block_id;
    let mut fresh = Session::open(EventLog::new(&root)).unwrap();
    fresh
        .reopen_translation(&root, &a.id, block, "重修")
        .unwrap();
    let (code, result) = call(&base, &format!("{route}/search?q=test"), Some(VIEWER), None).await;
    assert_eq!(code, 200, "{result}");
    assert!(result["hits"].as_array().unwrap().is_empty());
    fs::remove_dir_all(root).unwrap();
}

// ---- 人工译稿：只读查看、草稿、送审、准奏、定稿 ----

/// 递归列出全部目录及文件摘要，包含空目录以捕获只读入口的 mkdir。
fn all_files(root: &Path) -> std::collections::BTreeMap<PathBuf, String> {
    fn walk(dir: &Path, into: &mut std::collections::BTreeMap<PathBuf, String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                into.insert(path.clone(), "directory".into());
                walk(&path, into);
            } else {
                into.insert(path.clone(), sha256_hex(&fs::read(&path).unwrap()));
            }
        }
    }
    let mut files = std::collections::BTreeMap::new();
    walk(root, &mut files);
    files
}

/// 多章项目：每个 (文件名, 正文) 成一章一块。
fn project_files(root: &Path, title: &str, files: &[(&str, &str)]) -> Project {
    let texts = TextProjects::new(root);
    let project = texts
        .create(NewProject {
            title: title.into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Provenance::default(),
        })
        .unwrap();
    let mut paths = Vec::new();
    for (name, body) in files {
        let path = root.join(name);
        fs::write(&path, body).unwrap();
        paths.push(path);
    }
    texts.import(&project.id, &paths).unwrap()
}

fn block_ref<'a>(project: &'a Project, block: &str) -> &'a ziyuan_app::text_project::PromptBlock {
    project
        .chapters
        .iter()
        .flat_map(|c| &c.blocks)
        .find(|b| b.block_id == block)
        .unwrap()
}

/// 每段「人工：原文」的草稿请求体（`DraftSave` 的 JSON 形状）。
fn draft_body(
    project: &Project,
    block: &str,
    basis: &Value,
    expected: Option<&str>,
    request_id: &str,
) -> Value {
    let paragraphs: Vec<Value> = block_ref(project, block)
        .paragraphs
        .iter()
        .map(|p| json!({ "id": p.id, "text": format!("人工：{}", p.text) }))
        .collect();
    json!({
        "request_id": request_id,
        "expected_revision": expected,
        "basis": basis.clone(),
        "paragraphs": paragraphs,
    })
}

fn zh_path(root: &Path, project: &Project, block: &str) -> PathBuf {
    root.join(output_rel(&project.id, block))
}

/// 由草稿段落推出准奏该产生的目标：（格式, 字节）。带标记即第二版。
fn expected_target(block: &str, paragraphs: &Value) -> (String, Vec<u8>) {
    let has_marks = paragraphs.as_array().is_some_and(|paragraphs| {
        paragraphs.iter().any(|p| {
            p.get("marks")
                .and_then(Value::as_array)
                .is_some_and(|marks| !marks.is_empty())
        })
    });
    let candidate: ReviewCandidate = serde_json::from_value(json!({
        "schema_version": if has_marks { 2 } else { 1 },
        "block_id": block,
        "paragraphs": paragraphs.clone(),
    }))
    .unwrap();
    let target = candidate.approved_target().unwrap();
    (target.format().to_owned(), target.bytes().unwrap())
}

mod context_export;
mod delivery_and_qa;
mod human_and_assets;
mod workflow_and_refs;
