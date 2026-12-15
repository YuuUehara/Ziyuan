use super::*;

#[test]
fn notes_and_context_are_offline_and_json_round_trip() {
    let dir = TempDir::new("notes");
    let root = dir.path();
    let id = init_json(root, "Tale", "en");
    let note = ok_json(
        root,
        &[
            "note",
            "add",
            "--source",
            "moon",
            "--zh",
            "月亮",
            "--remark",
            "认可",
            "--project",
            &id,
            "--json",
        ],
    );
    let n = note["id"].as_str().unwrap();
    assert_eq!(note["kind"], "word");
    assert!(note["created"].is_u64());
    let listed = ok_json(
        root,
        &[
            "note",
            "list",
            "--project",
            &id,
            "--search",
            "MOON",
            "--kind",
            "word",
            "--json",
        ],
    );
    assert_eq!(listed, json!([note]));
    assert_eq!(ok_json(root, &["note", "show", n, "--json"]), note);
    assert_eq!(
        ok_json(root, &["note", "edit", n, "--remark", "", "--json"])["remark"],
        ""
    );
    let promoted = ok_json(root, &["note", "promote", n, "--project", &id, "--json"]);
    assert_eq!(promoted["added"], true);
    assert_eq!(promoted["requires_context_approval"], true);
    assert_eq!(
        ok_json(root, &["note", "promote", n, "--project", &id, "--json"])["added"],
        false
    );
    assert_eq!(
        ok_json(root, &["text", "context", "approve", &id, "--json"]),
        json!({"project":id,"version":1})
    );
    assert_eq!(ok_json(root, &["note", "remove", n, "--json"])["id"], n);
    assert_eq!(ok_json(root, &["note", "list", "--json"]), json!([]));
    no_court(root);
}

#[test]
fn translation_status_zhupi_and_queued_issuance() {
    let dir = TempDir::new("translation");
    let root = dir.path();
    let id = init_json(root, "Tale", "en");
    let source = dir.write("one.txt", "Alpha.\n\nBeta.\n");
    let p = ok_json(
        root,
        &["text", "import", &id, source.to_str().unwrap(), "--json"],
    );
    let b = p["chapters"][0]["blocks"][0]["block_id"].as_str().unwrap();
    let para = p["chapters"][0]["blocks"][0]["paragraphs"][0]["id"]
        .as_str()
        .unwrap();
    ok(root, &["text", "zhupi", &id, b, para, "平实一些"]);
    let z = ok_json(root, &["text", "zhupi", &id, b, para, "--show", "--json"]);
    assert_eq!(z["items"][para]["text"], "平实一些");
    assert_eq!(
        ok_json(root, &["text", "zhupi", &id, b, para, "--clear", "--json"])["version"],
        2
    );
    no_court(root);
    ok(root, &["init"]);
    let s = ok_json(root, &["text", "status", &id, "--json"]);
    assert_eq!(s[0]["state"]["state"], "not_started");
    let issued = ok_json(
        root,
        &["text", "translate", &id, b, "--dept", "works", "--json"],
    );
    assert!(issued["task"].is_u64());
    assert_eq!(
        ok_json(root, &["text", "status", &id, "--json"])[0]["state"]["state"],
        "running"
    );
    assert_eq!(
        ok_json(root, &["text", "resume", &id, "--yes", "--json"])["issued"],
        json!([])
    );
    for action in ["translate", "review", "revise", "finalize"] {
        assert_eq!(code(root, &["text", action, &id, b]), Some(1));
    }
}

