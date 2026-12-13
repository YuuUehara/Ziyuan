use super::*;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use ziyuan_core::{Capability, Seal};

fn temp_repo(label: &str) -> std::path::PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ziyuan-vcs-tool-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .output()
        .expect("git should run");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn validate_rev_rejects_option_injection_and_colon_path_smuggling() {
    assert!(validate_rev("HEAD").is_ok());
    assert!(validate_rev("HEAD~2").is_ok());
    assert!(validate_rev("main..@").is_ok());
    assert!(validate_rev("@-").is_ok());
    assert!(validate_rev("feat/foo_1.2").is_ok());

    assert!(validate_rev("").is_err());
    assert!(validate_rev("--exec=sh").is_err());
    assert!(validate_rev("-n1").is_err());
    assert!(validate_rev("HEAD:.env").is_err());
    assert!(validate_rev("HEAD;ls").is_err());
    assert!(validate_rev("HEAD $(id)").is_err());
}

#[test]
fn git_vcs_tools_enforce_scope_filter_secrets_and_support_diff_log_and_blame() {
    let dir = temp_repo("git-scope");
    git(&dir, &["init", "-q"]);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("secret")).unwrap();
    fs::write(dir.join("src/a.rs"), "fn a() -> i32 {\n    1\n}\n").unwrap();
    fs::write(dir.join("secret/b.rs"), "const B: &str = \"hidden\";\n").unwrap();
    fs::write(dir.join(".env"), "API_KEY=super-secret\n").unwrap();
    git(&dir, &["add", "src/a.rs", "secret/b.rs", ".env"]);
    git(&dir, &["commit", "-q", "-m", "initial commit"]);

    // 修改三个文件：授权目录 src、未授权目录 secret、禁区 .env。
    fs::write(dir.join("src/a.rs"), "fn a() -> i32 {\n    2\n}\n").unwrap();
    fs::write(dir.join("secret/b.rs"), "const B: &str = \"changed\";\n").unwrap();
    fs::write(dir.join(".env"), "API_KEY=leaked\n").unwrap();

    let seal = Seal {
        capabilities: [Capability::ReadFile].into(),
        scope: vec!["src".into()],
        mcp: Default::default(),
    };
    let sealed = super::super::sealed_tools(&dir, &seal, None).unwrap();
    let tool = |name: &str| {
        sealed
            .tools
            .iter()
            .find(|t| t.spec().name == name)
            .unwrap_or_else(|| panic!("missing tool {name}"))
    };

    // 1. vcs_status 只显示 src/a.rs，不泄露 secret/b.rs 与 .env。
    let st = tool("vcs_status").execute("{}").unwrap();
    assert!(st.contains("[vcs: git]"), "{st}");
    assert!(st.contains("src/a.rs"), "{st}");
    assert!(!st.contains("secret/b.rs"), "{st}");
    assert!(!st.contains(".env"), "{st}");

    // 2. vcs_diff 只包含 src/a.rs 的 diff，绝不含 .env 或 secret/b.rs。
    let diff = tool("vcs_diff").execute("{}").unwrap();
    assert!(diff.contains("-    1"), "{diff}");
    assert!(diff.contains("+    2"), "{diff}");
    assert!(!diff.contains("super-secret"), "{diff}");
    assert!(!diff.contains("leaked"), "{diff}");
    assert!(!diff.contains("secret/b.rs"), "{diff}");

    // 3. stat_only 模式与 rev 注入拦截。
    let stat = tool("vcs_diff").execute(r#"{"stat_only": true}"#).unwrap();
    assert!(stat.contains("src/a.rs"), "{stat}");
    assert!(
        tool("vcs_diff")
            .execute(r#"{"rev": "--output=/tmp/x"}"#)
            .is_err()
    );
    assert!(tool("vcs_diff").execute(r#"{"rev": "HEAD:.env"}"#).is_err());
    assert!(tool("vcs_diff").execute(r#"{"path": ".env"}"#).is_err());
    assert!(tool("vcs_diff").execute(r#"{"path": "secret"}"#).is_err());

    // 4. vcs_log 能读到提交历史并校验 limit 边界。
    let log = tool("vcs_log").execute(r#"{"limit": 5}"#).unwrap();
    assert!(log.contains("initial commit"), "{log}");
    assert!(tool("vcs_log").execute(r#"{"limit": 0}"#).is_err());
    assert!(tool("vcs_log").execute(r#"{"limit": 31}"#).is_err());

    // 5. vcs_blame 仅限玉玺范围单文件并支持行区间与历史 rev，拦截越界/禁区/非法参数。
    let blame = tool("vcs_blame")
        .execute(r#"{"path": "src/a.rs", "start_line": 1, "end_line": 2, "rev": "HEAD"}"#)
        .unwrap();
    assert!(blame.contains("[vcs: git] src/a.rs"), "{blame}");
    assert!(blame.contains("Tester"), "{blame}");
    assert!(blame.contains("fn a() -> i32"), "{blame}");
    assert!(tool("vcs_blame").execute(r#"{"path": ".env"}"#).is_err());
    assert!(
        tool("vcs_blame")
            .execute(r#"{"path": "secret/b.rs"}"#)
            .is_err()
    );
    assert!(tool("vcs_blame").execute(r#"{"path": "src"}"#).is_err());
    assert!(
        tool("vcs_blame")
            .execute(r#"{"path": "src/a.rs", "start_line": 1, "end_line": 250}"#)
            .is_err()
    );
    assert!(
        tool("vcs_blame")
            .execute(r#"{"path": "src/a.rs", "rev": "--contents=.env"}"#)
            .is_err()
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn vcs_tools_fail_cleanly_outside_any_repo() {
    let dir = temp_repo("no-repo");
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let seal = Seal {
        capabilities: [Capability::ReadFile].into(),
        scope: vec![".".into()],
        mcp: Default::default(),
    };
    let sealed = super::super::sealed_tools(&dir, &seal, None).unwrap();
    let st = sealed
        .tools
        .iter()
        .find(|t| t.spec().name == "vcs_status")
        .unwrap();
    let err = st.execute("{}").unwrap_err().to_string();
    assert!(err.contains("未检测到 jj 或 git"), "{err}");
    let _ = fs::remove_dir_all(dir);
}
