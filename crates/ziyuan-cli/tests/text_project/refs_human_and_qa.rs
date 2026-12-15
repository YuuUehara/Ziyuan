use super::*;

#[test]
fn selected_reference_preview_and_persisted_submission_are_offline() {
    use ziyuan_app::Session;
    use ziyuan_core::{CourtEvent, FileChange, TaskId, TranslationKind};
    use ziyuan_storage::{EventLog, EventStore};

    let dir = TempDir::new("reference-roundtrip");
    let root = dir.path();
    let project = init_json(root, "Reference target", "en");
    dir.write("reference.txt", "Alpha reference.\n");
    dir.write("chapter.txt", "Alpha.\n\nBeta.\n");
    let imported = ok_json(
        root,
        &[
            "text",
            "import",
            &project,
            "reference.txt",
            "chapter.txt",
            "--json",
        ],
    );
    let block = imported["chapters"][1]["blocks"][0]["block_id"]
        .as_str()
        .unwrap();
    ok(root, &["init"]);
    let reference_block = imported["chapters"][0]["blocks"][0]["block_id"]
        .as_str()
        .unwrap();
    let issued = ok_json(
        root,
        &["text", "translate", &project, reference_block, "--json"],
    );
    let task = TaskId(issued["task"].as_u64().unwrap());
    let mut candidate = imported["chapters"][0]["blocks"][0].clone();
    candidate["paragraphs"][0]["text"] = json!("阿尔法参考译文。");
    // Fixture only the worker response, using the same legal assignment/proposal/completion
    // lifecycle as app translation fixtures. CLI apply + finalize establish the real source.
    let session = Session::open(EventLog::new(root)).unwrap();
    let worker = session
        .court()
        .route(&session.court().task(task).unwrap().edict)
        .unwrap()
        .worker;
    let events = vec![
        CourtEvent::TaskAssigned {
            task,
            worker,
            model: None,
        },
        CourtEvent::ChangesProposed {
            task,
            changes: vec![FileChange {
                path: format!("translations/{project}/{reference_block}/zh.json"),
                before: None,
                after: serde_json::to_string_pretty(&candidate).unwrap(),
                deleted: false,
            }],
        },
        CourtEvent::TaskCompleted {
            task,
            worker,
            summary: "Fixture translation complete".into(),
        },
    ];
    let mut log = EventLog::new(root);
    let history = log.load().unwrap();
    let mut court = ziyuan_governance::Court::replay(&history).unwrap();
    for event in &events {
        court.apply(event).unwrap();
    }
    log.append(history.len(), &events).unwrap();
    drop(session);
    let task_id = task.0.to_string();
    ok(root, &["apply", &task_id]);
    ok(root, &["text", "finalize", &project, reference_block]);

    let local_memory = |args: &[&str]| {
        let mut command = Command::new(BIN);
        command.current_dir(root).args(args);
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("ZIYUAN_") {
                command.env_remove(key);
            }
        }
        let out = command
            .env("ZIYUAN_MEMORY_PROVIDER", "local")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    local_memory(&["text", "memory", "build", &project, "--json"]);
    let hits = local_memory(&[
        "text",
        "memory",
        "search",
        &project,
        "--query",
        "Alpha reference.",
        "--json",
    ]);
    let hit = &hits["hits"][0];
    assert_eq!(hit["selection"]["identity"], hit["identity"]);
    assert_eq!(hit["selection"]["origin"], hit["origin"]);
    assert!(hit["selection"]["digests"].is_object());
    for field in [
        "source",
        "target",
        "score",
        "keyword_score",
        "cosine_score",
        "keyword_rank",
        "vector_rank",
    ] {
        assert!(hit.get(field).is_some(), "legacy hit field {field}");
    }
    dir.write(
        "selection.json",
        &serde_json::to_string(&json!({"selections":[hit["selection"]]})).unwrap(),
    );
    let before = tree_snapshot(root);
    let preview_args = [
        "text",
        "references",
        "preview",
        &project,
        block,
        "--kind",
        "translate",
        "--selection",
        "selection.json",
        "--json",
    ];
    let preview = ok_json(root, &preview_args);
    assert_eq!(preview["project"], project);
    assert_eq!(preview["block"], block);
    assert_eq!(
        preview["kind"],
        serde_json::to_value(TranslationKind::Translate).unwrap()
    );
    assert_eq!(
        preview["bytes"].as_u64().unwrap(),
        preview["prompt"].as_str().unwrap().len() as u64
    );
    assert_eq!(
        tree_snapshot(root),
        before,
        "preview must not export or enqueue"
    );
    let human = ok(root, &preview_args[..preview_args.len() - 1]);
    assert!(stdout(&human).contains(preview["prompt"].as_str().unwrap()));
    assert!(stdout(&human).contains("外部模型"));
    assert!(stdout(&human).contains("仅入队"));
    assert_eq!(tree_snapshot(root), before);

    for body in [
        "arbitrary reference prose",
        r#"{"selections":[]}"#,
        r#"{"selections":[],"prompt":"injected"}"#,
        r#"{"selections":[],"selections":[]}"#,
    ] {
        dir.write("bad.json", body);
        assert_eq!(
            code(
                root,
                &[
                    "text",
                    "references",
                    "preview",
                    &project,
                    block,
                    "--kind",
                    "translate",
                    "--selection",
                    "bad.json"
                ]
            ),
            Some(1)
        );
    }
    assert_eq!(
        code(
            root,
            &[
                "text",
                "references",
                "preview",
                &project,
                block,
                "--kind",
                "translate",
                "--selection",
                "missing.json"
            ]
        ),
        Some(1)
    );
    let fingerprint = preview["fingerprint"].as_str().unwrap();
    let issue_args = [
        "text",
        "translate",
        &project,
        block,
        "--references",
        "selection.json",
        "--confirm",
        fingerprint,
        "--submission",
        "CLI-retry_1",
        "--json",
    ];
    let issued = ok_json(root, &issue_args);
    let task = issued["task"].as_u64().unwrap().to_string();
    let after_issue = tree_snapshot(root);
    // Separate CLI processes reopen Session from disk; retries must not enqueue twice.
    assert_eq!(ok_json(root, &issue_args), issued);
    assert_eq!(tree_snapshot(root), after_issue);
    let shown = ok_json(root, &["text", "references", "show", &task, "--json"]);
    assert_eq!(shown["snapshot"], preview);
    assert_eq!(shown["current"], true);
    ok(
        root,
        &[
            "text",
            "zhupi",
            &project,
            block,
            imported["chapters"][1]["blocks"][0]["paragraphs"][0]["id"]
                .as_str()
                .unwrap(),
            "Changed note",
        ],
    );
    let stale = ok_json(root, &["text", "references", "show", &task, "--json"]);
    assert_eq!(
        stale["snapshot"], preview,
        "show must retain the exact issued snapshot"
    );
    assert_eq!(stale["current"], false);
    assert!(stale["reason"].is_string());
    let human = stdout(&ok(root, &["text", "references", "show", &task]));
    assert!(human.contains("stale"));
    assert!(human.contains(preview["prompt"].as_str().unwrap()));
}

