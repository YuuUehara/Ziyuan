//! `ziyuan text recovery` 的端到端检查：用真实的工作目录锁与恢复记录，
//! 走真实的命令行二进制，不模拟文件系统。

use std::path::Path;
use std::process::Command;
use ziyuan_storage::recovery::{
    ApplicationSource, EventBatch, FileState, RecordState, RecoveryRecord, TargetState,
};
use ziyuan_storage::{LockScope, Workspace, WriteGuard};

const OPERATION: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90";

struct Temp(std::path::PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "ziyuan-recovery-cli-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("建临时目录");
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 记录里的工作区只能用 `X:\` 或 `/` 开头，规范化后的 Windows 根带 `\\?\`，故去掉前缀。
///
/// 必须传入**已规范化**的根（`ws.root()`），不要传临时目录的原始路径：CI 的
/// `%TEMP%` 是 8.3 短名（`RUNNER~1`），与规范化后的长名（`runneradmin`）对不上，
/// 记录会被判成「不是这个工作目录」。
fn record_root(canonical: &Path) -> std::path::PathBuf {
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => std::path::PathBuf::from(rest),
        None => canonical.to_path_buf(),
    }
}

fn record(workspace: &Path, state: RecordState) -> RecoveryRecord {
    use ziyuan_core::{CourtEvent, TaskId};
    let applied = CourtEvent::ChangesApplied {
        task: TaskId(7),
        skipped: Vec::new(),
    };
    RecoveryRecord {
        operation_id: OPERATION.into(),
        workspace: workspace.to_path_buf(),
        generation_before: 0,
        generation_after: 2,
        state,
        application: ApplicationSource {
            task: 7,
            changes_version: "v1".into(),
            skipped: Vec::new(),
        },
        events: EventBatch {
            expected_events: 1,
            expected_bytes: 0,
            // 空事件簿的摘要：记录预告本批写在开头，故摘要必须是对得上的一段真实历史。
            history_sha256: empty_history_sha256(),
            encoded_events: vec![ziyuan_storage::encode_event_line(&applied)],
        },
        targets: vec![TargetState {
            path: "docs/notes.md".into(),
            before: FileState::Absent,
            after: FileState::Present(ziyuan_storage::content_sha256(TARGET)),
        }],
    }
}

/// 记录里声明的新内容；测试把它真的写到目标位置，收尾时的摘要核对才能通过。
const TARGET: &[u8] = b"new bytes";

/// 空事件簿的 SHA-256：没有任何行时摘要就是空输入的摘要。
fn empty_history_sha256() -> String {
    // SHA-256 对空输入的公开常量。写成字面量免得测试引入额外依赖。
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".into()
}

fn publish(ws: &Workspace, guard: &mut WriteGuard, state: RecordState) {
    let root = record_root(ws.root());
    guard.reserve().expect("占下奇数世代");
    // 只能先发布 Prepared/Published，再到完成态。
    let start = match state {
        RecordState::Completed | RecordState::Published => RecordState::Published,
        RecordState::Prepared | RecordState::Abandoned => RecordState::Prepared,
    };
    guard.publish(&record(&root, start)).expect("写恢复记录");
    // Abandoned 在测试里保持 Prepared 起：放弃只能由命令行在 Prepared 上执行。
    if state == RecordState::Completed {
        guard.complete(OPERATION).expect("标记完成");
    }
}

/// 让目标文件真的处于记录里的「新内容」状态：收尾要核对摘要，凭空指向不存在的文件会被拒。
fn materialize_target(workspace: &Path) {
    let dir = workspace.join("docs");
    std::fs::create_dir_all(&dir).expect("建目标目录");
    std::fs::write(dir.join("notes.md"), TARGET).expect("写目标文件");
}

fn run(workspace: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ziyuan"))
        .args(args)
        .current_dir(workspace)
        .output()
        .expect("运行 ziyuan");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

const PROJECT: &str = "0123456789abcdef0123456789abcdef";
const BLOCK: &str = "c0001-b0001";
const TARGET_BYTES: &[u8] = b"new chapter";

fn logical_path() -> String {
    format!("translations/{PROJECT}/{BLOCK}/zh.json")
}

/// 人工准奏所引用的送审绑定：真实入簿在事件簿第 0 条，构成本笔事务的固定前缀。
fn binding_event() -> ziyuan_core::CourtEvent {
    use ziyuan_core::{
        CourtEvent, DraftBasis, HumanActor, HumanBindingRequest, HumanSubmissionBinding,
        TranslationSource,
    };
    let candidate = "{}\n";
    let request = HumanBindingRequest {
        project: PROJECT.into(),
        block: BLOCK.into(),
        request_id: "bind-1".into(),
        actor: HumanActor::Local,
        submission_id: "submit-1".into(),
        revision: "d".repeat(32),
        basis: DraftBasis {
            project_hash: "a".repeat(64),
            source_hash: "b".repeat(64),
            context_version: 1,
            zhupi_hash: "c".repeat(64),
            translation_hash: None,
        },
        candidate: candidate.into(),
        candidate_hash: ziyuan_storage::content_sha256(candidate.as_bytes()),
        previous: TranslationSource::None {},
    };
    CourtEvent::HumanSubmissionBound {
        binding: Box::new(HumanSubmissionBinding {
            request_hash: ziyuan_governance::human_binding_request_hash(&request),
            request,
        }),
    }
}

/// 记录写下时事件簿里的原始前缀：只有那条送审绑定。
fn prefix() -> String {
    format!("{}\n", ziyuan_storage::encode_event_line(&binding_event()))
}

fn lines(record: &ziyuan_storage::recovery::RecoveryRecordV2) -> String {
    let mut out = String::new();
    for line in &record.events.encoded_events {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// 第二版人工记录：前缀含真实绑定，批次为一条 Clock 加一条准奏，目标为一次新建。
fn human_record(workspace: &Path, after: &str) -> ziyuan_storage::recovery::RecoveryRecordV2 {
    use ziyuan_core::{
        CourtEvent, HumanActor, HumanApproval, HumanApprovalRequest, HumanApprovalTarget,
        TranslationSource,
    };
    use ziyuan_storage::recovery::{ApplicationV2, HumanApplication, RecoveryRecordV2};
    let logical = logical_path();
    let request = HumanApprovalRequest {
        project: PROJECT.into(),
        block: BLOCK.into(),
        request_id: "approve-1".into(),
        actor: HumanActor::Local,
        submission_id: "bind-1".into(),
        binding: ziyuan_storage::event_reference(0, &binding_event()),
        previous: TranslationSource::None {},
        target: HumanApprovalTarget {
            format: "zh-json/1".into(),
            path: logical.clone(),
            before: None,
            after: after.into(),
        },
    };
    let request_hash = ziyuan_governance::human_approval_request_hash(&request);
    let prefix = prefix();
    RecoveryRecordV2 {
        operation_id: OPERATION.into(),
        workspace: workspace.to_path_buf(),
        generation_before: 0,
        generation_after: 2,
        state: RecordState::Published,
        application: ApplicationV2::Human(HumanApplication {
            project: PROJECT.into(),
            block: BLOCK.into(),
            approval_request_id: "approve-1".into(),
            approval_request_hash: request_hash.clone(),
            previous: TranslationSource::None {},
            target_format: "zh-json/1".into(),
            logical_path: logical.clone(),
            before: None,
            after: after.into(),
        }),
        events: EventBatch {
            expected_events: 3,
            expected_bytes: prefix.len() as u64,
            history_sha256: ziyuan_storage::content_sha256(prefix.as_bytes()),
            encoded_events: vec![
                ziyuan_storage::encode_event_line(&CourtEvent::Clock(1_700_000_000)),
                ziyuan_storage::encode_event_line(&CourtEvent::HumanTranslationApproved {
                    approval: Box::new(HumanApproval {
                        request,
                        request_hash,
                        operation_id: OPERATION.into(),
                    }),
                }),
            ],
        },
        targets: vec![TargetState {
            path: logical,
            before: FileState::Absent,
            after: FileState::Present(after.into()),
        }],
    }
}

/// 现场：占下奇数代次，写入记录与给定的事件簿；`write_target` 时目标为新内容。
fn scene(
    name: &str,
    edit: impl FnOnce(&mut ziyuan_storage::recovery::RecoveryRecordV2),
    log: impl FnOnce(&ziyuan_storage::recovery::RecoveryRecordV2) -> Option<String>,
    write_target: bool,
) -> (Temp, ziyuan_storage::recovery::RecoveryRecordV2) {
    let temp = Temp::new(name);
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    guard.reserve().expect("占下奇数世代");
    let after = ziyuan_storage::content_sha256(TARGET_BYTES);
    let mut record = human_record(&record_root(ws.root()), &after);
    edit(&mut record);
    if write_target {
        let full = temp.path().join(logical_path());
        std::fs::create_dir_all(full.parent().unwrap()).expect("建目标目录");
        std::fs::write(&full, TARGET_BYTES).expect("写目标");
    }
    if let Some(log) = log(&record) {
        std::fs::write(temp.path().join(".ziyuan/court.log"), log).expect("写事件簿");
    }
    let bytes = ziyuan_storage::recovery::encode_record_v2(&record).expect("编码");
    std::fs::write(temp.path().join(".ziyuan/recovery.json"), &bytes).expect("写记录");
    drop(guard);
    (temp, record)
}

fn read_log(temp: &Temp) -> String {
    std::fs::read_to_string(temp.path().join(".ziyuan/court.log")).expect("读事件簿")
}

fn generation(temp: &Temp) -> u64 {
    Workspace::open(temp.path())
        .expect("重新打开")
        .generation()
        .expect("读代次")
}

/// 记录、代次、事件簿与逻辑目标的逐字节快照；缺失的文件记为 None。
fn evidence(temp: &Temp) -> Vec<(String, Option<Vec<u8>>)> {
    [
        ".ziyuan/recovery.json".to_string(),
        ".ziyuan/write.generation".to_string(),
        ".ziyuan/court.log".to_string(),
        logical_path(),
    ]
    .into_iter()
    .map(|path| {
        let bytes = std::fs::read(temp.path().join(&path)).ok();
        (path, bytes)
    })
    .collect()
}

fn assert_untouched(temp: &Temp, before: &[(String, Option<Vec<u8>>)], what: &str) {
    assert_eq!(evidence(temp), before, "{what} 不得改盘");
}

fn set_generation(temp: &Temp, generation: u64) {
    std::fs::write(
        temp.path().join(".ziyuan/write.generation"),
        format!("{generation}\n"),
    )
    .expect("写代次");
}

fn finish(temp: &Temp) -> (i32, String, String) {
    run(
        temp.path(),
        &["text", "recovery", "finish", OPERATION, "--yes"],
    )
}

fn abandon(temp: &Temp) -> (i32, String, String) {
    run(
        temp.path(),
        &["text", "recovery", "abandon", OPERATION, "--yes"],
    )
}

fn confirmed(temp: &Temp, action: &str) -> (i32, String, String) {
    run(
        temp.path(),
        &[
            "text",
            "recovery",
            action,
            OPERATION,
            "--yes",
            "--confirm-prepared",
        ],
    )
}

mod interrupted_and_real;
mod v1_recovery;
mod v2_recovery;
