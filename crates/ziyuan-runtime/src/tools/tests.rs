use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ziyuan-tools-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let project = dir.join("project");
    for sub in ["src", "docs", "target", ".ziyuan"] {
        fs::create_dir_all(project.join(sub)).unwrap();
    }
    fs::write(dir.join("secret.txt"), "outside").unwrap();
    fs::write(
        project.join("src/main.rs"),
        "fn main() {\n    unsafe { run() }\n}\n",
    )
    .unwrap();
    fs::write(project.join("docs/a.md"), "unsafe doc\n").unwrap();
    fs::write(project.join("target/gen.rs"), "unsafe { built }").unwrap();
    fs::write(project.join(".env"), "unsafe=1").unwrap();
    fs::write(project.join(".ziyuan/court.log"), "unsafe").unwrap();
    dir
}

fn seal(capabilities: &[Capability], scope: &[&str]) -> Seal {
    Seal {
        capabilities: capabilities.iter().copied().collect(),
        scope: scope.iter().map(|s| s.to_string()).collect(),
        mcp: Default::default(),
    }
}

fn tool(root: &Path, seal: &Seal, name: &str) -> Box<dyn Tool> {
    sealed_tools(root, seal, None)
        .unwrap()
        .tools
        .into_iter()
        .find(|t| t.spec().name == name)
        .unwrap()
}

/// 造一份“已死写入者”的租约与它认领的临时文件。
fn stale_temp(dir: &Path) -> PathBuf {
    stale_temp_named(dir, ".ziyuan-tmp-1-1-1", "0123456789abcdef0123456789abcdef")
}

/// 同 [`stale_temp`]，名字与租约 id 由调用方给：同一目录里两个陈旧临时文件
/// 各要自己的租约，否则会被判成“两个认领者”而整轮不删。
fn stale_temp_named(dir: &Path, name: &str, id: &str) -> PathBuf {
    let temp = dir.join(name);
    fs::write(&temp, b"partial").unwrap();
    // 行尾只能是 `\n`：租约里多一个 `\r` 就解析不出 id，会被判成 LeaseUnparsable
    // 而整轮不删，用例就测不到“陈旧即可清理”这件事。
    fs::write(
        dir.join(format!(".ziyuan-lease-{id}")),
        format!(
            "ziyuan-lease v1 temp={} id={id}\n",
            temp.file_name().unwrap().to_string_lossy()
        ),
    )
    .unwrap();
    temp
}

fn file_change(path: &str, after: &str) -> FileChange {
    FileChange {
        path: path.into(),
        before: None,
        after: after.into(),
        deleted: false,
    }
}

fn temp_name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

mod apply_and_symbols;
mod core_tools;
mod editing_and_analysis;