#[test]
fn human_draft_save_then_peek_round_trips() {
    let dir = TempDir::new("human-draft");
    let root = dir.path();
    let id = init_json(root, "草稿项目", "ja");
    dir.write("a.md", "# 章一\n\n夜が明ける。\n");
    let preview = ok_json(
        root,
        &[
            "text",
            "preview",
            &id,
            "a.md",
            "--chapter-title",
            "章一",
            "--json",
        ],
    );
    let fingerprint = preview["fingerprint"].as_str().unwrap();
    let project = ok_json(
        root,
        &[
            "text",
            "import",
            &id,
            "a.md",
            "--chapter-title",
            "章一",
            "--confirm",
            fingerprint,
            "--json",
        ],
    );
    let block = project["chapters"][0]["blocks"][0]["block_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let paragraph = project["chapters"][0]["blocks"][0]["paragraphs"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let view = ok_json(root, &["text", "human", "show", &id, &block, "--json"]);
    let save = json!({
        "request_id": "save-1",
        "expected_revision": null,
        "basis": view["basis"],
        "paragraphs": [{"id": paragraph, "text": "人工译文"}],
    });
    dir.write("draft.json", &save.to_string());
    let out = ok(
        root,
        &[
            "text",
            "human",
            "save",
            &id,
            &block,
            "--file",
            "draft.json",
            "--json",
        ],
    );
    let receipt: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(receipt["revision"].as_str().is_some());
    let view = ok_json(root, &["text", "human", "show", &id, &block, "--json"]);
    assert_eq!(view["draft"]["paragraphs"][0]["text"], "人工译文");
    no_court(root);
}

#[test]
fn human_submit_freezes_candidate_and_is_idempotent() {
    let dir = TempDir::new("human-submit");
    let root = dir.path();
    ok(root, &["init"]);
    let id = init_json(root, "送审项目", "ja");
    dir.write("a.md", "# 章一\n\n夜が明ける。\n");
    let preview = ok_json(
        root,
        &[
            "text",
            "preview",
            &id,
            "a.md",
            "--chapter-title",
            "章一",
            "--json",
        ],
    );
    let fingerprint = preview["fingerprint"].as_str().unwrap();
    let project = ok_json(
        root,
        &[
            "text",
            "import",
            &id,
            "a.md",
            "--chapter-title",
            "章一",
            "--confirm",
            fingerprint,
            "--json",
        ],
    );
    let block = project["chapters"][0]["blocks"][0]["block_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut seen = std::collections::BTreeSet::new();
    let mut paragraphs: Vec<Value> = Vec::new();
    for block in project["chapters"][0]["blocks"].as_array().unwrap() {
        for p in block["paragraphs"].as_array().unwrap() {
            let id = p["id"].as_str().unwrap().to_owned();
            if seen.insert(id.clone()) {
                paragraphs.push(json!({"id": id, "text": "人工译文"}));
            }
        }
    }
    paragraphs.sort_by_key(|p| p["id"].as_str().unwrap_or_default().to_owned());
    let view = ok_json(root, &["text", "human", "show", &id, &block, "--json"]);
    let save = json!({
        "request_id": "save-1",
        "expected_revision": null,
        "basis": view["basis"],
        "paragraphs": paragraphs,
    });
    dir.write("draft.json", &save.to_string());
    ok(
        root,
        &["text", "human", "save", &id, &block, "--file", "draft.json"],
    );
    let first = ok_json(root, &["text", "human", "submit", &id, &block, "--json"]);
    assert_eq!(first["published"], true);
    assert!(root.join(".ziyuan/court.log").exists());
    let second = ok_json(root, &["text", "human", "submit", &id, &block, "--json"]);
    assert_eq!(second["published"], false);
    let zh = root
        .join("translations")
        .join(&id)
        .join(&block)
        .join("zh.json");
    assert!(!zh.exists(), "送审不写译稿");
    let approved = stdout(&ok(root, &["text", "human", "approve", &id, &block]));
    assert!(approved.contains("已准奏并落盘"), "{approved}");
    assert!(
        approved.contains(&format!("下一步：ziyuan text human finalize {id} {block}")),
        "{approved}"
    );
    assert!(!approved.contains("已批准"), "{approved}");
    let written = std::fs::read(&zh).expect("准奏即落盘");
    let target: Value = serde_json::from_slice(&written).unwrap();
    assert_eq!(target["schema_version"], 1, "无标记候选按第一版落盘");
    let again = ok_json(root, &["text", "human", "approve", &id, &block, "--json"]);
    assert_eq!(again["approved"], false);
    let again = stdout(&ok(root, &["text", "human", "approve", &id, &block]));
    assert!(again.contains("ziyuan text human finalize"), "{again}");
    assert!(!root.join(".ziyuan/recovery.json").exists());
    let log = std::fs::read(root.join(".ziyuan/court.log")).unwrap();
    let applied = ok_json(root, &["text", "human", "apply", &id, &block, "--json"]);
    assert_eq!(applied["applied"], false);
    assert_eq!(applied["already_written"], true);
    let applied = stdout(&ok(root, &["text", "human", "apply", &id, &block]));
    assert!(applied.contains("准奏时已落盘"), "{applied}");
    assert!(
        applied.contains(&format!("下一步：ziyuan text human finalize {id} {block}")),
        "{applied}"
    );
    assert_eq!(std::fs::read(&zh).unwrap(), written, "apply 只读");
    assert_eq!(
        std::fs::read(root.join(".ziyuan/court.log")).unwrap(),
        log,
        "apply 只读"
    );
    let finalized = stdout(&ok(root, &["text", "human", "finalize", &id, &block]));
    assert!(finalized.contains("已定稿"), "{finalized}");
    assert!(
        finalized.contains(&format!("下一步：ziyuan text export-finished {id}")),
        "{finalized}"
    );
    let again_final = ok_json(root, &["text", "human", "finalize", &id, &block, "--json"]);
    assert_eq!(again_final["finalized"], false);
    // The suggested next step really exports a human finalization.
    let exported = ok_json(root, &["text", "export-finished", &id, "--json"]);
    assert_eq!(
        exported["manifest"]["chapters"][0]["blocks"][0]["source"],
        "human"
    );

    // 第二轮：带注音的新修订号，按第二版落盘并可再定稿。
    let view = ok_json(root, &["text", "human", "show", &id, &block, "--json"]);
    let mut marked = paragraphs.clone();
    marked[0] = json!({
        "id": marked[0]["id"],
        "text": "人工译文",
        "marks": [{"start": 0, "end": 6, "kind": {"type": "ruby", "reading": "じんこう"}}],
    });
    let save = json!({
        "request_id": "save-2",
        "expected_revision": view["draft"]["revision"],
        "basis": view["basis"],
        "paragraphs": marked,
    });
    dir.write("draft.json", &save.to_string());
    let saved = stdout(&ok(
        root,
        &["text", "human", "save", &id, &block, "--file", "draft.json"],
    ));
    assert!(saved.contains("修订号"), "{saved}");
    assert!(!saved.contains("revision"), "{saved}");
    let shown = stdout(&ok(root, &["text", "human", "show", &id, &block]));
    assert!(shown.contains("修订号："), "{shown}");
    ok(root, &["text", "human", "submit", &id, &block]);
    ok(root, &["text", "human", "approve", &id, &block]);
    let target: Value = serde_json::from_slice(&std::fs::read(&zh).unwrap()).unwrap();
    assert_eq!(target["schema_version"], 2, "带标记候选按第二版落盘");
    let status = stdout(&ok(root, &["text", "status", &id]));
    assert!(
        status.contains("已人工准奏"),
        "新一轮准奏不被旧定稿遮住：{status}"
    );
    assert!(status.contains("可人工定稿"), "{status}");
    let finalized = ok_json(root, &["text", "human", "finalize", &id, &block, "--json"]);
    assert_eq!(finalized["finalized"], true);
    let status = stdout(&ok(root, &["text", "status", &id]));
    assert!(status.contains("已人工定稿"), "{status}");
    // TXT would drop the ruby: the batch is refused and no archive appears.
    let out = ziyuan(
        root,
        &["text", "export-finished", &id, "--output", "plain.tar"],
    );
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("整批未导出") && err.contains("--format md"),
        "{err}"
    );
    assert!(!root.join("plain.tar").exists(), "拒绝时不得留下归档");
    ok(
        root,
        &[
            "text",
            "export-finished",
            &id,
            "--format",
            "md",
            "--output",
            "marked.tar",
        ],
    );
    assert!(root.join("marked.tar").exists());

    // 外部改动 zh.json 后 apply 只报不符，不改盘。
    std::fs::write(&zh, b"outside\n").unwrap();
    let out = ziyuan(root, &["text", "human", "apply", &id, &block]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("不符"));
    assert_eq!(std::fs::read(&zh).unwrap(), b"outside\n");
}

#[test]
fn cli_preview_and_import_supports_txt_lines_and_split_long_paragraphs() {
    let dir = TempDir::new("preview-txt-novel");
    let root = dir.path();
    let id = init_json(root, "整本TXT", "ja");
    let raw = format!("第一行。\r\n第二行。\r\n{}", "春の朝。".repeat(8000));
    dir.write("novel.txt", &raw);
    let preview = ok_json(
        root,
        &[
            "text",
            "preview",
            &id,
            "novel.txt",
            "--text-paragraphs",
            "lines",
            "--split-long-paragraphs",
            "--json",
        ],
    );
    assert_eq!(preview["options"]["parsing"]["text_paragraphs"], "lines");
    assert_eq!(preview["options"]["parsing"]["split_long_paragraphs"], true);
    assert!(
        preview["chapters"][0]["paragraphs"]
            .as_array()
            .unwrap()
            .len()
            > 3
    );
    let fp = preview["fingerprint"].as_str().unwrap();
    let imported = ok_json(
        root,
        &[
            "text",
            "import",
            &id,
            "novel.txt",
            "--text-paragraphs",
            "lines",
            "--split-long-paragraphs",
            "--confirm",
            fp,
            "--json",
        ],
    );
    assert_import_matches_preview(&imported, &preview);
    no_court(root);
}
#[test]
fn cli_supports_korean_french_and_german_projects_and_rejects_unknown_language() {
    let dir = TempDir::new("langs");
    let root = dir.path();
    for (lang, title) in [("ko", "한국어"), ("fr", "Français"), ("de", "Deutsch")] {
        let mut args = init_args(title, lang);
        args.push("--json");
        let project = ok_json(root, &args);
        assert_eq!(project["metadata"]["source_language"], lang);
        assert_eq!(project["metadata"]["target_language"], "zh-CN");
    }
    let bad = ziyuan(root, &init_args("Unknown", "xx"));
    assert_eq!(bad.status.code(), Some(2));
    no_court(root);
}

#[test]
fn project_qa_report_cli_aggregates_blocks_and_json() {
    let dir = TempDir::new("qa-report");
    let root = dir.path();
    let id = init_json(root, "整书质检", "ja");
    dir.write("ch1.txt", "雨の夜だった。\n\n静かな朝。\n");
    dir.write("ch2.txt", "風の音。\n");
    let project = ok_json(
        root,
        &["text", "import", &id, "ch1.txt", "ch2.txt", "--json"],
    );
    let b1 = &project["chapters"][0]["blocks"][0];
    let b1_id = b1["block_id"].as_str().unwrap();
    let p0 = b1["paragraphs"][0]["id"].as_str().unwrap();
    let p1 = b1["paragraphs"][1]["id"].as_str().unwrap();
    let zh_dir = root.join("translations").join(&id).join(b1_id);
    std::fs::create_dir_all(&zh_dir).unwrap();
    std::fs::write(
        zh_dir.join("zh.json"),
        serde_json::to_string_pretty(&json!({
            "schema_version": 1,
            "block_id": b1_id,
            "paragraphs": [
                { "id": p0, "text": "那是一个雨の夜?" },
                { "id": p1, "text": "宁静的清晨。" }
            ]
        }))
        .unwrap(),
    )
    .unwrap();

    let text_out = stdout(&ok(root, &["text", "qa-report", &id]));
    assert!(text_out.contains("整书质检总览"), "{text_out}");
    assert!(text_out.contains("source_script_leak"), "{text_out}");
    assert!(text_out.contains("punctuation_mismatch"), "{text_out}");

    let report = ok_json(root, &["text", "qa-report", &id, "--json"]);
    assert_eq!(report["founded"], false);
    assert_eq!(report["summary"]["total_blocks"], 2);
    assert_eq!(report["summary"]["translated_blocks"], 1);
    assert_eq!(report["summary"]["untranslated_blocks"], 1);
    assert_eq!(report["summary"]["blocks_with_issues"], 1);
    assert_eq!(report["summary"]["total_issues"], 2);
    assert_eq!(report["by_code"]["source_script_leak"], 1);
    assert_eq!(report["by_code"]["punctuation_mismatch"], 1);
    assert_eq!(report["issues"].as_array().unwrap().len(), 2);
    no_court(root);
}

#[test]
fn doctor_and_qa_ignore_cli_roundtrip() {
    let dir = TempDir::new("doctor-qa-ignore");
    let root = dir.path();

    // 1. ziyuan doctor --json 在未建朝目录只读且绝不创建 .ziyuan/。
    let doc = ok_json(root, &["doctor", "--json"]);
    assert!(doc["version"].is_string());
    assert!(doc["overall"].is_string());
    assert!(doc["checks"].as_array().is_some_and(|a| !a.is_empty()));
    assert!(!root.join(".ziyuan").exists(), "doctor 绝不能创建 .ziyuan/");

    // 2. qa-ignore 列出 / 添加 / 在 qa-report 生效 / 移除恢复。
    let id = init_json(root, "忽略质检", "ja");
    dir.write("ch1.txt", "雨の夜だった。\n");
    let project = ok_json(root, &["text", "import", &id, "ch1.txt", "--json"]);
    let b1 = &project["chapters"][0]["blocks"][0];
    let b1_id = b1["block_id"].as_str().unwrap();
    let p0 = b1["paragraphs"][0]["id"].as_str().unwrap();
    let zh_dir = root.join("translations").join(&id).join(b1_id);
    std::fs::create_dir_all(&zh_dir).unwrap();
    std::fs::write(
        zh_dir.join("zh.json"),
        serde_json::to_string_pretty(&json!({
            "schema_version": 1,
            "block_id": b1_id,
            "paragraphs": [{ "id": p0, "text": "那是一个雨の夜?" }]
        }))
        .unwrap(),
    )
    .unwrap();

    let empty = ok_json(root, &["text", "qa-ignore", &id, "--json"]);
    assert_eq!(empty["ignores"].as_array().unwrap().len(), 0);

    let added = ok_json(
        root,
        &[
            "text",
            "qa-ignore",
            &id,
            b1_id,
            p0,
            "source_script_leak",
            "--note",
            "刻意保留原文助词",
            "--json",
        ],
    );
    assert_eq!(added["removed"], false);
    assert_eq!(added["ignores"].as_array().unwrap().len(), 1);

    let report = ok_json(root, &["text", "qa-report", &id, "--json"]);
    assert_eq!(report["summary"]["total_issues"], 1);
    assert_eq!(report["summary"]["ignored_issues"], 1);
    assert_eq!(report["ignores"].as_array().unwrap().len(), 1);

    let removed = ok_json(
        root,
        &[
            "text",
            "qa-ignore",
            &id,
            b1_id,
            p0,
            "source_script_leak",
            "--remove",
            "--json",
        ],
    );
    assert_eq!(removed["removed"], true);
    assert_eq!(removed["ignores"].as_array().unwrap().len(), 0);

    let restored = ok_json(root, &["text", "qa-report", &id, "--json"]);
    assert_eq!(restored["summary"]["total_issues"], 2);
    assert_eq!(restored["summary"]["ignored_issues"], 0);
    no_court(root);
}
