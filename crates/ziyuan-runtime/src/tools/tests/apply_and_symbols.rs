use super::*;

#[test]
fn relative_parent_of_strips_only_the_last_component() {
    assert_eq!(relative_parent_of("src/deep/a.rs"), "src/deep");
    assert_eq!(relative_parent_of("a.rs"), "");
    // 词法上的 `./` 也一并抹掉：受保护集合里的条目就是这个拼法。
    assert_eq!(relative_parent_of("./src/a.rs"), "src");
}

#[test]
fn apply_changes_sweeps_a_stale_temp_next_to_the_target() {
    let dir = workspace("sweep-stale");
    let project = dir.join("project");
    let stale = stale_temp(&project.join("src"));
    let applied = apply_changes_protected(
        &project,
        &[file_change("src/new.rs", "fn main() {}\n")],
        &BTreeSet::new(),
    )
    .unwrap();
    assert!(applied.problems.is_empty(), "{:?}", applied.problems);
    assert!(!stale.exists(), "写入前应清掉同目录的陈旧临时文件");
    assert_eq!(
        fs::read_to_string(project.join("src/new.rs")).unwrap(),
        "fn main() {}\n"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn apply_changes_keeps_a_protected_temp() {
    let dir = workspace("sweep-protected");
    let project = dir.join("project");
    let stale = stale_temp(&project.join("src"));
    // 同目录里再放一个不受保护的陈旧临时文件：它必须被删掉，否则“什么都没扫”
    // 也能让上面那条存活断言通过，用例就证明不了受保护集合真的在起作用。
    let doomed = stale_temp_named(
        &project.join("src"),
        ".ziyuan-tmp-2-2-2",
        "fedcba9876543210fedcba9876543210",
    );
    let protected: BTreeSet<String> = [format!("src/{}", temp_name(&stale))].into_iter().collect();
    apply_changes_protected(&project, &[file_change("src/new.rs", "x\n")], &protected).unwrap();
    assert!(stale.exists(), "受保护路径不得删除");
    assert!(!doomed.exists(), "不受保护的陈旧临时文件应被清掉");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn apply_changes_leaves_other_directories_alone() {
    let dir = workspace("sweep-other");
    let project = dir.join("project");
    let elsewhere = stale_temp(&project.join("docs"));
    // 工作区根（`project`）自己的陈旧临时文件：只有“扫根而不是扫父目录”才会碰到它。
    let at_root = stale_temp(&project);
    // 目标目录的下一层：`sweep_dir` 不递归，所以它也应当活下来。
    let nested_dir = project.join("src/nested");
    fs::create_dir_all(&nested_dir).unwrap();
    let nested = stale_temp(&nested_dir);
    apply_changes_protected(
        &project,
        &[file_change("src/new.rs", "x\n")],
        &BTreeSet::new(),
    )
    .unwrap();
    assert!(elsewhere.exists(), "自动清理只碰目标所在目录");
    assert!(at_root.exists(), "自动清理不扫工作区根");
    assert!(nested.exists(), "自动清理不递归子目录");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn apply_changes_labels_the_sweep_from_the_lexical_change_path() {
    let dir = workspace("sweep-deep");
    let project = dir.join("project");
    let deep = project.join("src/deep");
    fs::create_dir_all(&deep).unwrap();
    let stale = stale_temp(&deep);
    let doomed = stale_temp_named(
        &deep,
        ".ziyuan-tmp-3-3-3",
        "00112233445566778899aabbccddeeff",
    );
    // 恢复记录的写法：工作区相对、词法拼法，与 `src/deep/a.rs` 的父目录一致。
    let protected: BTreeSet<String> = [format!("src/deep/{}", temp_name(&stale))]
        .into_iter()
        .collect();
    apply_changes_protected(&project, &[file_change("src/deep/a.rs", "a\n")], &protected).unwrap();
    assert!(stale.exists(), "词法标签 src/deep 应与受保护条目对得上");
    assert!(!doomed.exists(), "同目录里不受保护的陈旧临时文件应被清掉");
    assert_eq!(fs::read_to_string(deep.join("a.rs")).unwrap(), "a\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn apply_changes_still_writes_when_the_sweep_finds_nothing() {
    let dir = workspace("sweep-clean");
    let project = dir.join("project");
    let applied = apply_changes_protected(
        &project,
        &[file_change("src/a.rs", "a\n")],
        &BTreeSet::new(),
    )
    .unwrap();
    assert!(applied.problems.is_empty());
    assert_eq!(fs::read_to_string(project.join("src/a.rs")).unwrap(), "a\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn apply_changes_still_writes_when_the_sweep_fails() {
    let dir = workspace("sweep-fails");
    let project = dir.join("project");
    let src = project.join("src");
    let stale = stale_temp(&src);
    // `write_all` 先把根与目标目录 canonicalize，扫描时的候选路径就是那个拼法
    // （Windows 上是 `\\?\` 前缀的 verbatim 路径），布防必须用同一拼法才对得上。
    let swept_dir = src.canonicalize().unwrap();
    let armed = swept_dir.join(stale.file_name().unwrap());
    // 真实的“删不掉”只在特定权限与文件系统下出现，所以用测试钩子注入一次确定
    // 的删除失败：清理诊断要进报告，写入必须照旧落地（自动清理绝不阻断写入）。
    let _armed = temp_cleanup::tests_hooks::arm_fail_remove(&armed);
    let applied = apply_changes_protected(
        &project,
        &[file_change("src/new.rs", "written anyway\n")],
        &BTreeSet::new(),
    )
    .expect("清理失败不得让写入失败");
    assert!(
        !applied.problems.is_empty(),
        "删除失败必须留一条诊断: {:?}",
        applied.problems
    );
    assert_eq!(
        applied.problems[0].path.parent(),
        Some(swept_dir.as_path()),
        "诊断必须指向本次写入所在目录的那个候选: {:?}",
        applied.problems
    );
    assert!(stale.exists(), "注入的是删除失败，候选应当还在");
    assert_eq!(
        fs::read_to_string(project.join("src/new.rs")).unwrap(),
        "written anyway\n",
        "清理失败后目标文件仍须写入新内容"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn plain_apply_changes_never_sweeps() {
    // 不掌握受保护集合的调用方不该顺手清理：宁可不删。
    let dir = workspace("sweep-plain");
    let project = dir.join("project");
    let stale = stale_temp(&project.join("src"));
    apply_changes(&project, &[file_change("src/new.rs", "x\n")]).unwrap();
    assert!(stale.exists(), "apply_changes 不做清理");
    assert!(project.join("src/new.rs").is_file());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn file_outline_and_find_symbols_respect_scope_denied_and_staged_files() {
    let dir = workspace("symbols");
    let root = dir.join("project");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("web")).unwrap();
    fs::create_dir_all(root.join("target")).unwrap();
    fs::write(
        root.join("src/lib.rs"),
        "// fn fake_in_comment() {}
pub struct Engine;
impl Engine {
pub fn boot(&self) {}
}
pub fn helper() {}
",
    )
    .unwrap();
    fs::write(
        root.join("web/app.mjs"),
        "export class Panel {
  render() {}
}
export function bootUi() {}
",
    )
    .unwrap();
    fs::write(
        root.join("target/gen.rs"),
        "pub fn generated_boot() {}
",
    )
    .unwrap();
    fs::write(
        root.join(".env"),
        "pub fn secret_boot() {}
",
    )
    .unwrap();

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
    let get = |name: &str| {
        sealed
            .tools
            .iter()
            .find(|t| t.spec().name == name)
            .expect(name)
    };

    // 1. file_outline 列出结构与方法，跳过注释；支持 kind 过滤。
    let outline = get("file_outline")
        .execute(r#"{"path":"src/lib.rs"}"#)
        .unwrap();
    assert!(
        outline.contains("Engine") && outline.contains("boot"),
        "{outline}"
    );
    assert!(!outline.contains("fake_in_comment"), "{outline}");
    let only_fn = get("file_outline")
        .execute(r#"{"path":"src/lib.rs","kind":"function"}"#)
        .unwrap();
    assert!(
        only_fn.contains("boot") && only_fn.contains("helper"),
        "{only_fn}"
    );
    assert!(!only_fn.contains("[struct]"), "{only_fn}");

    // 2. find_symbols 跳过 target 与 .env，支持 ignore_case、exact、path 过滤。
    let found = get("find_symbols")
        .execute(r#"{"query":"boot","ignore_case":true}"#)
        .unwrap();
    assert!(
        found.contains("src/lib.rs:4: [fn] impl Engine > boot"),
        "{found}"
    );
    assert!(found.contains("web/app.mjs:4: [fn] bootUi"), "{found}");
    assert!(
        !found.contains("generated_boot") && !found.contains("secret_boot"),
        "{found}"
    );

    let exact = get("find_symbols")
        .execute(r#"{"query":"boot","exact":true}"#)
        .unwrap();
    assert!(exact.contains("src/lib.rs:4:"), "{exact}");
    assert!(!exact.contains("bootUi"), "{exact}");

    // 3. 暂存新建文件对 file_outline 与 find_symbols 立即可见。
    get("write_file")
        .execute(r#"{"path":"src/extra.py","content":"def staged_boot():\n    return 1\n"}"#)
        .unwrap();
    let staged_outline = get("file_outline")
        .execute(r#"{"path":"src/extra.py"}"#)
        .unwrap();
    assert!(staged_outline.contains("staged_boot"), "{staged_outline}");
    let staged_found = get("find_symbols")
        .execute(r#"{"query":"staged_boot","path":"src"}"#)
        .unwrap();
    assert!(
        staged_found.contains("src/extra.py:1-2: [fn] staged_boot"),
        "{staged_found}"
    );
    assert!(outline.contains("3-5: [impl] Engine"), "{outline}");
    assert!(
        staged_outline.contains("1-2: [fn] staged_boot"),
        "{staged_outline}"
    );

    // 3b. read_file 支持 end_line 直接复用符号行号范围，且与 lines 互斥、校验边界。
    let impl_body = get("read_file")
        .execute(r#"{"path":"src/lib.rs","offset":3,"end_line":5}"#)
        .unwrap();
    assert!(
        impl_body.contains("〔第 3–5 行，共 6 行；后面还有〕"),
        "{impl_body}"
    );
    assert!(
        impl_body.contains("impl Engine") && impl_body.contains("pub fn boot"),
        "{impl_body}"
    );
    assert!(!impl_body.contains("pub fn helper"), "{impl_body}");
    let head = get("read_file")
        .execute(r#"{"path":"src/lib.rs","end_line":2}"#)
        .unwrap();
    assert!(head.contains("〔第 1–2 行，共 6 行；后面还有〕"), "{head}");
    assert!(
        get("read_file")
            .execute(r#"{"path":"src/lib.rs","offset":2,"lines":2,"end_line":4}"#)
            .is_err()
    );
    assert!(
        get("read_file")
            .execute(r#"{"path":"src/lib.rs","offset":5,"end_line":3}"#)
            .is_err()
    );
    assert!(
        get("read_file")
            .execute(r#"{"path":"src/lib.rs","end_line":0}"#)
            .is_err()
    );

    // 4. 越界与禁区拒绝。
    assert!(get("file_outline").execute(r#"{"path":".env"}"#).is_err());
    assert!(
        get("file_outline")
            .execute(r#"{"path":"../outside.rs"}"#)
            .is_err()
    );
    assert!(
        get("find_symbols")
            .execute(r#"{"query":"x","path":"target"}"#)
            .is_err()
    );

    let narrow = sealed_tools(
        &root,
        &seal(&[Capability::ReadFile, Capability::SearchCode], &["src"]),
        None,
    )
    .unwrap();
    let narrow_outline = narrow
        .tools
        .iter()
        .find(|t| t.spec().name == "file_outline")
        .unwrap();
    let narrow_find = narrow
        .tools
        .iter()
        .find(|t| t.spec().name == "find_symbols")
        .unwrap();
    assert!(narrow_outline.execute(r#"{"path":"web/app.mjs"}"#).is_err());
    let narrow_hits = narrow_find.execute(r#"{"query":"boot"}"#).unwrap();
    assert!(
        narrow_hits.contains("src/lib.rs") && !narrow_hits.contains("web/app.mjs"),
        "{narrow_hits}"
    );

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn replace_text_batch_edits_are_atomic_and_audit_redacts_edits() {
    let dir = workspace("batch-replace");
    let root = dir.join("project");
    fs::write(
        root.join("src/main.rs"),
        "fn alpha() -> i32 { 1 }\nfn beta() -> i32 { 2 }\nfn gamma() -> i32 { 3 }\n",
    )
    .unwrap();
    let seal = Seal {
        capabilities: [Capability::ReadFile, Capability::WriteFile].into(),
        scope: vec!["src".into()],
        mcp: Default::default(),
    };
    let sealed = sealed_tools(&root, &seal, None).unwrap();
    let find = |name: &str| sealed.tools.iter().find(|t| t.spec().name == name).unwrap();
    let replace = find("replace_text");

    let bad = serde_json::json!({
        "path": "src/main.rs",
        "edits": [
            {"old": "fn alpha() -> i32 { 1 }", "new": "fn alpha() -> i32 { 10 }"},
            {"old": "fn missing() {}", "new": "fn nope() {}"}
        ]
    })
    .to_string();
    let err = replace.execute(&bad).unwrap_err().to_string();
    assert!(err.contains("第 2 处补丁"), "{err}");
    assert!(sealed.changes().is_empty(), "失败批次不得留下半截改动");

    let mixed = serde_json::json!({
        "path": "src/main.rs",
        "old": "alpha",
        "new": "a",
        "edits": [{"old": "beta", "new": "b"}]
    })
    .to_string();
    assert!(replace.execute(&mixed).is_err());

    let ok = serde_json::json!({
        "path": "src/main.rs",
        "edits": [
            {"old": "fn alpha() -> i32 { 1 }", "new": "fn alpha() -> i32 { 10 }"},
            {"old": "fn gamma() -> i32 { 3 }", "new": "fn gamma() -> i32 { 30 }"}
        ]
    })
    .to_string();
    let out = replace.execute(&ok).unwrap();
    assert!(out.contains("替换 2 处"), "{out}");
    let changes = sealed.changes();
    assert_eq!(changes.len(), 1);
    assert!(!changes[0].deleted);
    assert!(changes[0].after.contains("10") && changes[0].after.contains("30"));

    let audited = audit_args("replace_text", &ok);
    assert!(!audited.contains("fn alpha()"), "{audited}");
    assert!(audited.contains("全文见奏本"), "{audited}");

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn delete_file_and_rename_file_stage_overlay_and_apply_cleanly() {
    let dir = workspace("delete-rename");
    let root = dir.join("project");
    fs::write(root.join("src/obsolete.rs"), "pub fn old() {}\n").unwrap();
    fs::write(root.join("src/moved.rs"), "pub fn stay() -> i32 { 7 }\n").unwrap();
    let seal = Seal {
        capabilities: [
            Capability::ReadFile,
            Capability::SearchCode,
            Capability::WriteFile,
        ]
        .into(),
        scope: vec!["src".into()],
        mcp: Default::default(),
    };
    let sealed = sealed_tools(&root, &seal, None).unwrap();
    let get = |name: &str| sealed.tools.iter().find(|t| t.spec().name == name).unwrap();

    assert!(get("delete_file").execute(r#"{"path":".env"}"#).is_err());
    assert!(
        get("rename_file")
            .execute(r#"{"from":"src/moved.rs","to":".env"}"#)
            .is_err()
    );

    get("delete_file")
        .execute(r#"{"path":"src/obsolete.rs"}"#)
        .unwrap();
    assert!(root.join("src/obsolete.rs").exists());
    assert!(
        get("read_file")
            .execute(r#"{"path":"src/obsolete.rs"}"#)
            .is_err()
    );
    assert!(
        get("file_outline")
            .execute(r#"{"path":"src/obsolete.rs"}"#)
            .is_err()
    );
    let listed = get("list_files").execute(r#"{}"#).unwrap();
    assert!(!listed.contains("obsolete.rs"), "{listed}");
    let searched = get("search_code").execute(r#"{"query":"fn old"}"#).unwrap();
    assert!(!searched.contains("obsolete.rs"), "{searched}");
    let syms = get("find_symbols").execute(r#"{"query":"old"}"#).unwrap();
    assert!(!syms.contains("obsolete.rs"), "{syms}");

    assert!(
        get("rename_file")
            .execute(r#"{"from":"src/moved.rs","to":"src/main.rs"}"#)
            .is_err()
    );
    get("rename_file")
        .execute(r#"{"from":"src/moved.rs","to":"src/renamed.rs"}"#)
        .unwrap();
    assert!(
        get("read_file")
            .execute(r#"{"path":"src/moved.rs"}"#)
            .is_err()
    );
    let renamed_text = get("read_file")
        .execute(r#"{"path":"src/renamed.rs"}"#)
        .unwrap();
    assert!(renamed_text.contains("fn stay()"), "{renamed_text}");

    get("write_file")
        .execute(r#"{"path":"src/temp.rs","content":"// temp\n"}"#)
        .unwrap();
    get("delete_file")
        .execute(r#"{"path":"src/temp.rs"}"#)
        .unwrap();

    let changes = sealed.changes();
    assert_eq!(changes.len(), 3, "{changes:?}");
    assert!(
        changes
            .iter()
            .any(|c| c.path == "src/obsolete.rs" && c.deleted)
    );
    assert!(
        changes
            .iter()
            .any(|c| c.path == "src/moved.rs" && c.deleted)
    );
    assert!(
        changes
            .iter()
            .any(|c| c.path == "src/renamed.rs" && !c.deleted && c.before.is_none())
    );

    apply_changes(&root, &changes).unwrap();
    assert!(!root.join("src/obsolete.rs").exists());
    assert!(!root.join("src/moved.rs").exists());
    assert_eq!(
        fs::read_to_string(root.join("src/renamed.rs")).unwrap(),
        "pub fn stay() -> i32 { 7 }\n"
    );
    assert_eq!(base_state(&root, &changes[0]).unwrap(), BaseState::Written);
    apply_changes(&root, &changes).unwrap();

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn test_presets_parse_and_enforce_strict_allowlist() {
    let presets = parse_test_presets(
        "check=cargo check --workspace; clippy = cargo clippy -- -D warnings\ntest=cargo test",
    )
    .unwrap();
    assert_eq!(presets.len(), 3);
    assert_eq!(presets["check"], "cargo check --workspace");
    assert_eq!(presets["clippy"], "cargo clippy -- -D warnings");
    assert_eq!(presets["test"], "cargo test");

    // 非法名称、缺命令、重复名均拒绝。
    assert!(parse_test_presets("bad name=cargo test").is_err());
    assert!(parse_test_presets("check=").is_err());
    assert!(parse_test_presets("no_equals").is_err());
    assert!(parse_test_presets("a=1;a=2").is_err());

    let dir = std::env::temp_dir().join(format!("ziyuan-preset-allowlist-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.txt"), "ok").unwrap();
    let sandbox = Arc::new(Sandbox::new(&dir, &[".".into()], Some("cargo test"), presets).unwrap());
    let runner = RunTests(sandbox);
    assert_eq!(runner.resolve_command(None).unwrap(), "cargo test");
    assert_eq!(
        runner.resolve_command(Some("check")).unwrap(),
        "cargo check --workspace"
    );
    assert_eq!(
        runner.resolve_command(Some("clippy")).unwrap(),
        "cargo clippy -- -D warnings"
    );
    let err = runner
        .resolve_command(Some("rm -rf /"))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("未知测试预设") && err.contains("check"),
        "{err}"
    );
    assert!(runner.resolve_command(Some("")).is_err());
    assert!(runner.spec().description.contains("check="));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn list_files_and_search_code_support_glob_regex_context_and_staged_new_files() {
    let dir = workspace("search-nav");
    let root = dir.join("project");
    fs::write(
        root.join("src/engine.rs"),
        "pub fn boot_alpha() {\n    let x = 1;\n    let y = 2;\n}\npub fn boot_beta() {}\n",
    )
    .unwrap();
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

    get("write_file")
        .execute(r#"{"path":"src/staged_mod.rs","content":"pub fn boot_gamma() {}\n"}"#)
        .unwrap();

    let rs_only = get("list_files").execute(r#"{"glob":"*.rs"}"#).unwrap();
    assert!(
        rs_only.contains("src/main.rs")
            && rs_only.contains("src/engine.rs")
            && rs_only.contains("src/staged_mod.rs")
            && !rs_only.contains("docs/a.md"),
        "{rs_only}"
    );
    let md_only = get("list_files")
        .execute(r#"{"glob":"docs/*.md"}"#)
        .unwrap();
    assert!(
        md_only.contains("docs/a.md") && !md_only.contains("src/main.rs"),
        "{md_only}"
    );
    assert!(get("list_files").execute(r#"{"glob":"*.[rs"}"#).is_err());

    let re_out = get("search_code")
        .execute(r#"{"query":"boot_(alpha|gamma)","regex":true,"glob":"src/*.rs"}"#)
        .unwrap();
    assert!(
        re_out.contains("src/engine.rs:1:")
            && re_out.contains("src/staged_mod.rs:1:")
            && !re_out.contains("boot_beta"),
        "{re_out}"
    );

    let ctx_out = get("search_code")
        .execute(r#"{"query":"let x = 1","path":"src/engine.rs","context_lines":1}"#)
        .unwrap();
    assert!(
        ctx_out.contains("src/engine.rs:1- pub fn boot_alpha() {")
            && ctx_out.contains("src/engine.rs:2:     let x = 1;")
            && ctx_out.contains("src/engine.rs:3-     let y = 2;"),
        "{ctx_out}"
    );

    assert!(
        get("search_code")
            .execute(r#"{"query":"[unclosed","regex":true}"#)
            .unwrap_err()
            .to_string()
            .contains("正则表达式无效")
    );
    assert!(
        get("search_code")
            .execute(r#"{"query":"boot","context_lines":6}"#)
            .is_err()
    );

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn find_references_skips_comments_strings_and_substrings_and_respects_scope_and_staged() {
    let dir = workspace("refs");
    let root = dir.join("project");
    fs::write(
        root.join("src/lib.rs"),
        "// compute() in comment\npub fn compute(v: i32) -> i32 {\n    let msg = \"compute() in string\";\n    let recompute = v + 1;\n    recompute\n}\n",
    )
    .unwrap();
    fs::write(
        root.join("src/caller.rs"),
        "use crate::compute;\npub fn run_all() -> i32 {\n    compute(42)\n}\n",
    )
    .unwrap();
    fs::write(
        root.join("docs/a.md"),
        "Mention compute in markdown prose.\n",
    )
    .unwrap();
    fs::write(root.join(".env"), "compute=secret\n").unwrap();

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

    let all = get("find_references")
        .execute(r#"{"symbol":"compute"}"#)
        .unwrap();
    assert!(all.contains("src/lib.rs:2 [定义]:"), "{all}");
    assert!(all.contains("src/caller.rs:1 [引用]:"), "{all}");
    assert!(all.contains("src/caller.rs:3 [引用]:"), "{all}");
    assert!(
        !all.contains("in comment")
            && !all.contains("in string")
            && !all.contains("recompute")
            && !all.contains("docs/a.md")
            && !all.contains(".env"),
        "{all}"
    );

    let refs_only = get("find_references")
        .execute(r#"{"symbol":"compute","include_definitions":false}"#)
        .unwrap();
    assert!(!refs_only.contains("[定义]"), "{refs_only}");
    assert!(refs_only.contains("src/caller.rs:3 [引用]:"), "{refs_only}");

    get("write_file")
        .execute(r#"{"path":"src/new_caller.rs","content":"pub fn extra() { compute(7); }\n"}"#)
        .unwrap();
    get("delete_file")
        .execute(r#"{"path":"src/caller.rs"}"#)
        .unwrap();
    let after_stage = get("find_references")
        .execute(r#"{"symbol":"compute","include_definitions":false}"#)
        .unwrap();
    assert!(
        after_stage.contains("src/new_caller.rs:1 [引用]:")
            && !after_stage.contains("src/caller.rs"),
        "{after_stage}"
    );

    assert!(
        get("find_references")
            .execute(r#"{"symbol":"bad name"}"#)
            .is_err()
    );
    assert!(
        get("find_references")
            .execute(r#"{"symbol":"compute","path":".env"}"#)
            .is_err()
    );

    fs::remove_dir_all(dir).unwrap();
}
