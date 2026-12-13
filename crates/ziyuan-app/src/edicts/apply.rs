//! 准奏落盘与受管写入恢复记录收尾。
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use ziyuan_core::{CourtEvent, FileChange, TaskId};
use ziyuan_runtime::tools::temp_cleanup::Problem;
use ziyuan_storage::recovery::{
    ApplicationSource, EventBatch, FileState, RecoveryRecord, TargetState,
};
use ziyuan_storage::{EventStore, LockScope, RecordState, Workspace, WorkspaceError};

use super::sha256_hex;
use crate::{AppError, Session};

/// 新的恢复操作编号（32 位小写十六进制）：两次随机哈希，共 128 位。
fn new_operation() -> String {
    use std::hash::{BuildHasher, Hasher};
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let half = |salt: u64| {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u64(salt);
        hasher.write_u128(stamp);
        hasher.write_u32(std::process::id());
        hasher.finish()
    };
    format!("{:016x}{:016x}", half(0), half(1))
}

/// 记录里存的工作区路径：Windows 上 canonical 的根带 `\\?\` 前缀，恢复记录的编解码器不认它，
/// 这里去掉前缀。`Workspace` 比对记录时两种写法都接受。
fn record_path(root: &Path) -> PathBuf {
    match root.to_string_lossy().strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => root.to_path_buf(),
    }
}

/// 文件当前的内容哈希；不存在为 [`FileState::Absent`]。
fn digest_of(path: &Path) -> io::Result<FileState> {
    Ok(match std::fs::read(path) {
        Ok(bytes) => FileState::Present(sha256_hex(&[&bytes])),
        Err(e) if e.kind() == io::ErrorKind::NotFound => FileState::Absent,
        Err(e) => return Err(e),
    })
}

/// 之后各项写入拒绝的说明：指的是同一件事，给出可执行的下一步。
pub(super) fn blocked(requirement: String) -> String {
    // 缘由与下一步都交给 `WorkspaceError` 的文案：它知道是记录未收尾还是世代号为奇数，
    // 也会点出该跑哪条收尾命令。这里只补一句「一处也没写」，别把「未收尾」再说一遍。
    format!("已拒绝写入，一处也不写、不留记录：{requirement}")
}

/// 工作区控制文件的错误一律转成可执行的 [`AppError::Apply`]，不回显内部路径细节。
///
/// 注意：`Unsafe`/`Corrupt` 与 `Workspace::open` 的失败都经 `Display` 原样转述，消息里
/// 可能带绝对路径，最终由 `main.rs` 的 `错误：{error}` 打到 stderr；只有本轮清理诊断
/// （[`unprotected_problem`]）承诺给相对路径。这条不对称是既有的、有意保留的。
pub(super) fn workspace_error(error: WorkspaceError) -> AppError {
    AppError::Apply(match error {
        WorkspaceError::Timeout { .. } => "另一进程正在写入此工作区，请稍候重试".to_string(),
        other => format!("工作区不可用：{other}"),
    })
}

/// 受保护集合构造成功才交给带清理的写入；失败则退回不清理的写入（失败关闭）。
///
/// 做成纯函数是为了让「失败即不清理」这一选择只有一处可改：`Err` 换成空集就会变成
/// 「读不出记录反而照常清理」，那是会误删的真错。
pub(super) fn sweep_protection(
    protected: &Result<BTreeSet<String>, WorkspaceError>,
) -> Option<&BTreeSet<String>> {
    protected.as_ref().ok()
}

/// 本轮没清理的清理诊断：路径只说「工作区」，原因是去掉绝对路径的说法。
///
/// 这条诊断经 CLI 原样打到 stderr（`Report::display_relative` 与 `scrub_message` 都不经过），
/// 所以路径必须是工作区相对的：写 `workspace.root()` 会把 `\\?\C:\…` 送上 stderr，还会让
/// 「未能清理临时文件 <工作区根>」看起来像是在说根目录本身是临时文件。
pub(super) fn unprotected_problem(error: &WorkspaceError) -> Problem {
    Problem {
        path: PathBuf::from("."),
        message: format!(
            "读取恢复记录失败，本轮未清理临时文件：{}",
            unprotected_reason(error)
        ),
    }
}