#[test]
fn new_cli_usage_and_completions() {
    let dir = TempDir::new("new-usage");
    let root = dir.path();
    for args in [
        vec!["note", "add"],
        vec!["note", "add", "--source", "x", "--zh", "y", "--kind", "bad"],
        vec!["note", "list", "--search"],
        vec!["note", "show"],
        vec!["note", "edit", "id"],
        vec!["note", "promote", "id"],
        vec!["note", "remove", "id", "extra"],
        vec!["note", "list", "--kind", "word", "--kind", "passage"],
        vec!["text", "translate", "p"],
        vec!["text", "translate", "p", "b", "--dept", "rites"],
        vec!["text", "review", "p", "b", "extra"],
        vec!["text", "reopen", "p", "b"],
        vec!["text", "reopen", "p", "b", "--reason", ""],
        vec!["text", "resume", "p", "--yes", "--yes"],
        vec!["text", "context", "approve"],
        vec!["text", "zhupi", "p", "b", "para", "--clear", "text"],
        vec!["text", "memory", "search", "p"],
        vec!["text", "memory", "search", "p", "--query", ""],
        vec![
            "text", "memory", "search", "p", "--query", "x", "--limit", "0",
        ],
        vec![
            "text", "memory", "search", "p", "--query", "x", "--limit", "51",
        ],
        vec!["text", "memory", "build", "p", "--all"],
        vec!["text", "memory", "status", "p", "--project", "q"],
    ] {
        assert_eq!(code(root, &args), Some(2), "{args:?}");
    }
    assert!(stdout(&ok(root, &["note", "--help"])).contains("text context approve"));
    for shell in ["bash", "zsh", "fish"] {
        let c = stdout(&ok(root, &["completions", shell]));
        for word in [
            "note",
            "promote",
            "translate",
            "zhupi",
            "finalize",
            "resume",
            // 补全词取自 help.rs 的子命令清单：从任一清单里漏掉 `recovery` 都会在这里失败。
            "recovery",
            "human",
            "memory",
            "query",
        ] {
            assert!(c.contains(word), "{shell}: {word}");
        }
    }
}

#[test]
fn memory_cli_is_explicit_and_rebuilds_only_derived_data() {
    let dir = TempDir::new("memory");
    let root = dir.path();
    let project = init_json(root, "记忆库测试", "ja");
    dir.write("chapter.txt", "夜が明けた。\n\n風が止んだ。\n");
    ok(root, &["text", "import", &project, "chapter.txt"]);
    ok(root, &["init"]);
    let status = ok_json(root, &["text", "memory", "status", &project, "--json"]);
    assert_eq!(status["built"], false);
    assert_eq!(status["records"], 0);
    let disabled = ziyuan(
        root,
        &["text", "memory", "search", &project, "--query", "夜"],
    );
    assert_eq!(disabled.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&disabled.stderr).contains("ZIYUAN_MEMORY_PROVIDER"));
    assert!(!root.join(".ziyuan/memory/index.json").exists());

    let local = |args: &[&str]| {
        let mut command = Command::new(BIN);
        command.current_dir(root).args(args);
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("ZIYUAN_") {
                command.env_remove(key);
            }
        }
        let result = command
            .env("ZIYUAN_MEMORY_PROVIDER", "local")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice::<Value>(&result.stdout).unwrap()
    };
    let before = std::fs::read(root.join(".ziyuan/court.log")).unwrap();
    let built = local(&["text", "memory", "build", &project, "--json"]);
    assert_eq!(built["records"], 0, "未定稿不能收录");
    assert_eq!(built["skipped"].as_array().unwrap().len(), 1);
    let hits = local(&[
        "text", "memory", "search", &project, "--query", "夜", "--json",
    ]);
    assert!(hits["hits"].as_array().unwrap().is_empty());
    std::fs::remove_file(root.join(".ziyuan/memory/index.json")).unwrap();
    assert_eq!(
        local(&["text", "memory", "build", &project, "--json"])["records"],
        0
    );
    assert_eq!(
        std::fs::read(root.join(".ziyuan/court.log")).unwrap(),
        before
    );
    assert_eq!(
        std::fs::read_to_string(root.join("chapter.txt")).unwrap(),
        "夜が明けた。\n\n風が止んだ。\n"
    );
}

