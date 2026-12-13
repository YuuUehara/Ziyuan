use super::*;

#[test]
fn search_records_reports_precedents_with_handler_and_verdict() {
    let record = |id, edict: &str| Record {
        task: ziyuan_core::TaskId(id),
        department: ziyuan_core::Department::Works,
        edict: edict.into(),
        worker: ziyuan_core::AgentId(4),
        handler: "陈工".into(),
        summary: "回奏".repeat(400).into(),
        verdict: "采纳：好".into(),
    };
    let tool = record_search(Arc::new(vec![record(1, "检查除零"), record(2, "整理文档")]));
    let out = tool.execute(r#"{"query":"除零"}"#).unwrap();
    assert!(out.starts_with("#1 工部 承办 #4 陈工（采纳：好）\n诏令：检查除零\n回奏："));
    assert!(!out.contains("整理文档") && out.ends_with('…'), "{out}");
    assert_eq!(
        tool.execute(r#"{"query":"数据库"}"#).unwrap(),
        "实录中无相关前例"
    );
    assert!(tool.execute(r#"{"query":" "}"#).is_err());
}

#[test]
fn a_missing_file_scope_can_be_created_but_nothing_else_written() {
    let root = workspace("changelog");
    let project = root.join("project");
    let seal = Seal {
        capabilities: [Capability::ReadFile, Capability::WriteFile].into(),
        scope: vec!["CHANGELOG.md".into()],
        mcp: Default::default(),
    };
    let sealed = sealed_tools(&project, &seal, None).unwrap();
    let write = sealed
        .tools
        .iter()
        .find(|t| t.spec().name == "write_file")
        .unwrap();
    let read = sealed
        .tools
        .iter()
        .find(|t| t.spec().name == "read_file")
        .unwrap();
    assert!(
        read.execute(r#"{"path":"CHANGELOG.md"}"#).is_err(),
        "尚不存在"
    );
    write
        .execute(r##"{"path":"CHANGELOG.md","content":"# Changelog\n"}"##)
        .unwrap();
    assert!(
        write
            .execute(r#"{"path":"src/main.rs","content":"x"}"#)
            .is_err()
    );
    assert!(
        write
            .execute(r#"{"path":"CHANGELOG.md.bak","content":"x"}"#)
            .is_err()
    );
    let changes = sealed.changes();
    assert_eq!(
        (
            changes.len(),
            changes[0].path.as_str(),
            changes[0].before.clone()
        ),
        (1, "CHANGELOG.md", None)
    );
    assert!(!project.join("CHANGELOG.md").exists(), "只暂存，不落盘");
    // 只有 CHANGELOG.md 可以尚不存在。
    let other = Seal {
        scope: vec!["NEWS.md".into()],
        ..seal.clone()
    };
    assert!(sealed_tools(&project, &other, None).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn read_file_stays_inside_root_and_out_of_denied_paths() {
    let dir = workspace("read");
    let root = dir.join("project");
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.join("secret.txt"), root.join("link.txt")).unwrap();
    let read = tool(&root, &Seal::default(), "read_file");

    assert!(
        read.execute(r#"{"path":"src/main.rs"}"#)
            .unwrap()
            .contains("unsafe")
    );
    assert!(read.execute(r#"{"path":"target/gen.rs"}"#).is_ok());
    let outside = dir.join("secret.txt").display().to_string();
    // 符号链接只在 Unix 上建。
    for path in [
        "../secret.txt",
        outside.as_str(),
        "link.txt",
        ".env",
        ".ziyuan/court.log",
    ]
    .into_iter()
    .filter(|p| cfg!(unix) || *p != "link.txt")
    {
        let args = serde_json::json!({ "path": path }).to_string();
        let err = read.execute(&args).unwrap_err().to_string();
        assert!(err.contains("拒绝访问"), "{path}: {err}");
    }
    assert!(read.execute(r#"{"file":"src/main.rs"}"#).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn search_reports_locations_and_skips_denied_and_build_output() {
    let dir = workspace("search");
    let search = tool(&dir.join("project"), &Seal::default(), "search_code");
    assert_eq!(
        search.execute(r#"{"query":"unsafe"}"#).unwrap(),
        "docs/a.md:1: unsafe doc\nsrc/main.rs:2: unsafe { run() }"
    );
    assert_eq!(search.execute(r#"{"query":"nothing"}"#).unwrap(), "无匹配");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn read_window_reports_line_counts_and_refuses_denied_paths() {
    let dir = workspace("window");
    let root = dir.join("project");
    let read = tool(&root, &Seal::default(), "read_file");
    let window = read
        .execute(r#"{"path":"src/main.rs","offset":2,"lines":1}"#)
        .unwrap();
    assert!(
        window.starts_with("〔第 2–2 行，共 3 行；后面还有〕\n    unsafe { run() }\n"),
        "{window}"
    );
    let tail = read
        .execute(r#"{"path":"src/main.rs","offset":3}"#)
        .unwrap();
    assert!(tail.contains("已到末尾") && tail.contains("}\n"), "{tail}");
    assert!(
        read.execute(r#"{"path":"src/main.rs","offset":9}"#)
            .unwrap_err()
            .to_string()
            .contains("行号超出范围")
    );
    assert!(
        read.execute(r#"{"path":"src/main.rs","offset":0}"#)
            .is_err()
    );
    assert!(read.execute(r#"{"path":"src/main.rs","lines":0}"#).is_err());
    let err = read
        .execute(r#"{"path":".env","offset":1,"lines":1}"#)
        .unwrap_err()
        .to_string();
    assert!(err.contains("拒绝访问"), "{err}");
    let err = read
        .execute(r#"{"path":".ziyuan/court.log","lines":1}"#)
        .unwrap_err()
        .to_string();
    assert!(err.contains("拒绝访问"), "{err}");
    // 不给行窗口时仍是原来的全文，没有行数说明。
    assert_eq!(
        read.execute(r#"{"path":"docs/a.md"}"#).unwrap(),
        "unsafe doc\n"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn search_can_limit_directory_case_and_page_without_leaving_scope() {
    let dir = workspace("search-page");
    let root = dir.join("project");
    let search = tool(&root, &Seal::default(), "search_code");
    let page = search
        .execute(r#"{"query":"unsafe","path":"src","limit":1}"#)
        .unwrap();
    assert!(
        page.starts_with("〔第 1–1 条，共 1 条〕\nsrc/main.rs:2:"),
        "{page}"
    );
    assert!(!page.contains("docs/a.md"), "{page}");
    let folded = search
        .execute(r#"{"query":"UNSAFE","ignore_case":true,"path":"docs"}"#)
        .unwrap();
    assert!(folded.contains("docs/a.md:1:"), "{folded}");
    let next = search
        .execute(r#"{"query":"unsafe","offset":1,"limit":1}"#)
        .unwrap();
    assert!(
        next.contains("第 2–2 条") && next.contains("src/main.rs"),
        "{next}"
    );
    assert!(
        search
            .execute(r#"{"query":"unsafe","path":".env"}"#)
            .unwrap_err()
            .to_string()
            .contains("拒绝访问")
    );
    assert!(
        search
            .execute(r#"{"query":"unsafe","path":".ziyuan"}"#)
            .unwrap_err()
            .to_string()
            .contains("拒绝访问")
    );
    assert!(
        search
            .execute(r#"{"query":"unsafe","path":"target"}"#)
            .unwrap_err()
            .to_string()
            .contains("不搜索构建产物")
    );
    assert!(
        search
            .execute(r#"{"query":"unsafe","path":"../secret.txt"}"#)
            .is_err()
    );
    assert!(search.execute(r#"{"query":"unsafe","limit":0}"#).is_err());
    assert!(search.execute(r#"{"query":"unsafe","offset":-1}"#).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn replace_text_stages_one_unique_span_and_rejects_ambiguous_or_denied() {
    let dir = workspace("replace");
    let root = dir.join("project");
    let sealed = sealed_tools(
        &root,
        &seal(&[Capability::ReadFile, Capability::WriteFile], &["src"]),
        None,
    )
    .unwrap();
    let find = |name: &str| sealed.tools.iter().find(|t| t.spec().name == name).unwrap();
    let replace = find("replace_text");
    replace
        .execute(r#"{"path":"src/main.rs","old":"unsafe { run() }","new":"run()"}"#)
        .unwrap();
    let read = find("read_file");
    assert!(
        read.execute(r#"{"path":"src/main.rs"}"#)
            .unwrap()
            .contains("run()")
    );
    assert!(
        !read
            .execute(r#"{"path":"src/main.rs"}"#)
            .unwrap()
            .contains("unsafe")
    );
    let changes = sealed.changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, "src/main.rs");
    assert!(changes[0].before.as_deref().unwrap().contains("unsafe"));
    assert!(changes[0].after.contains("    run()\n"));
    assert_eq!(
        fs::read_to_string(root.join("src/main.rs")).unwrap(),
        "fn main() {\n    unsafe { run() }\n}\n"
    );
    let err = replace
        .execute(r#"{"path":"src/main.rs","old":"n","new":"N"}"#)
        .unwrap_err()
        .to_string();
    assert!(err.contains("须唯一"), "{err}");
    assert!(
        replace
            .execute(r#"{"path":"src/main.rs","old":"不存在的句子","new":"x"}"#)
            .unwrap_err()
            .to_string()
            .contains("找不到")
    );
    assert!(
        replace
            .execute(r#"{"path":".env","old":"unsafe","new":"x"}"#)
            .unwrap_err()
            .to_string()
            .contains("拒绝访问")
    );
    // 新旧相同或 old 为空，也不能绕过禁区和越界。
    for args in [
        r#"{"path":".env","old":"unsafe","new":"unsafe"}"#,
        r#"{"path":".env","old":"","new":""}"#,
        r#"{"path":"../secret.txt","old":"outside","new":"outside"}"#,
        r#"{"path":"../secret.txt","old":"","new":"x"}"#,
    ] {
        let err = replace.execute(args).unwrap_err().to_string();
        assert!(err.contains("拒绝访问"), "{args}: {err}");
        assert!(!err.contains("未写入暂存"), "{args}: {err}");
    }
    assert_eq!(sealed.changes().len(), 1);
    assert!(
        replace
            .execute(r#"{"path":"docs/a.md","old":"unsafe","new":"x"}"#)
            .unwrap_err()
            .to_string()
            .contains("拒绝访问")
    );
    assert!(
        replace
            .execute(r#"{"path":"src/missing.rs","old":"a","new":"b"}"#)
            .is_err()
    );
    let readonly = sealed_tools(&root, &Seal::default(), None).unwrap();
    assert!(
        !readonly
            .tools
            .iter()
            .any(|tool| tool.spec().name == "replace_text")
    );
    let audited = audit_args(
        "replace_text",
        r#"{"path":"src/main.rs","old":"unsafe { run() }","new":"run()"}"#,
    );
    assert!(!audited.contains("unsafe { run() }"), "{audited}");
    assert!(audited.contains("全文见奏本"), "{audited}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn run_tests_keeps_cargo_failure_names_when_the_assertion_is_not_in_the_tail() {
    let dir = workspace("cargo-fail");
    let root = dir.join("project");
    let mut log = "noise\n".repeat(400);
    log.push_str(
        "thread 'tests::foo' panicked at src/lib.rs:4:5:\n\
         assertion `left == right` failed\n  left: 1\n right: 2\n\n",
    );
    log.push_str(&"padding\n".repeat(2000));
    log.push_str(
        "failures:\n    tests::foo\n\n\
         test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n",
    );
    fs::write(root.join("fixture.txt"), log).unwrap();
    let show = if cfg!(windows) {
        "type fixture.txt & exit /b 1"
    } else {
        "cat fixture.txt; exit 1"
    };
    let sealed = sealed_tools(&root, &seal(&[Capability::RunTests], &["."]), Some(show)).unwrap();
    let result = sealed.tools[0].execute("{}");
    let output = match result {
        Err(error)
            if error
                .downcast_ref::<crate::haoshe::SandboxUnavailable>()
                .is_some() =>
        {
            RunTests(sealed.sandbox.clone())
                .run(crate::haoshe::Mode::Off)
                .unwrap_err()
                .to_string()
        }
        other => other.unwrap_err().to_string(),
    };
    let (head, note) = output
        .split_once("〔失败测试〕")
        .unwrap_or_else(|| panic!("应附上失败测试名：{output}"));
    assert!(head.contains("未通过"), "{head}");
    assert!(
        !head.contains("left == right"),
        "断言不在输出末尾时仍须单独摘出：{head}"
    );
    assert!(note.contains("- tests::foo"), "{note}");
    assert!(note.contains("left == right"), "{note}");
    // 非 cargo 的失败仍只给末尾，供都察院按工具成败判断。
    let other = sealed_tools(
        &root,
        &seal(&[Capability::RunTests], &["."]),
        Some("exit 3"),
    )
    .unwrap();
    let output = match other.tools[0].execute("{}") {
        Err(error)
            if error
                .downcast_ref::<crate::haoshe::SandboxUnavailable>()
                .is_some() =>
        {
            RunTests(other.sandbox.clone())
                .run(crate::haoshe::Mode::Off)
                .unwrap_err()
                .to_string()
        }
        other => other.unwrap_err().to_string(),
    };
    assert!(output.contains("未通过（退出码 3）"), "{output}");
    assert!(!output.contains("〔失败测试〕"), "{output}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn list_files_shows_scope_and_staged_files_but_not_denied_or_build_output() {
    let dir = workspace("list");
    let root = dir.join("project");
    let sealed = sealed_tools(
        &root,
        &seal(&[Capability::ReadFile, Capability::WriteFile], &["."]),
        None,
    )
    .unwrap();
    let find = |name: &str| sealed.tools.iter().find(|t| t.spec().name == name).unwrap();
    let list = find("list_files");
    assert_eq!(
        list.execute("{}").unwrap(),
        "docs/a.md（11 字节）\nsrc/main.rs（35 字节）"
    );
    // 暂存的新文件也列出，并注明尚未落盘。
    find("write_file")
        .execute(r#"{"path":"src/new.rs","content":"x"}"#)
        .unwrap();
    assert_eq!(
        list.execute(r#"{"path":"src"}"#).unwrap(),
        "src/main.rs（35 字节）\nsrc/new.rs（暂存新建，1 字节）"
    );
    for path in [".ziyuan", "..", "target/../../secret.txt"] {
        let args = serde_json::json!({ "path": path }).to_string();
        assert!(list.execute(&args).is_err(), "{path}");
    }
    // 范围之外的目录不可列。
    let narrow = tool(
        &root,
        &seal(&[Capability::ReadFile], &["src"]),
        "list_files",
    );
    assert_eq!(narrow.execute("{}").unwrap(), "src/main.rs（35 字节）");
    assert!(narrow.execute(r#"{"path":"docs"}"#).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn seal_limits_tools_and_scope() {
    let dir = workspace("seal");
    let root = dir.join("project");
    let only_read = sealed_tools(&root, &seal(&[Capability::ReadFile], &["src"]), None)
        .unwrap()
        .tools;
    let names: Vec<_> = only_read.iter().map(|t| t.spec().name).collect();
    assert_eq!(
        names,
        [
            "read_file",
            "read_files",
            "read_symbol",
            "list_files",
            "file_outline",
            "vcs_status",
            "vcs_diff",
            "vcs_log",
            "vcs_blame"
        ]
    );
    assert!(only_read[0].execute(r#"{"path":"src/main.rs"}"#).is_ok());
    let err = only_read[0]
        .execute(r#"{"path":"docs/a.md"}"#)
        .unwrap_err()
        .to_string();
    assert!(err.contains("拒绝访问"), "{err}");

    // 重叠的范围合并，结果不重复；单个文件也可作为范围。
    let search = tool(
        &root,
        &seal(&[Capability::SearchCode], &["src/main.rs", "src", "./src"]),
        "search_code",
    );
    assert_eq!(
        search.execute(r#"{"query":"unsafe"}"#).unwrap(),
        "src/main.rs:2: unsafe { run() }"
    );

    assert!(
        sealed_tools(&root, &seal(&[], &["."]), None)
            .unwrap()
            .tools
            .is_empty()
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(&dir, root.join("up")).unwrap();
    for bad in [".ziyuan", "missing", "up"] {
        assert!(
            sealed_tools(&root, &seal(&Capability::ALL, &[bad]), None).is_err(),
            "{bad}"
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn writes_are_staged_tested_in_a_copy_and_applied_only_without_conflicts() {
    let dir = workspace("write");
    let root = dir.join("project");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&dir, root.join("src/up")).unwrap();
    #[cfg(not(windows))]
    let check = "grep -q staged src/main.rs && test -f src/new/a.rs && test ! -e .env && test ! -d .ziyuan && echo COPY-OK";
    // cmd 的 echo 按本地代码页输出，标记用 ASCII。
    // 不使用 `>nul`：Windows Server 默认不对 AppContainer 开放 \Device\Null 写权限。
    #[cfg(windows)]
    let check = r"findstr /c:staged src\main.rs && if exist src\new\a.rs if not exist .env if not exist .ziyuan echo COPY-OK";
    let sealed = sealed_tools(&root, &seal(&Capability::ALL, &["src"]), Some(check)).unwrap();
    let find = |name: &str| sealed.tools.iter().find(|t| t.spec().name == name).unwrap();
    let (write, read, test) = (find("write_file"), find("read_file"), find("run_tests"));

    let original = fs::read_to_string(root.join("src/main.rs")).unwrap();
    write
        .execute(r#"{"path":"src/main.rs","content":"staged"}"#)
        .unwrap();
    write
        .execute(r#"{"path":"./src/new/a.rs","content":"新"}"#)
        .unwrap();
    // 暂存只在工具内可见，项目文件不变。
    assert_eq!(read.execute(r#"{"path":"src/main.rs"}"#).unwrap(), "staged");
    assert_eq!(read.execute(r#"{"path":"src/new/a.rs"}"#).unwrap(), "新");
    assert_eq!(
        fs::read_to_string(root.join("src/main.rs")).unwrap(),
        original
    );
    assert!(!root.join("src/new").exists());
    for path in [
        "docs/a.md",
        "../secret.txt",
        "src/up/secret.txt",
        "src",
        ".env",
    ]
    .into_iter()
    .filter(|p| cfg!(unix) || *p != "src/up/secret.txt")
    {
        let args = serde_json::json!({ "path": path, "content": "x" }).to_string();
        assert!(write.execute(&args).is_err(), "{path}");
    }

    // 本机没有号舍（或 Windows 外部 CARGO_TARGET_DIR 被 W2 策略拒绝）时 run_tests 返回 SandboxUnavailable；
    // 副本的内容改以 off 照常运行来核对。
    let run_tests = |sealed: &Sealed, tool: &dyn Tool| {
        let result = tool.execute("{}");
        let unavailable = (!crate::haoshe::shell_sandbox_available()
            || (cfg!(windows) && std::env::var_os("CARGO_TARGET_DIR").is_some()))
            && crate::haoshe::Mode::from_env().unwrap() != crate::haoshe::Mode::Off;
        if !unavailable {
            return result;
        }
        let error = result.unwrap_err();
        assert!(
            error
                .downcast_ref::<crate::haoshe::SandboxUnavailable>()
                .is_some(),
            "{error}"
        );
        RunTests(sealed.sandbox.clone()).run(crate::haoshe::Mode::Off)
    };
    let output = run_tests(&sealed, test.as_ref()).unwrap();
    assert!(
        output.contains("通过（退出码 0）") && output.contains("COPY-OK"),
        "{output}"
    );
    let failing = sealed_tools(
        &root,
        &seal(&[Capability::RunTests], &["."]),
        Some("exit 3"),
    )
    .unwrap();
    let output = run_tests(&failing, failing.tools[0].as_ref())
        .unwrap_err()
        .to_string();
    assert!(output.contains("未通过（退出码 3）"), "{output}");
    let unset = sealed_tools(&root, &seal(&[Capability::RunTests], &["."]), None).unwrap();
    assert!(unset.tools[0].execute("{}").is_err());

    let changes = sealed.changes();
    let summary: Vec<_> = changes
        .iter()
        .map(|c| (c.path.as_str(), c.before.as_deref()))
        .collect();
    assert_eq!(
        summary,
        [
            ("src/main.rs", Some(original.as_str())),
            ("src/new/a.rs", None)
        ]
    );
    // 呈报后文件被他人改动：一处也不写。
    fs::write(root.join("src/main.rs"), "他人改动").unwrap();
    let err = apply_changes(&root, &changes).unwrap_err().to_string();
    assert!(err.contains("已被改动"), "{err}");
    assert!(!root.join("src/new").exists());
    fs::write(root.join("src/main.rs"), &original).unwrap();
    apply_changes(&root, &changes).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("src/main.rs")).unwrap(),
        "staged"
    );
    assert_eq!(fs::read_to_string(root.join("src/new/a.rs")).unwrap(), "新");
    // 写到一半中断（main.rs 已写、a.rs 未写）后重试：续写未写的，已写的不动。
    fs::remove_file(root.join("src/new/a.rs")).unwrap();
    apply_changes(&root, &changes).unwrap();
    assert_eq!(fs::read_to_string(root.join("src/new/a.rs")).unwrap(), "新");
    // 全部已写完：再落盘一次什么也不改，也不报错。
    apply_changes(&root, &changes).unwrap();
    assert_eq!(base_state(&root, &changes[0]).unwrap(), BaseState::Written);
    // 逐字节比较：只把行尾改成 CRLF 也算被改动；改成非 UTF-8 内容同样拒绝。
    let crlf = FileChange {
        path: "src/main.rs".into(),
        before: Some("a\nb\n".into()),
        after: "a\nB\n".into(),
        deleted: false,
    };
    fs::write(root.join("src/main.rs"), "a\r\nb\r\n").unwrap();
    assert_eq!(base_state(&root, &crlf).unwrap(), BaseState::Changed);
    fs::write(root.join("src/main.rs"), [0xff, 0xfe, 0]).unwrap();
    assert_eq!(base_state(&root, &crlf).unwrap(), BaseState::Changed);
    let err = apply_changes(&root, std::slice::from_ref(&crlf))
        .unwrap_err()
        .to_string();
    assert!(err.contains("已被改动"), "{err}");
    fs::write(root.join("src/main.rs"), "a\nb\n").unwrap();
    assert_eq!(base_state(&root, &crlf).unwrap(), BaseState::Original);
    // 事件簿被篡改成越界路径时同样拒绝。
    let evil = [FileChange {
        path: "../evil".into(),
        before: None,
        after: String::new(),
        deleted: false,
    }];
    assert!(apply_changes(&root, &evil).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_failed_write_mid_batch_keeps_later_targets_untouched_and_retry_completes() {
    use replace::faults::{Faults, install};
    let dir = workspace("partial-batch");
    let root = dir.join("project");
    let original = fs::read_to_string(root.join("src/main.rs")).unwrap();
    let changes = [
        FileChange {
            path: "src/main.rs".into(),
            before: Some(original.clone()),
            after: "first".into(),
            deleted: false,
        },
        FileChange {
            path: "src/new/b.rs".into(),
            before: None,
            after: "second file content".into(),
            deleted: false,
        },
    ];
    {
        let _guard = install(Faults {
            skip_calls: 1,
            partial_write: true,
            ..Faults::default()
        });
        let err = apply_changes(&root, &changes).unwrap_err().to_string();
        assert!(err.contains("injected"), "{err}");
    }
    assert_eq!(
        fs::read_to_string(root.join("src/main.rs")).unwrap(),
        "first"
    );
    assert!(!root.join("src/new/b.rs").exists());
    let leftovers = |sub: &str| fs::read_dir(root.join(sub)).map_or(0, |d| d.count());
    assert_eq!((leftovers("src"), leftovers("src/new")), (2, 0));
    assert_eq!(base_state(&root, &changes[0]).unwrap(), BaseState::Written);
    assert_eq!(base_state(&root, &changes[1]).unwrap(), BaseState::Original);
    apply_changes(&root, &changes).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("src/main.rs")).unwrap(),
        "first"
    );
    assert_eq!(
        fs::read_to_string(root.join("src/new/b.rs")).unwrap(),
        "second file content"
    );
    fs::remove_dir_all(dir).unwrap();
}