/// 清理诊断里的失败原因，剔除文件路径，并给出下一步。
///
/// `WorkspaceError` 的 `Display` 是给其他调用方看的，`Unsafe`/`Corrupt` 会连同出差错文件的
/// 绝对路径一起打印（见 `ziyuan-storage` 的 `check_path`/`read_control`），那些路径同样不该
/// 从这里漏出去；这里改成不含路径的说法，其余变体原样转述。
///
/// 可达性：本函数服务于 `pending_record()`（`workspace.rs`），那条路只可能给出 `Io`、
/// `Unsafe` 或 `Recovery(_)`——`Corrupt` 只由 `read_control` 产生，走不到这里。保留
/// `Corrupt` 一支是防御：将来若有调用方接上别的读取路径，给的说法也已备好。
fn unprotected_reason(error: &WorkspaceError) -> String {
    match error {
        WorkspaceError::Unsafe(_) => {
            "工作区控制路径不可信（请检查 .ziyuan 是否被替换为链接或指向别处）".to_string()
        }
        WorkspaceError::Corrupt(_) => {
            "工作区控制文件不合规（请运行 ziyuan text recovery status 核对）".to_string()
        }
        other => other.to_string(),
    }
}

impl<S: EventStore> Session<S> {
    /// 本次准奏要落的文件在磁盘上的现状与改后内容：逐文件的路径、前后哈希。
    /// 已等于改后内容的文件视为已写（`apply_changes` 同样跳过），不必再写，也不入记录。
    fn target_states(
        &self,
        workspace: &Workspace,
        selected: &[FileChange],
    ) -> Result<Vec<TargetState>, AppError> {
        let failed = |e: io::Error| AppError::Apply(format!("无法读取待写的文件：{e}"));
        let mut targets = Vec::with_capacity(selected.len());
        for change in selected {
            let path = workspace.root().join(Path::new(&change.path));
            let before = digest_of(&path).map_err(failed)?;
            let after = if change.deleted {
                FileState::Absent
            } else {
                FileState::Present(sha256_hex(&[change.after.as_bytes()]))
            };
            if before != after {
                targets.push(TargetState {
                    path: change.path.clone(),
                    before,
                    after,
                });
            }
        }
        Ok(targets)
    }

    /// 本次准奏的恢复记录：本次写入的文件前后哈希，以及追加事件后事件簿应有的样子。
    fn recovery_record(
        &self,
        workspace: &Workspace,
        selected: &[FileChange],
        task: TaskId,
        skipped: &[u32],
        known: usize,
        event: &CourtEvent,
    ) -> Result<(RecoveryRecord, Option<u64>, usize), AppError> {
        let generation = workspace.generation().map_err(workspace_error)?;
        // 本批要记的时辰在这里一次取定：记录里写什么，实际追加就写什么。
        let pinned_clock = self.upcoming_clock();
        let targets = self.target_states(workspace, selected)?;
        // 记录所覆盖的是追加之后事件簿的前若干条：基础条数取事件簿本身报出的已知条数。
        // 与本次准奏开头的条数 `known` 不一致时要出声：后面的追加位置对账
        // （`self.len == base`）依赖二者是同一个数，悄悄取其一就会让记录与实际错位。
        let base = match self
            .store
            .known_events()
            .map_err(|e| AppError::Apply(e.to_string()))?
        {
            Some(events) if events != known => {
                return Err(AppError::Apply(format!(
                    "事件簿报称已知 {events} 条，会话却有 {known} 条，无法确定恢复记录的基础位置；\
                     请重新打开工作目录后重试"
                )));
            }
            Some(events) => events,
            // 报不出条数的事件簿（如内存事件簿）用本次准奏开头的条数。
            None => known,
        };
        // 摘要口径：事件簿**前 `base` 条**（即本批追加之前）的完整内容摘要。恒为「写入前」，
        // 不含本批，因而不随批次长短变化；核对时按同样口径重算即可。
        // 文件事件簿与内存事件簿都用这一口径，故两条路径写出的字段含义一致。
        let history_sha256 = match self
            .store
            .history_sha256_at_most(base)
            .map_err(|e| AppError::Apply(e.to_string()))?
        {
            Some(sha) => sha,
            None => {
                // 与文件事件簿的摘要口径一致：每行以换行符结尾。
                let history = self.history()?;
                let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
                for recorded in history.iter().take(base) {
                    ctx.update(ziyuan_storage::encode_event_line(recorded).as_bytes());
                    ctx.update(b"\n");
                }
                ctx.finish()
                    .as_ref()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect()
            }
        };
        // 本批写入**之前**事件簿的字节数；与 `history_sha256` 同属「写入前」状态。
        let expected_bytes = self
            .store
            .history_bytes()
            .map_err(|e| AppError::Apply(e.to_string()))?
            .unwrap_or(0);
        // 本批要记的事件在这里就算定：时辰在发布记录时取定，实际追加由 `commit_with_clock`
        // 钉死（见 `write_transaction`），不会因为中途跨了整分钟而多出一条，记录与实际一致。
        let mut encoded_events = Vec::with_capacity(2);
        if let Some(at) = pinned_clock {
            encoded_events.push(ziyuan_storage::encode_event_line(&CourtEvent::Clock(at)));
        }
        encoded_events.push(ziyuan_storage::encode_event_line(event));
        // 追加之后事件簿应有的条数：写入前 `base` 条加上本批实际长度。
        let expected_events = base as u64 + encoded_events.len() as u64;
        Ok((
            RecoveryRecord {
                operation_id: new_operation(),
                workspace: record_path(workspace.root()),
                generation_before: generation,
                generation_after: generation + 2,
                state: RecordState::Published,
                application: ApplicationSource {
                    task: task.0,
                    changes_version: "v1".into(),
                    skipped: skipped.to_vec(),
                },
                events: EventBatch {
                    expected_events,
                    expected_bytes,
                    history_sha256,
                    encoded_events,
                },
                targets,
            },
            pinned_clock,
            base,
        ))
    }

