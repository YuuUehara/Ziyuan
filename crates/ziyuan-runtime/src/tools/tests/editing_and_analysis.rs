use super::*;

#[test]
fn replace_text_line_range_disambiguates_and_validates_bounds() {
    let dir = workspace("replace-range");
    let root = dir.join("project");
    fs::write(
        root.join("src/multi.rs"),
        "fn a() -> Result<(), ()> {\n    return Ok(());\n}\n\nfn b() -> Result<(), ()> {\n    return Ok(());\n}\n\nfn c() -> Result<(), ()> {\n    return Ok(());\n}\n",
    )
    .unwrap();
    let sealed = sealed_tools(
        &root,
        &seal(&[Capability::ReadFile, Capability::WriteFile], &["src"]),
        None,
    )
    .unwrap();
    let replace = sealed
        .tools
        .iter()
        .find(|t| t.spec().name == "replace_text")
        .unwrap();

    let ambig = replace
        .execute(r#"{"path":"src/multi.rs","old":"return Ok(());","new":"Ok(())"}"#)
        .unwrap_err()
        .to_string();
    assert!(
        ambig.contains("匹配到 3 处")
            && ambig.contains("第 2、6、10 行")
            && ambig.contains("start_line/end_line"),
        "{ambig}"
    );

    replace
        .execute(r#"{"path":"src/multi.rs","old":"return Ok(());","new":"Ok(())","start_line":5,"end_line":7}"#)
        .unwrap();
    let after_one = &sealed.changes()[0].after;
    assert_eq!(after_one.matches("return Ok(());").count(), 2);
    assert_eq!(after_one.matches("    Ok(())").count(), 1);
    assert!(after_one.contains("fn b() -> Result<(), ()> {\n    Ok(())\n}"));

    replace
        .execute(r#"{"path":"src/multi.rs","edits":[{"old":"return Ok(());","new":"Ok(()) // a","start_line":1,"end_line":3},{"old":"return Ok(());","new":"Ok(()) // c","start_line":9,"end_line":11}]}"#)
        .unwrap();
    let after_batch = &sealed.changes()[0].after;
    assert!(after_batch.contains("Ok(()) // a"));
    assert!(after_batch.contains("Ok(()) // c"));
    assert_eq!(after_batch.matches("return Ok(());").count(), 0);

    assert!(
        replace
            .execute(r#"{"path":"src/multi.rs","old":"fn a","new":"fn x","start_line":0}"#)
            .unwrap_err()
            .to_string()
            .contains("从 1 起")
    );
    assert!(
        replace
            .execute(
                r#"{"path":"src/multi.rs","old":"fn a","new":"fn x","start_line":5,"end_line":3}"#
            )
            .unwrap_err()
            .to_string()
            .contains("不能大于")
    );
    assert!(
        replace
            .execute(
                r#"{"path":"src/multi.rs","old":"fn a","new":"fn x","start_line":1,"end_line":999}"#
            )
            .unwrap_err()
            .to_string()
            .contains("超出文件总行数")
    );
    assert!(
        replace
            .execute(
                r#"{"path":"src/multi.rs","start_line":1,"edits":[{"old":"fn a","new":"fn x"}]}"#
            )
            .is_err()
    );

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn replace_text_missing_match_reports_outside_range_or_candidate_lines() {
    let dir = workspace("replace-diag");
    let root = dir.join("project");
    fs::write(
        root.join("src/diag.rs"),
        "fn alpha() {\n    let count = 1;\n}\nfn beta() {\n    let total_items = compute_sum(a, b);\n}\n",
    )
    .unwrap();
    let sealed = sealed_tools(
        &root,
        &seal(&[Capability::ReadFile, Capability::WriteFile], &["src"]),
        None,
    )
    .unwrap();
    let replace = sealed
        .tools
        .iter()
        .find(|t| t.spec().name == "replace_text")
        .unwrap();

    let outside = replace
        .execute(r#"{"path":"src/diag.rs","old":"let total_items = compute_sum(a, b);","new":"let total_items = 0;","start_line":1,"end_line":3}"#)
        .unwrap_err()
        .to_string();
    assert!(
        outside.contains("找不到要替换的文本") && outside.contains("第 5 行存在完全匹配"),
        "{outside}"
    );

    let near = replace
        .execute(r#"{"path":"src/diag.rs","old":"let total_items = compute_sum(a, c);","new":"let total_items = 0;"}"#)
        .unwrap_err()
        .to_string();
    assert!(
        near.contains("找不到要替换的文本")
            && near.contains("最接近的候选行")
            && near.contains("L5:     let total_items = compute_sum(a, b);"),
        "{near}"
    );

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn run_tests_cancels_inflight_command_promptly() {
    let dir = workspace("run-tests-cancel");
    let root = dir.join("project");
    #[cfg(windows)]
    let slow_cmd = "ping -n 15 127.0.0.1";
    #[cfg(not(windows))]
    let slow_cmd = "sleep 15";

    let sandbox =
        Arc::new(Sandbox::new(&root, &[".".to_owned()], Some(slow_cmd), BTreeMap::new()).unwrap());
    let tool = RunTests(sandbox);

    let already = AtomicBool::new(true);
    let early = tool
        .run_preset(None, crate::haoshe::Mode::Off, Some(&already))
        .unwrap_err()
        .to_string();
    assert!(early.contains("已取消"), "{early}");

    let flag = Arc::new(AtomicBool::new(false));
    let trigger = Arc::clone(&flag);
    let handle = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        trigger.store(true, Ordering::SeqCst);
    });
    let started = std::time::Instant::now();
    let err = tool
        .run_preset(None, crate::haoshe::Mode::Off, Some(&flag))
        .unwrap_err()
        .to_string();
    let elapsed = started.elapsed();
    handle.join().unwrap();
    assert!(err.contains("已取消"), "{err}");
    assert!(
        elapsed < Duration::from_secs(5),
        "取消传播过慢: {elapsed:?}"
    );

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn symbol_index_persists_invalidates_and_respects_staged_edits() {
    let dir = workspace("symbol-index-e2e");
    let root = dir.join("project");
    fs::create_dir_all(root.join(".ziyuan")).unwrap();
    fs::write(
        root.join("src/alpha.rs"),
        "pub fn alpha_calc(x: i32) -> i32 { x + 1 }\npub fn caller() -> i32 { alpha_calc(41) }\n",
    )
    .unwrap();
    fs::write(
        root.join("src/beta.rs"),
        "pub fn beta_only() -> i32 { 7 }\n",
    )
    .unwrap();

    let run_seal = seal(
        &[
            Capability::ReadFile,
            Capability::SearchCode,
            Capability::WriteFile,
        ],
        &["src"],
    );
    let sealed1 = sealed_tools(&root, &run_seal, None).unwrap();
    fn find_tool<'a>(sealed: &'a Sealed, name: &str) -> &'a dyn Tool {
        sealed
            .tools
            .iter()
            .find(|t| t.spec().name == name)
            .unwrap()
            .as_ref()
    }

    let outline1 = find_tool(&sealed1, "file_outline")
        .execute(r#"{"path":"src/alpha.rs"}"#)
        .unwrap();
    assert!(outline1.contains("alpha_calc"), "{outline1}");

    let syms1 = find_tool(&sealed1, "find_symbols")
        .execute(r#"{"query":"alpha_calc"}"#)
        .unwrap();
    assert!(syms1.contains("src/alpha.rs"), "{syms1}");

    let refs1 = find_tool(&sealed1, "find_references")
        .execute(r#"{"symbol":"alpha_calc"}"#)
        .unwrap();
    assert!(refs1.contains("[定义]"), "{refs1}");
    assert!(refs1.contains("[引用]"), "{refs1}");

    let cache_file = root.join(".ziyuan/index/symbols-v1.json");
    assert!(cache_file.exists(), "应持久化符号索引缓存");

    // 新建 Sandbox 命中磁盘缓存，结果应完全一致。
    let sealed2 = sealed_tools(&root, &run_seal, None).unwrap();
    let syms2 = find_tool(&sealed2, "find_symbols")
        .execute(r#"{"query":"alpha_calc"}"#)
        .unwrap();
    assert_eq!(syms1, syms2);
    let refs2 = find_tool(&sealed2, "find_references")
        .execute(r#"{"symbol":"alpha_calc"}"#)
        .unwrap();
    assert_eq!(refs1, refs2);

    // 磁盘文件修改（尺寸变化即刻失效），应反映新符号。
    fs::write(
        root.join("src/beta.rs"),
        "pub fn beta_only() -> i32 { 7 }\npub fn beta_fresh_symbol() -> i32 { alpha_calc(2) }\n",
    )
    .unwrap();
    let syms3 = find_tool(&sealed2, "find_symbols")
        .execute(r#"{"query":"beta_fresh_symbol"}"#)
        .unwrap();
    assert!(syms3.contains("beta_fresh_symbol"), "{syms3}");
    let refs3 = find_tool(&sealed2, "find_references")
        .execute(r#"{"symbol":"alpha_calc"}"#)
        .unwrap();
    assert!(refs3.contains("src/beta.rs"), "{refs3}");

    // 暂存改动优先于磁盘与缓存，且不污染磁盘缓存。
    find_tool(&sealed2, "write_file")
        .execute(r#"{"path":"src/alpha.rs","content":"pub fn staged_only_fn() -> i32 { 99 }\n"}"#)
        .unwrap();
    let staged_outline = find_tool(&sealed2, "file_outline")
        .execute(r#"{"path":"src/alpha.rs"}"#)
        .unwrap();
    assert!(
        staged_outline.contains("staged_only_fn"),
        "{staged_outline}"
    );
    assert!(!staged_outline.contains("alpha_calc"), "{staged_outline}");

    let sealed3 = sealed_tools(&root, &run_seal, None).unwrap();
    let disk_outline = find_tool(&sealed3, "file_outline")
        .execute(r#"{"path":"src/alpha.rs"}"#)
        .unwrap();
    assert!(disk_outline.contains("alpha_calc"), "{disk_outline}");
    assert!(!disk_outline.contains("staged_only_fn"), "{disk_outline}");

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn symbol_impact_summarizes_definitions_grouped_call_sites_and_staged_overlay() {
    let dir = workspace("symbol-impact");
    let root = dir.join("project");
    fs::create_dir_all(root.join("secret")).unwrap();
    fs::write(
        root.join("src/math.rs"),
        "/// compute_score helper\npub fn compute_score(x: i32) -> i32 {\n    x + 1\n}\n",
    )
    .unwrap();
    fs::write(
        root.join("src/caller.rs"),
        "use crate::math::compute_score;\n\npub fn run() -> i32 {\n    let a = compute_score(1);\n    // compute_score in comment\n    let label = \"compute_score\";\n    let _ = label;\n    a + compute_score_extra(2)\n}\n",
    )
    .unwrap();
    fs::write(
        root.join("secret/hidden.rs"),
        "pub fn nope() -> i32 { compute_score(99) }\n",
    )
    .unwrap();

    let seal = Seal {
        capabilities: [
            Capability::ReadFile,
            Capability::SearchCode,
            Capability::WriteFile,
        ]
        .into(),
        scope: vec!["src".into()],
        mcp: BTreeSet::new(),
    };
    let sealed = sealed_tools(&root, &seal, None).unwrap();
    let get = |name: &str| sealed.tools.iter().find(|t| t.spec().name == name).unwrap();
    let impact = get("symbol_impact");
    assert!(impact.is_read_only());

    let report = impact
        .execute(r#"{"symbol":"compute_score","kind":"fn","context_lines":1}"#)
        .unwrap();
    assert!(
        report.contains("〔符号影响面：`compute_score`〕"),
        "{report}"
    );
    assert!(
        report.contains("src/math.rs:2-4 [fn] compute_score"),
        "{report}"
    );
    assert!(report.contains("- src/caller.rs（共 2 处）"), "{report}");
    assert!(
        report.contains("4:     let a = compute_score(1);"),
        "{report}"
    );
    assert!(
        !report.contains("secret/hidden.rs"),
        "越界目录不可出现：{report}"
    );
    assert!(
        !report.contains("compute_score_extra"),
        "更长标识符不应作为匹配行：{report}"
    );
    assert!(
        report.contains(
            "定义 1 处（分布于 1 个文件）；调用／引用 2 处（分布于 1 个文件，已展示 2 处）"
        ),
        "{report}"
    );

    // 暂存新增调用点与删除文件均立即反映在影响面中。
    get("write_file")
        .execute(
            r#"{"path":"src/staged.rs","content":"pub fn extra() -> i32 {\n    compute_score(42)\n}\n"}"#,
        )
        .unwrap();
    let after_stage = impact
        .execute(r#"{"symbol":"compute_score","max_call_sites":2,"context_lines":0}"#)
        .unwrap();
    assert!(
        after_stage.contains("调用／引用 3 处（分布于 2 个文件，已展示 2 处）"),
        "{after_stage}"
    );
    assert!(
        after_stage.contains("其余 1 处调用／引用未列出"),
        "{after_stage}"
    );

    // kind 不匹配时不报定义，仍能看到调用点。
    let wrong_kind = impact
        .execute(r#"{"symbol":"compute_score","kind":"struct"}"#)
        .unwrap();
    assert!(wrong_kind.contains("（无匹配定义）"), "{wrong_kind}");
    assert!(wrong_kind.contains("src/caller.rs"), "{wrong_kind}");

    // 非法参数被拒绝。
    assert!(impact.execute(r#"{"symbol":"bad name"}"#).is_err());
    assert!(
        impact
            .execute(r#"{"symbol":"compute_score","max_call_sites":0}"#)
            .is_err()
    );
    assert!(
        impact
            .execute(r#"{"symbol":"compute_score","context_lines":4}"#)
            .is_err()
    );

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn staged_diff_and_revert_staged_preview_and_restore_disk_state() {
    let dir = workspace("staged-diff-revert");
    let root = dir.join("project");
    fs::create_dir_all(root.join("secret")).unwrap();
    fs::write(root.join("secret/key.txt"), "nope\n").unwrap();
    fs::write(
        root.join("src/calc.rs"),
        "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    )
    .unwrap();
    fs::write(root.join("src/drop_me.rs"), "pub fn old() {}\n").unwrap();

    let sealed = sealed_tools(
        &root,
        &seal(&[Capability::ReadFile, Capability::WriteFile], &["src"]),
        None,
    )
    .unwrap();
    let get = |name: &str| sealed.tools.iter().find(|t| t.spec().name == name).unwrap();
    assert!(get("staged_diff").is_read_only());
    assert!(!get("revert_staged").is_read_only());

    assert_eq!(
        get("staged_diff").execute(r#"{}"#).unwrap(),
        "当前暂存区无未呈报改动"
    );

    get("replace_text")
        .execute(r#"{"path":"src/calc.rs","old":"a + b","new":"a.saturating_add(b)"}"#)
        .unwrap();
    get("write_file")
        .execute(r#"{"path":"src/added.rs","content":"pub const VERSION: u32 = 1;\n"}"#)
        .unwrap();
    get("delete_file")
        .execute(r#"{"path":"src/drop_me.rs"}"#)
        .unwrap();

    let full_diff = get("staged_diff").execute(r#"{}"#).unwrap();
    assert!(
        full_diff.contains("〔暂存奏本预览：共 3 个文件，3 段，+2 -2〕"),
        "{full_diff}"
    );
    assert!(
        full_diff.contains("--- /dev/null\n+++ b/src/added.rs")
            && full_diff.contains("+pub const VERSION: u32 = 1;"),
        "{full_diff}"
    );
    assert!(
        full_diff.contains("--- a/src/calc.rs\n+++ b/src/calc.rs")
            && full_diff.contains("-    a + b")
            && full_diff.contains("+    a.saturating_add(b)"),
        "{full_diff}"
    );
    assert!(
        full_diff.contains("--- a/src/drop_me.rs\n+++ /dev/null")
            && full_diff.contains("-pub fn old() {}"),
        "{full_diff}"
    );

    let single_diff = get("staged_diff")
        .execute(r#"{"path":"src/calc.rs"}"#)
        .unwrap();
    assert!(
        single_diff.contains("共 1 个文件") && !single_diff.contains("added.rs"),
        "{single_diff}"
    );

    // 越界与禁区路径一律拒绝。
    assert!(
        get("staged_diff")
            .execute(r#"{"path":"secret/key.txt"}"#)
            .is_err()
    );
    assert!(get("staged_diff").execute(r#"{"path":".env"}"#).is_err());
    assert!(
        get("revert_staged")
            .execute(r#"{"path":"secret/key.txt"}"#)
            .is_err()
    );
    assert!(
        get("revert_staged")
            .execute(r#"{"path":"src/calc.rs","all":true}"#)
            .is_err()
    );
    assert!(get("revert_staged").execute(r#"{}"#).is_err());

    // 撤销单文件改动后，read_file 重新看到磁盘原文；已删文件恢复可读。
    let rev_calc = get("revert_staged")
        .execute(r#"{"path":"src/calc.rs"}"#)
        .unwrap();
    assert!(rev_calc.contains("已撤销 src/calc.rs"), "{rev_calc}");
    let calc_now = get("read_file")
        .execute(r#"{"path":"src/calc.rs"}"#)
        .unwrap();
    assert!(
        calc_now.contains("a + b") && !calc_now.contains("saturating_add"),
        "{calc_now}"
    );

    let rev_del = get("revert_staged")
        .execute(r#"{"path":"src/drop_me.rs"}"#)
        .unwrap();
    assert!(rev_del.contains("暂存删除"), "{rev_del}");
    assert_eq!(
        get("read_file")
            .execute(r#"{"path":"src/drop_me.rs"}"#)
            .unwrap(),
        "pub fn old() {}\n"
    );

    assert_eq!(sealed.changes().len(), 1);
    let rev_all = get("revert_staged").execute(r#"{"all":true}"#).unwrap();
    assert!(
        rev_all.contains("已撤销全部暂存改动") && rev_all.contains("src/added.rs"),
        "{rev_all}"
    );
    assert!(sealed.changes().is_empty());

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn replace_text_handles_crlf_files_without_mixed_line_endings_and_read_file_numbers_lines() {
    let dir = workspace("crlf-and-linenos");
    let root = dir.join("project");
    fs::write(
        root.join("src/win.bat"),
        "@echo off\r\nset MODE=debug\r\necho ready\r\n",
    )
    .unwrap();
    fs::write(
        root.join("src/dup_crlf.rs"),
        "fn a() {\r\n    let v = 1;\r\n}\r\nfn b() {\r\n    let v = 1;\r\n}\r\n",
    )
    .unwrap();

    let sealed = sealed_tools(
        &root,
        &seal(&[Capability::ReadFile, Capability::WriteFile], &["src"]),
        None,
    )
    .unwrap();
    let get = |name: &str| sealed.tools.iter().find(|t| t.spec().name == name).unwrap();

    // 默认不带 line_numbers 时原样返回字节，保持 100% 兼容。
    let raw = get("read_file")
        .execute(r#"{"path":"src/win.bat"}"#)
        .unwrap();
    assert_eq!(raw, "@echo off\r\nset MODE=debug\r\necho ready\r\n");

    // 开启 line_numbers=true 时返回精确 1 起始行号与窗口头。
    let numbered = get("read_file")
        .execute(r#"{"path":"src/dup_crlf.rs","offset":2,"end_line":5,"line_numbers":true}"#)
        .unwrap();
    assert!(numbered.contains("〔第 2–5 行，共 6 行"), "{numbered}");
    assert!(numbered.contains("2 |     let v = 1;\r\n"), "{numbered}");
    assert!(numbered.contains("4 | fn b() {\r\n"), "{numbered}");

    // 模型传入 LF 的多行 old/new 时，对唯一匹配的 CRLF 文件自动按 CRLF 精确替换并保留 CRLF 行尾。
    get("replace_text")
        .execute(
            r#"{"path":"src/win.bat","old":"set MODE=debug\necho ready","new":"set MODE=release\necho launched"}"#,
        )
        .unwrap();
    let updated = &sealed
        .changes()
        .into_iter()
        .find(|c| c.path == "src/win.bat")
        .unwrap()
        .after;
    assert_eq!(
        updated,
        "@echo off\r\nset MODE=release\r\necho launched\r\n"
    );

    // CRLF 下出现多处匹配时照常拒绝并报告具体行号，可用 start_line/end_line 唯一锚定。
    let ambig = get("replace_text")
        .execute(r#"{"path":"src/dup_crlf.rs","old":"fn a() {\n    let v = 1;","new":"fn a() {\n    let v = 2;"}"#)
        .is_ok();
    assert!(ambig, "唯一多行块应成功替换");

    let multi_err = get("replace_text")
        .execute(r#"{"path":"src/dup_crlf.rs","old":"{\n    let v =","new":"{\n    let w ="}"#)
        .unwrap_err()
        .to_string();
    assert!(multi_err.contains("匹配到 2 处"), "{multi_err}");

    let outside_err = get("replace_text")
        .execute(
            r#"{"path":"src/dup_crlf.rs","old":"fn b() {\n    let v = 1;","new":"fn b() {\n    let v = 9;","start_line":1,"end_line":3}"#,
        )
        .unwrap_err()
        .to_string();
    assert!(outside_err.contains("第 4 行存在完全匹配"), "{outside_err}");

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn staged_diff_stat_only_and_search_code_exclude_glob() {
    let dir = workspace("stat-and-exclude");
    let root = dir.join("project");
    fs::write(root.join("src/keep.rs"), "fn alpha_token() {}\n").unwrap();
    fs::write(root.join("src/skip_test.rs"), "fn alpha_token() {}\n").unwrap();
    fs::write(root.join("docs/guide.md"), "alpha_token in docs\n").unwrap();

    let sealed = sealed_tools(
        &root,
        &seal(
            &[
                Capability::ReadFile,
                Capability::SearchCode,
                Capability::WriteFile,
            ],
            &["."],
        ),
        None,
    )
    .unwrap();
    let get = |name: &str| sealed.tools.iter().find(|t| t.spec().name == name).unwrap();

    // search_code 传 exclude_glob 排除测试与文档，省略时与旧行为一致。
    let all_hits = get("search_code")
        .execute(r#"{"query":"alpha_token"}"#)
        .unwrap();
    assert!(all_hits.contains("src/keep.rs:1:"), "{all_hits}");
    assert!(all_hits.contains("src/skip_test.rs:1:"), "{all_hits}");
    assert!(all_hits.contains("docs/guide.md:1:"), "{all_hits}");

    let filtered = get("search_code")
        .execute(r#"{"query":"alpha_token","exclude_glob":"**/*_test.rs"}"#)
        .unwrap();
    assert!(filtered.contains("src/keep.rs:1:"), "{filtered}");
    assert!(!filtered.contains("src/skip_test.rs"), "{filtered}");
    assert!(filtered.contains("docs/guide.md:1:"), "{filtered}");

    let only_rs = get("search_code")
        .execute(r#"{"query":"alpha_token","glob":"*.rs","exclude_glob":"*_test.rs"}"#)
        .unwrap();
    assert!(only_rs.contains("src/keep.rs:1:"), "{only_rs}");
    assert!(!only_rs.contains("src/skip_test.rs"), "{only_rs}");
    assert!(!only_rs.contains("docs/guide.md"), "{only_rs}");

    assert!(
        get("search_code")
            .execute(r#"{"query":"alpha_token","exclude_glob":"  "}"#)
            .is_err()
    );

    // staged_diff stat_only=true 输出紧凑各文件统计，不含逐行 diff；默认仍输出完整 diff。
    get("write_file")
        .execute(r#"{"path":"src/keep.rs","content":"fn alpha_token() {}\nfn beta() {}\n"}"#)
        .unwrap();
    get("write_file")
        .execute(r#"{"path":"src/brand_new.rs","content":"pub const X: i32 = 1;\n"}"#)
        .unwrap();
    get("delete_file")
        .execute(r#"{"path":"src/skip_test.rs"}"#)
        .unwrap();

    let stat = get("staged_diff").execute(r#"{"stat_only":true}"#).unwrap();
    assert!(stat.starts_with("〔暂存奏本统计：共 3 个文件"), "{stat}");
    assert!(stat.contains("- src/brand_new.rs（新建"), "{stat}");
    assert!(stat.contains("- src/keep.rs（改写"), "{stat}");
    assert!(stat.contains("- src/skip_test.rs（删除"), "{stat}");
    assert!(
        !stat.contains("@@ "),
        "stat_only 不应展开 diff 正文：{stat}"
    );

    let full = get("staged_diff").execute(r#"{}"#).unwrap();
    assert!(full.contains("〔暂存奏本预览：共 3 个文件"), "{full}");
    assert!(full.contains("@@ "), "{full}");

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn batch_read_files_and_rank_code_respect_scope_staged_and_gitignore() {
    let dir = workspace("batch-rank");
    let root = dir.join("project");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(root.join(".gitignore"), "src/ignored.rs\n").unwrap();
    fs::write(
        root.join("src/auth.rs"),
        "pub fn issue_session() -> &'static str {\n    \"login-token\"\n}\n",
    )
    .unwrap();
    fs::write(
        root.join("src/ignored.rs"),
        "pub fn issue_session_ignored() {}\n",
    )
    .unwrap();
    fs::write(
        root.join("docs/notes.md"),
        "issue_session is a historical note, not executable code.\n",
    )
    .unwrap();
    fs::write(root.join(".env"), "SECRET_TOKEN=never-leak\n").unwrap();

    let s = seal(
        &[
            Capability::ReadFile,
            Capability::SearchCode,
            Capability::WriteFile,
        ],
        &["."],
    );
    let sealed = sealed_tools(&root, &s, None).unwrap();
    let get = |name: &str| sealed.tools.iter().find(|t| t.spec().name == name).unwrap();

    // 1. read_files 支持多文件与行号窗口，暂存改动优先，拒绝禁区 .env。
    get("write_file")
        .execute(r#"{"path":"src/staged_new.rs","content":"line1\nline2\nline3\n"}"#)
        .unwrap();
    let batch = get("read_files")
        .execute(r#"{"files":[{"path":"src/auth.rs","offset":1,"end_line":2},{"path":"src/staged_new.rs","offset":2,"lines":2}],"line_numbers":true}"#)
        .unwrap();
    assert!(batch.contains("=== [1/2] src/auth.rs ==="), "{batch}");
    assert!(batch.contains("1 | pub fn issue_session"), "{batch}");
    assert!(batch.contains("=== [2/2] src/staged_new.rs ==="), "{batch}");
    assert!(batch.contains("2 | line2"), "{batch}");
    assert!(batch.contains("3 | line3"), "{batch}");
    assert!(
        get("read_files")
            .execute(r#"{"files":[{"path":"src/auth.rs"},{"path":".env"}]}"#)
            .is_err()
    );
    assert!(get("read_files").execute(r#"{"files":[]}"#).is_err());

    // 2. rank_code 符号＋BM25 排序：可执行代码实现排在说明文档前，自然语言命中 auth.rs，默认尊重 .gitignore。
    let ranked = get("rank_code")
        .execute(r#"{"query":"where is the login credential issued"}"#)
        .unwrap();
    let first_line = ranked.lines().nth(1).unwrap_or("");
    assert!(first_line.starts_with("1. src/auth.rs:1 "), "{ranked}");
    assert!(!ranked.contains("src/ignored.rs"), "{ranked}");
    assert!(!ranked.contains(".env"), "{ranked}");

    let ambig = get("rank_code")
        .execute(r#"{"query":"issue_session"}"#)
        .unwrap();
    let auth_pos = ambig.find("src/auth.rs").expect("auth hit");
    let notes_pos = ambig.find("docs/notes.md").expect("notes hit");
    assert!(auth_pos < notes_pos, "实现应排在说明前：\n{ambig}");

    let with_ignored = get("rank_code")
        .execute(r#"{"query":"issue_session_ignored","respect_gitignore":false}"#)
        .unwrap();
    assert!(with_ignored.contains("src/ignored.rs"), "{with_ignored}");

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn write_file_advises_replace_text_only_when_overwriting_large_existing_files() {
    let dir = workspace("large-overwrite-hint");
    let root = dir.join("project");
    let big_body: String = (1..=90).map(|i| format!("let v{i} = {i};\n")).collect();
    fs::write(root.join("src/big.rs"), &big_body).unwrap();

    let s = seal(&[Capability::ReadFile, Capability::WriteFile], &["src"]);
    let write = tool(&root, &s, "write_file");

    let small_out = write
        .execute(r#"{"path":"src/main.rs","content":"fn main() {}\n"}"#)
        .unwrap();
    assert!(
        !small_out.contains("replace_text"),
        "小文件覆写不应附大文件提示：{small_out}"
    );

    let new_out = write
        .execute(r#"{"path":"src/new_file.rs","content":"fn added() {}\n"}"#)
        .unwrap();
    assert!(
        !new_out.contains("replace_text"),
        "新建文件不应附大文件提示：{new_out}"
    );

    let big_out = write
        .execute(r#"{"path":"src/big.rs","content":"fn replaced() {}\n"}"#)
        .unwrap();
    assert!(
        big_out.contains("原文件共 90 行") && big_out.contains("replace_text"),
        "大文件整篇覆写应附温和提示：{big_out}"
    );

    fs::remove_dir_all(dir).unwrap();
}