/// Read the short, regular-file USTAR entries emitted by the export archive writer.

#[test]
fn export_originals_preview_archive_order_and_no_overwrite() {
    let dir = TempDir::new("export-originals");
    let root = dir.path();
    let project = init_json(root, "原件", "ja");
    let first = "\u{feff}第一章。\r\n\r\n原文。\r\n";
    let second = "第二章。\n";
    dir.write("first.txt", first);
    dir.write("second.txt", second);
    let imported = ok_json(
        root,
        &[
            "text",
            "import",
            &project,
            "first.txt",
            "second.txt",
            "--json",
        ],
    );
    let before = tree_snapshot(root);
    let preview = ok_json(root, &["text", "export-originals", &project, "--json"]);
    assert_eq!(tree_snapshot(root), before, "JSON preview must not write");
    let text = ok(root, &["text", "export-originals", &project]);
    assert!(stdout(&text).contains("只读"));
    assert_eq!(tree_snapshot(root), before, "text preview must not write");
    let files = preview["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["size"], first.len());
    assert!(files.iter().all(|file| file.get("bytes").is_none()));
    assert!(preview["manifest"].is_object());
    let chapters = imported["chapters"].as_array().unwrap();
    let selected = ok_json(
        root,
        &[
            "text",
            "export-originals",
            &project,
            "--chapter",
            chapters[1]["id"].as_str().unwrap(),
            "--chapter",
            chapters[0]["id"].as_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(
        selected["files"], preview["files"],
        "selection uses project order"
    );
    let written = ok_json(
        root,
        &[
            "text",
            "export-originals",
            &project,
            "--output",
            "originals.tar",
            "--json",
        ],
    );
    assert_eq!(written["output"], "originals.tar");
    let archive = std::fs::read(root.join("originals.tar")).unwrap();
    let entries = export_tar_entries(&archive);
    for (index, expected) in [first, second].iter().enumerate() {
        let name = files[index]["name"].as_str().unwrap();
        let entry = entries.iter().find(|entry| entry.0 == name).unwrap();
        assert_eq!(entry.1, expected.as_bytes());
    }
    let manifest = entries
        .iter()
        .find(|entry| entry.0 == "manifest.json")
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&manifest.1).unwrap(),
        preview["manifest"]
    );
    assert_eq!(entries.len(), 3);
    let before_failure = tree_snapshot(root);
    for destination in [
        "originals.tar",
        "first.txt",
        "missing/export.tar",
        ".ziyuan/forbidden.tar",
    ] {
        assert_eq!(
            code(
                root,
                &[
                    "text",
                    "export-originals",
                    &project,
                    "--output",
                    destination
                ]
            ),
            Some(1)
        );
        assert_eq!(
            tree_snapshot(root),
            before_failure,
            "failed destination {destination}"
        );
    }
    // A fresh output invocation must recheck source integrity, not trust the preview.
    let original = imported["chapters"][0]["original_path"].as_str().unwrap();
    let project_dir = root.join(".ziyuan/text-projects").join(&project);
    std::fs::write(project_dir.join(original), "tampered").unwrap();
    assert_eq!(
        code(
            root,
            &[
                "text",
                "export-originals",
                &project,
                "--output",
                "stale.tar"
            ]
        ),
        Some(1)
    );
    assert!(!root.join("stale.tar").exists());
    no_court(root);
}

#[test]
fn export_usage_is_strict_and_finished_requires_court() {
    let dir = TempDir::new("export-usage");
    let root = dir.path();
    for action in ["export-originals", "export-finished"] {
        let before = tree_snapshot(root);
        for suffix in [
            vec![],
            vec![""],
            vec!["p", "--unknown", "x"],
            vec!["p", "--chapter"],
            vec!["p", "--chapter", " "],
            vec!["p", "--output", ""],
            vec!["p", "--output", "a", "--output", "b"],
            vec!["p", "extra"],
            vec!["p", "--format", "pdf"],
            vec!["p", "--layout", "wrong"],
            vec!["p", "--format", "txt", "--format", "md"],
            vec!["p", "--layout", "chapters", "--layout", "book"],
        ] {
            let mut args = vec!["text", action];
            args.extend(suffix);
            assert_eq!(code(root, &args), Some(2), "{args:?}");
        }
        assert_eq!(tree_snapshot(root), before);
    }
    for flag in ["--format", "--layout"] {
        let value = if flag == "--format" {
            "txt"
        } else {
            "chapters"
        };
        assert_eq!(
            code(root, &["text", "export-originals", "p", flag, value]),
            Some(2)
        );
    }
    let project = init_json(root, "未定稿", "ja");
    dir.write("chapter.txt", "原文。\n");
    let imported = ok_json(root, &["text", "import", &project, "chapter.txt", "--json"]);
    let chapter = imported["chapters"][0]["id"].as_str().unwrap();
    let before = tree_snapshot(root);
    assert_eq!(
        code(
            root,
            &[
                "text",
                "export-originals",
                &project,
                "--chapter",
                chapter,
                "--chapter",
                chapter
            ]
        ),
        Some(1)
    );
    for suffix in [
        vec![],
        vec!["--json"],
        vec![
            "--format",
            "md",
            "--layout",
            "book",
            "--output",
            "finished.tar",
        ],
    ] {
        let mut args = vec!["text", "export-finished", &project];
        args.extend(suffix);
        assert_eq!(code(root, &args), Some(1));
    }
    assert_eq!(tree_snapshot(root), before);
    no_court(root);
}

#[test]
fn selected_reference_flags_are_usage_errors_before_file_io() {
    let dir = TempDir::new("reference-usage");
    for args in [
        vec!["references", "preview", "p", "b"],
        vec![
            "references",
            "preview",
            "p",
            "b",
            "--kind",
            "review",
            "--selection",
            "missing.json",
        ],
        vec![
            "references",
            "preview",
            "p",
            "b",
            "--kind",
            "translate",
            "--kind",
            "revise",
            "--selection",
            "missing.json",
        ],
        vec![
            "references",
            "preview",
            "p",
            "b",
            "--kind",
            "translate",
            "--selection",
            "missing.json",
            "--unknown",
            "x",
        ],
        vec!["references", "show"],
        vec!["references", "show", "no-task"],
        vec!["references", "show", "1", "--kind", "translate"],
        vec!["translate", "p", "b", "--references", "missing.json"],
        vec![
            "revise",
            "p",
            "b",
            "--confirm",
            "fingerprint",
            "--submission",
            "id",
        ],
        vec![
            "translate",
            "p",
            "b",
            "--references",
            "missing.json",
            "--confirm",
            "fp",
            "--submission",
            "bad/id",
        ],
        vec![
            "revise",
            "p",
            "b",
            "--references",
            "missing.json",
            "--confirm",
            "fp",
            "--submission",
            "非ASCII",
        ],
        vec![
            "translate",
            "p",
            "b",
            "--references",
            "missing.json",
            "--confirm",
            "fp",
            "--submission",
            "id",
            "--submission",
            "id",
        ],
    ] {
        let mut command = vec!["text"];
        command.extend(args);
        assert_eq!(code(dir.path(), &command), Some(2), "{command:?}");
    }
    for submission in ["".to_owned(), "a".repeat(129)] {
        assert_eq!(
            code(
                dir.path(),
                &[
                    "text",
                    "translate",
                    "p",
                    "b",
                    "--references",
                    "missing.json",
                    "--confirm",
                    "fp",
                    "--submission",
                    &submission
                ]
            ),
            Some(2)
        );
    }
    assert!(stdout(&ok(dir.path(), &["text", "help"])).contains("authorized_projects"));
    no_court(dir.path());
}