    /// 一笔受管事务的写入：工作区锁 → 世代号 → 恢复记录 → 写文件 → 记事件 → 收尾。
    ///
    /// 顺序是有意为之：恢复记录先于任何文件落地，所以只要文件可能被写过，盘上就有一份
    /// 带校验和、写着前后内容的记录可供核对。写文件或记事件失败时**不作任何修补**——
    /// 「已发布」的记录与奇数世代号原样留下，之后的写入一律被拒（见 `ensure_writable`），
    /// 由 `ziyuan text recovery` 收尾。反之，在还没动到任何文件之前就能断定的失败
    /// （工作区不可写、先前供改动、路径越界）一律在此之前返回：世代号不推进，也不留记录，
    /// 免得一次本来就没写的准奏把工作区锁死。
    pub(super) fn write_transaction(
        &mut self,
        root: &Path,
        selected: &[FileChange],
        task: TaskId,
        skipped: Vec<u32>,
        known: usize,
        event: CourtEvent,
    ) -> Result<Vec<Problem>, AppError> {
        // 根目录尚不存在时，既有行为会在写文件时建出目录；工作区须先有根才能打开。
        if !root.is_dir() {
            std::fs::create_dir_all(root).map_err(|e| AppError::Apply(e.to_string()))?;
        }
        // 工作区不可用（如给的不是目录）时，沿用落盘失败的说法。
        let workspace = Workspace::open(root).map_err(|e| AppError::Apply(e.to_string()))?;
        // 锁外先查一次：已有未收尾的写入时立刻拒绝，不必等锁；
        // 锁内再查一次：锁外到锁内之间记录或世代号可能已被别的进程改动。
        let unusable = |e: WorkspaceError| AppError::Apply(blocked(e.to_string()));
        workspace.ensure_writable().map_err(unusable)?;
        let mut guard = workspace
            .lock(LockScope::Workspace)
            .map_err(workspace_error)?;
        workspace.ensure_writable().map_err(unusable)?;

        let (record, pinned_clock, base) =
            self.recovery_record(&workspace, selected, task, &skipped, known, &event)?;
        let operation = record.operation_id.clone();
        // 写前先按落盘方的规矩核一遍（自呈报以来有没有被改动、路径是否越界）：这一关不过就
        // 一处也不会写，因此连世代号都不必推进，更不留恢复记录——不会因此把工作区卡住。
        // 真正的写入仍由下面的 `apply_changes` 负责，这里只是让必然的失败发生在发布记录之前。
        let preflight = selected.iter().try_for_each(|change| {
            match ziyuan_runtime::tools::base_state(root, change) {
                Ok(ziyuan_runtime::tools::BaseState::Changed) => {
                    Err(format!("{} 自呈报以来已被改动，拒绝落盘", change.path))
                }
                Ok(_) => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        });
        if let Err(reason) = preflight {
            return Err(AppError::Apply(reason));
        }
        // 清掉上次崩溃留下的「已收尾」记录（世代号已回偶数，不挡写入），免得发布时相撞。
        let swept = workspace
            .pending_record()
            .map_err(workspace_error)?
            .is_some();
        if swept {
            guard.remove_record().map_err(workspace_error)?;
        }
        // 先推进世代号，再发布记录：崩溃留下的定是「记录已发布、世代号为奇数」。
        guard.reserve().map_err(workspace_error)?;
        if let Err(error) = guard.publish(&record) {
            // 发布失败：只有盘上确实没有记录时才把世代号推回偶数。
            // 「已发布 ⇒ 世代号为奇数」是恢复流程依赖的不变式，若失败后仍留着一份已发布的
            // 记录还倒退世代号，下一次写入就会在「记录要求先收尾」与「世代号说没事」间自相矛盾。
            let stray = workspace
                .pending_record()
                .map_err(workspace_error)?
                .is_some();
            if !stray {
                let _ = guard.finish();
            }
            return Err(AppError::Apply(match (swept, stray) {
                // 已清掉「已收尾」的记录：上一次收尾不完整，须核对后再写。
                (true, false) => format!(
                    "收尾上次受管写入后发布本次恢复记录失败（{error}），已恢复世代号；请核对项目文件后重试"
                ),
                (_, true) => format!(
                    "发布本次恢复记录失败（{error}），盘上仍留有一份记录；\
                     请先运行 ziyuan text recovery status 核对"
                ),
                (false, false) => format!("无法写入恢复记录：{error}"),
            }));
        }

        // 从这里起，盘上已有「已发布」的记录；真的动到文件之后失败（写不进去、记事件不成）
        // 即原样留下，不作修补：下一次写入会因之被拒，须先经 `ziyuan text recovery` 核对并收尾。
        // 守卫随函数结束而释放，世代号保持奇数。
        //
        // 清理诊断随成功一起往上交；失败时只剩写入错误这一条路（`AppError` 只装失败原因，
        // 设计明确清理失败不能写成替换失败），同轮另记的清理诊断只能随失败丢掉。
        //
        // 受保护集合就是本次记录写下的全部目标：清理器据此跳过仍被记录引用的项。
        // 记录读不出来时**退回不清理**（fail closed）：宁可留下陈旧临时文件，也不误删。
        let protected = workspace.protected_targets();
        let mut applied = match sweep_protection(&protected) {
            Some(protected) => {
                ziyuan_runtime::tools::apply_changes_protected(root, selected, protected)
            }
            None => ziyuan_runtime::tools::apply_changes(root, selected),
        }
        .map_err(|e| AppError::Apply(e.to_string()))?;
        // 上面 `None` 吞掉的是存储错误，不是诊断：写入照旧，但前端要能报告这一次没清理。
        if let Err(error) = protected {
            applied.problems.push(unprotected_problem(&error));
        }
        // 记录预告本批紧接在 `base` 之后。会话里的条数若已被别的提交推动（受管事务之外的
        // 记账，如信使回执），追加就会落在别处，记录与实际从此对不上——此时宁可留下
        // 「已发布 + 奇数世代」让 `text recovery` 核对，也不写出一批与记录不符的事件。
        if self.len != base {
            return Err(AppError::Apply(format!(
                "记录预告本批接在第 {base} 条之后，会话当前为第 {} 条，无法按记录追加事件；\
                 请运行 ziyuan text recovery status 核对",
                self.len
            )));
        }
        // 钉死发布记录时算好的时辰：实际追加的事件必须与记录里写的完全一致。
        self.commit_with_clock(|_| Ok(vec![event.clone()]), Some(pinned_clock))?;

        // 收尾：记录转为「已完成」、世代号回偶数、删掉记录。
        guard.complete(&operation).map_err(workspace_error)?;
        guard.finish().map_err(workspace_error)?;
        guard.remove_record().map_err(workspace_error)?;
        Ok(applied.problems)
    }
}
