use super::*;

#[test]
fn prepared_import_options_are_usage_errors_before_io() {
    let dir = TempDir::new("preview-usage");
    let root = dir.path();
    let cases: &[&[&str]] = &[
        &["preview"],
        &["preview", "id"],
        &["preview", "id", "a.md", "--ruby", "--ruby"],
        &[
            "preview",
            "id",
            "a.md",
            "--heading-level",
            "1",
            "--heading-level",
            "2",
        ],
        &["preview", "id", "a.md", "--heading-level", "3"],
        &["preview", "id", "a.md", "--heading-level"],
        &["preview", "id", "a.txt", "--text-paragraphs"],
        &["preview", "id", "a.txt", "--text-paragraphs", "invalid"],
        &[
            "preview",
            "id",
            "a.txt",
            "--text-paragraphs",
            "lines",
            "--text-paragraphs",
            "lines",
        ],
        &[
            "preview",
            "id",
            "a.txt",
            "--split-long-paragraphs",
            "--split-long-paragraphs",
        ],
        &["import", "id", "a.txt", "--text-paragraphs", "lines"],
        &["import", "id", "a.txt", "--split-long-paragraphs"],
        &["preview", "id", "a.md", "--chapter-title"],
        &["preview", "id", "a.md", "--chapter-title", "  "],
        &["preview", "id", "a.md", "--chapter-title", "--ruby"],
        &["preview", "id", "a.md", "--unknown"],
        &["preview", "id", "a.md", "--confirm", "abc"],
        &["import", "id", "a.txt", "--ruby"],
        &["import", "id", "a.txt", "--heading-level", "1"],
        &["import", "id", "a.txt", "--chapter-title", "章"],
        &["import", "id", "a.txt", "--confirm"],
        &["import", "id", "a.txt", "--confirm", ""],
        &["import", "id", "a.txt", "--confirm", "a", "--confirm", "b"],
    ];
    for case in cases {
        let mut args = vec!["text"];
        args.extend_from_slice(case);
        let out = ziyuan(root, &args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert!(tree_snapshot(root).is_empty());
}

#[test]
fn preview_is_read_only_and_confirmed_markdown_preserves_order_and_titles() {
    let dir = TempDir::new("preview-md");
    let root = dir.path();
    let id = init_json(root, "章序", "ja");
    dir.write("z.MD", "# 第一章\n\n｜漢字《かんじ》。\n");
    dir.write("a.MarkDown", "# 第二章\n\n次の朝。\n");
    let options = [
        "z.MD",
        "a.MarkDown",
        "--ruby",
        "--heading-level",
        "1",
        "--chapter-title",
        "先の章",
        "--chapter-title",
        "後の章",
    ];
    let mut args = vec!["text", "preview", &id];
    args.extend_from_slice(&options);
    let before = tree_snapshot(root);
    let out = ok(root, &args);
    let text = stdout(&out);
    for expected in [
        "先の章",
        "後の章",
        "原文字节范围",
        "段",
        "提示块",
        "预览指纹",
    ] {
        assert!(text.contains(expected), "{text}");
    }
    args.push("--json");
    let preview = ok_json(root, &args);
    assert_eq!(tree_snapshot(root), before);
    assert_eq!(preview["project"], id);
    assert_eq!(preview["options"]["parsing"]["ruby"], true);
    assert_eq!(preview["options"]["parsing"]["heading_level"], 1);
    assert_eq!(preview["chapters"][0]["source_name"], "z.MD");
    assert_eq!(preview["chapters"][1]["source_name"], "a.MarkDown");
    assert_eq!(preview["chapters"][0]["parsing"]["title"], "先の章");
    assert_eq!(preview["chapters"][1]["parsing"]["title"], "後の章");
    assert_eq!(preview["chapters"][0]["parsing"]["source_file"], 1);
    assert_eq!(preview["chapters"][1]["parsing"]["source_file"], 2);
    let fingerprint = preview["fingerprint"].as_str().unwrap();
    assert!(!fingerprint.is_empty());
    let mut import = vec!["text", "import", &id];
    import.extend_from_slice(&options);
    import.extend_from_slice(&["--confirm", fingerprint, "--json"]);
    let project = ok_json(root, &import);
    assert_import_matches_preview(&project, &preview);
    no_court(root);
}

#[test]
fn stale_preview_fails_without_import_and_fresh_preview_can_confirm() {
    let dir = TempDir::new("preview-stale");
    let root = dir.path();
    let id = init_json(root, "变化", "ja");
    dir.write("chapter.md", "# 章\n\n元の本文。\n");
    let preview = ok_json(root, &["text", "preview", &id, "chapter.md", "--json"]);
    dir.write("chapter.md", "# 章\n\n変わった本文。\n");
    let out = ziyuan(
        root,
        &[
            "text",
            "import",
            &id,
            "chapter.md",
            "--confirm",
            preview["fingerprint"].as_str().unwrap(),
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let project = ok_json(root, &["text", "show", &id, "--json"]);
    assert!(project["chapters"].as_array().unwrap().is_empty());
    let fresh = ok_json(root, &["text", "preview", &id, "chapter.md", "--json"]);
    assert_ne!(preview["fingerprint"], fresh["fingerprint"]);
    ok(
        root,
        &[
            "text",
            "import",
            &id,
            "chapter.md",
            "--confirm",
            fresh["fingerprint"].as_str().unwrap(),
        ],
    );
    no_court(root);
}

#[test]
fn plain_txt_keeps_legacy_bom_until_explicit_preview_confirmation() {
    let dir = TempDir::new("preview-bom");
    let root = dir.path();
    let original = "\u{feff}本文。\r\n";
    let path = dir.write("chapter.txt", original);
    let legacy_id = init_json(root, "旧解析", "ja");
    let legacy = ok_json(
        root,
        &["text", "import", &legacy_id, "chapter.txt", "--json"],
    );
    assert_eq!(
        legacy["chapters"][0]["paragraphs"][0]["text"],
        "\u{feff}本文。"
    );
    assert!(legacy["chapters"][0]["parsing"].is_null());
    let id = init_json(root, "新解析", "ja");
    let preview = ok_json(root, &["text", "preview", &id, "chapter.txt", "--json"]);
    assert_eq!(preview["chapters"][0]["paragraphs"][0]["text"], "本文。");
    let project = ok_json(
        root,
        &[
            "text",
            "import",
            &id,
            "chapter.txt",
            "--confirm",
            preview["fingerprint"].as_str().unwrap(),
            "--json",
        ],
    );
    assert_import_matches_preview(&project, &preview);
    assert_eq!(std::fs::read(path).unwrap(), original.as_bytes());
}

#[test]
fn preview_io_and_title_count_errors_use_runtime_exit_code() {
    let dir = TempDir::new("preview-errors");
    let root = dir.path();
    let id = init_json(root, "错误", "ja");
    assert_eq!(code(root, &["text", "preview", &id, "missing.md"]), Some(1));
    dir.write("chapter.md", "# 一\n\n本文。\n");
    assert_eq!(
        code(
            root,
            &[
                "text",
                "preview",
                &id,
                "chapter.md",
                "--chapter-title",
                "一",
                "--chapter-title",
                "二"
            ]
        ),
        Some(1)
    );
    assert_eq!(
        code(root, &["text", "preview", "missing-project", "chapter.md"]),
        Some(1)
    );
}

/// 用存好的提示块造一份同结构的候选译稿。

#[test]
fn japanese_project_init_import_show_check_round_trip() {
    let dir = TempDir::new("ja");
    let root = dir.path();
    let out = ok(root, &init_args("物語", "ja"));
    let text = stdout(&out);
    let id = text
        .split_whitespace()
        .find(|w| w.len() == 32 && w.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or_else(|| panic!("init 应打印项目 ID：{text}"))
        .to_owned();

    let original = "第一段です。\n\n第二段です。\n";
    let source = dir.write("ch1.txt", original);
    let out = ok(root, &["text", "import", &id, source.to_str().unwrap()]);
    assert!(stdout(&out).contains("c0001"), "{}", stdout(&out));
    assert_eq!(std::fs::read_to_string(&source).unwrap(), original);

    let out = ok(root, &["text", "show", &id]);
    let shown = stdout(&out);
    assert!(shown.contains("物語") && shown.contains("ja") && shown.contains("zh-CN"));
    assert!(shown.contains("c0001"), "{shown}");

    let project = ok_json(root, &["text", "show", &id, "--json"]);
    assert_eq!(project["id"], id.as_str());
    assert_eq!(project["metadata"]["source_language"], "ja");
    assert_eq!(project["metadata"]["target_language"], "zh-CN");
    let block = &project["chapters"][0]["blocks"][0];
    let candidate = dir.write(
        "candidate.json",
        &serde_json::to_string_pretty(&candidate_from(block)).unwrap(),
    );
    let before = std::fs::read(&candidate).unwrap();
    let out = ok(
        root,
        &[
            "text",
            "check",
            &id,
            "--candidate",
            candidate.to_str().unwrap(),
        ],
    );
    assert!(!stdout(&out).trim().is_empty());
    let report = ok_json(
        root,
        &[
            "text",
            "check",
            &id,
            "--candidate",
            candidate.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(report["valid"], true);
    assert_eq!(report["block_id"], block["block_id"]);
    assert_eq!(report["issues"], json!([]));
    assert_eq!(std::fs::read(&candidate).unwrap(), before);
    assert_eq!(std::fs::read_to_string(&source).unwrap(), original);
    no_court(root);
}

#[test]
fn english_project_with_optional_provenance_and_ordered_files() {
    let dir = TempDir::new("en");
    let root = dir.path();
    let mut args = init_args("Tale", "en");
    args.extend([
        "--author",
        "Someone",
        "--version",
        "rev-2",
        "--date",
        "2026-10-30",
        "--scope",
        "chapters 1-2",
        "--json",
    ]);
    let project = ok_json(root, &args);
    let id = project["id"].as_str().unwrap().to_owned();
    assert_eq!(project["metadata"]["provenance"]["author"], "Someone");
    assert_eq!(project["metadata"]["provenance"]["version"], "rev-2");
    assert_eq!(project["metadata"]["provenance"]["date"], "2026-10-30");
    assert_eq!(project["metadata"]["provenance"]["scope"], "chapters 1-2");
    assert_eq!(project["chapters"], json!([]));

    let second = dir.write("b-second.txt", "Second chapter.\n");
    let first = dir.write("a-first.txt", "First chapter.\n\nMore.\n");
    // 按命令行给出的顺序导入，而不是按文件名排序。
    let imported = ok_json(
        root,
        &[
            "text",
            "import",
            &id,
            second.to_str().unwrap(),
            first.to_str().unwrap(),
            "--json",
        ],
    );
    let chapters = imported["chapters"].as_array().unwrap();
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0]["id"], "c0001");
    assert_eq!(chapters[0]["source_name"], "b-second.txt");
    assert_eq!(chapters[1]["source_name"], "a-first.txt");

    // 只能导入一次。
    let again = ziyuan(root, &["text", "import", &id, first.to_str().unwrap()]);
    assert_eq!(again.status.code(), Some(1));
    let again = ziyuan(
        root,
        &["text", "import", &id, first.to_str().unwrap(), "--json"],
    );
    assert_eq!(again.status.code(), Some(1));
    assert!(again.stdout.is_empty());
    let shown = ok_json(root, &["--json", "text", "show", &id]);
    assert_eq!(shown["chapters"].as_array().unwrap().len(), 2);
    assert_eq!(
        std::fs::read_to_string(&first).unwrap(),
        "First chapter.\n\nMore.\n"
    );
    no_court(root);
}

#[test]
fn invalid_candidate_prints_report_and_exits_one() {
    let dir = TempDir::new("candidate");
    let root = dir.path();
    let id = init_json(root, "Tale", "en");
    let source = dir.write("one.txt", "Alpha.\n\nBeta.\n\nGamma.\n");
    ok(root, &["text", "import", &id, source.to_str().unwrap()]);
    let project = ok_json(root, &["text", "show", &id, "--json"]);
    let block = &project["chapters"][0]["blocks"][0];
    let block_id = block["block_id"].as_str().unwrap().to_owned();

    let mut candidate = candidate_from(block);
    candidate["paragraphs"].as_array_mut().unwrap().remove(1);
    let missing = dir.write("missing.json", &candidate.to_string());
    let out = ziyuan(
        root,
        &[
            "text",
            "check",
            &id,
            "--candidate",
            missing.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&out.stdout).expect("无效候选也输出报告");
    assert_eq!(report["valid"], false);
    assert_eq!(report["issues"][0]["kind"], "missing");
    let out = ziyuan(
        root,
        &[
            "text",
            "check",
            &id,
            "--candidate",
            missing.to_str().unwrap(),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout(&out).contains("missing") || stdout(&out).contains("缺少"));

    // 不是 JSON：无法推断提示块时为运行错误，不输出报告。
    let garbage = dir.write("garbage.json", "not json");
    let out = ziyuan(
        root,
        &[
            "text",
            "check",
            &id,
            "--candidate",
            garbage.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    // 显式给出提示块时，同一份坏候选得到 invalid_json 报告。
    let out = ziyuan(
        root,
        &[
            "text",
            "check",
            &id,
            "--candidate",
            garbage.to_str().unwrap(),
            "--block",
            &block_id,
            "--json",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["issues"][0]["kind"], "invalid_json");

    // 候选指向不存在的提示块、候选文件不存在：运行错误。
    let mut unknown = candidate_from(block);
    unknown["block_id"] = json!("c9999-b0001");
    let unknown = dir.write("unknown.json", &unknown.to_string());
    assert_eq!(
        code(
            root,
            &[
                "text",
                "check",
                &id,
                "--candidate",
                unknown.to_str().unwrap()
            ]
        ),
        Some(1)
    );
    let absent = root.join("absent.json");
    assert_eq!(
        code(
            root,
            &[
                "text",
                "check",
                &id,
                "--candidate",
                absent.to_str().unwrap()
            ]
        ),
        Some(1)
    );
    no_court(root);
}

#[test]
fn usage_errors_exit_two_and_runtime_errors_exit_one() {
    let dir = TempDir::new("errors");
    let root = dir.path();
    let usage: &[&[&str]] = &[
        &["text", "frobnicate"],
        &["text", "init"],
        &["text", "init", "--title", "T", "--language", "ja"],
        &[
            "text",
            "init",
            "--title",
            "T",
            "--language",
            "xx",
            "--source",
            "s",
            "--rights",
            "r",
        ],
        &[
            "text",
            "init",
            "--title",
            "T",
            "--language",
            "ja",
            "--source",
            "s",
            "--rights",
            "r",
            "--bogus",
            "x",
        ],
        &["text", "init", "--title"],
        &["text", "import"],
        &["text", "import", "0123456789abcdef0123456789abcdef"],
        &["text", "show"],
        &["text", "show", "a", "b"],
        &["text", "check", "0123456789abcdef0123456789abcdef"],
        &[
            "text",
            "check",
            "0123456789abcdef0123456789abcdef",
            "--candidate",
        ],
        &["text", "init", "--language", "fr", "--json"],
    ];
    for args in usage {
        assert_eq!(code(root, args), Some(2), "{args:?}");
    }
    let mut lang = init_args("T", "zh");
    lang.push("--json");
    assert_eq!(code(root, &lang), Some(2));

    let missing = "0123456789abcdef0123456789abcdef";
    let txt = dir.write("x.txt", "Body.\n");
    let runtime: Vec<Vec<&str>> = vec![
        vec!["text", "show", missing],
        vec!["text", "show", "not-an-id"],
        vec!["text", "show", missing, "--json"],
        vec!["text", "import", missing, txt.to_str().unwrap()],
        vec![
            "text",
            "check",
            missing,
            "--candidate",
            txt.to_str().unwrap(),
        ],
    ];
    for args in &runtime {
        let out = ziyuan(root, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }

    // 坏输入：非 TXT、空文本、非 UTF-8。
    let id = init_json(root, "T", "ja");
    let not_txt = dir.write("x.md", "Body.\n");
    let blank = dir.write("blank.txt", "\n  \n");
    let binary = root.join("bin.txt");
    std::fs::write(&binary, [0xff, 0xfe, 0x00]).unwrap();
    for bad in [&not_txt, &blank, &binary] {
        assert_eq!(
            code(root, &["text", "import", &id, bad.to_str().unwrap()]),
            Some(1),
            "{bad:?}"
        );
    }
    assert_eq!(
        ok_json(root, &["text", "show", &id, "--json"])["chapters"],
        json!([])
    );
    no_court(root);
}

#[test]
fn text_help_shows_usage_without_a_project() {
    let dir = TempDir::new("help");
    let root = dir.path();
    for args in [
        &["text"][..],
        &["text", "help"],
        &["text", "--help"],
        &["text", "check", "--help"],
    ] {
        let out = ok(root, args);
        let help = stdout(&out);
        for needle in [
            "text init",
            "text import",
            "text show",
            "text check",
            "--candidate",
            "text human submit",
            "text human approve",
            "text human finalize",
        ] {
            assert!(help.contains(needle), "{args:?} 缺少 {needle}：{help}");
        }
    }
    let help = stdout(&ok(root, &["help"]));
    assert!(help.contains("ziyuan text init"), "{help}");
    assert!(help.contains("ziyuan text human"), "{help}");
    let bash = stdout(&ok(root, &["completions", "bash"]));
    assert!(bash.contains("text"));
    assert!(!root.join(".ziyuan").exists());
}
