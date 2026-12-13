//! Workspace-wide managed write exclusion and generation tracking.
//!
//! Control files are replaced atomically; this does not promise power-loss safety.
//! Static symlinks/reparse points are refused. Concurrent malicious path replacement
//! is outside this API's threat model.
mod guard;

pub use guard::{Untouched, WriteGuard};

use std::collections::BTreeSet;
use std::fmt;
use std::fs::{self, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::recovery::{DecodedRecovery, RecordState, RecoveryError, RecoveryRecord};
use guard::{
    Reservation, atomic_replace, check_path, decimal, read_control, read_record, read_record_any,
};

pub const DEFAULT_WRITE_LOCK_TIMEOUT: Duration = Duration::from_secs(5);
/// Highest understood managed-write protocol. Ordinary locks still create v1;
/// v2 is an explicit compatibility barrier, not human approval support.
pub const WRITE_PROTOCOL: u64 = 2;
/// The single pending-or-terminal recovery record, relative to `.ziyuan`.
const RECORD_FILE: &str = "recovery.json";

#[derive(Debug)]
pub enum WorkspaceError {
    Io(io::Error),
    Timeout { waited: Duration },
    Unsafe(String),
    Corrupt(String),
    Newer { found: u64 },
    Unfinished { generation: u64 },
    NotStarted { generation: u64 },
    Recovery(RecoveryError),
    PendingRecovery { operation_id: String },
    FinishPending { operation_id: String },
    RecordMismatch { operation_id: String },
    NoPendingRecord,
    RecordExists { operation_id: String },
}
impl fmt::Display for WorkspaceError {
    // 这几句话会经 `blocked()`／`workspace_error()` 原样嵌进用户看到的中文提示
    // （如「此工作区上次受管写入未收尾（…）」），所以一律写中文，并尽量带上下一步。
    // 括号里的 `{reason}` 仍是内部诊断原文：它由本文件各处构造，可能含绝对路径。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "工作区读写失败: {e}"),
            Self::Timeout { waited } => {
                if waited.as_secs() >= 1 && waited.subsec_millis() == 0 {
                    write!(
                        f,
                        "等待工作区写入锁超过 {} 秒，请稍后重试",
                        waited.as_secs()
                    )
                } else if waited.as_secs() >= 1 {
                    write!(
                        f,
                        "等待工作区写入锁超过 {:.1} 秒，请稍后重试",
                        waited.as_secs_f64()
                    )
                } else {
                    write!(
                        f,
                        "等待工作区写入锁超过 {} 毫秒，请稍后重试",
                        waited.as_millis()
                    )
                }
            }
            Self::Unsafe(reason) => write!(f, "工作区路径不安全: {reason}"),
            Self::Corrupt(reason) => write!(f, "工作区控制文件不合规: {reason}"),
            Self::Newer { found } => write!(
                f,
                "工作区写入协议 {found} 由更新版本的紫垣写入，本版只支持 {WRITE_PROTOCOL}，请升级 ziyuan"
            ),
            Self::Unfinished { generation } => write!(
                f,
                "世代 {generation} 的受管写入尚未收尾，请先运行 ziyuan text recovery status 收尾"
            ),
            Self::NotStarted { generation } => write!(
                f,
                "世代 {generation} 已是偶数，没有待收尾的受管写入，请核对 ziyuan text recovery status"
            ),
            Self::Recovery(e) => write!(f, "工作区恢复记录不可用: {e}"),
            Self::PendingRecovery { operation_id } => write!(
                f,
                "恢复记录 {operation_id} 已发布而尚未收尾，请先运行 ziyuan text recovery status 收尾"
            ),
            Self::FinishPending { operation_id } => write!(
                f,
                "恢复记录 {operation_id} 已完成但未收尾，请运行 ziyuan text recovery finish {operation_id} --yes"
            ),
            Self::RecordMismatch { operation_id } => {
                write!(
                    f,
                    "恢复记录与操作 {operation_id} 不符，请运行 ziyuan text recovery status 核对"
                )
            }
            Self::NoPendingRecord => write!(
                f,
                "工作区没有待收尾的恢复记录，可运行 ziyuan text recovery status 核对"
            ),
            Self::RecordExists { operation_id } => write!(
                f,
                "操作 {operation_id} 的恢复记录已存在，请运行 ziyuan text recovery status 核对"
            ),
        }
    }
}
impl std::error::Error for WorkspaceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Recovery(e) => Some(e),
            _ => None,
        }
    }
}
impl From<io::Error> for WorkspaceError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
impl From<RecoveryError> for WorkspaceError {
    fn from(error: RecoveryError) -> Self {
        Self::Recovery(error)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum LockScope {
    Workspace,
}

/// A cheap, independently configurable handle to an existing canonical root.
#[derive(Clone, Debug)]
pub struct Workspace {
    root: Arc<PathBuf>,
    timeout: Duration,
}
impl Workspace {
    pub fn open(root: impl AsRef<Path>) -> Result<Self, WorkspaceError> {
        let root = fs::canonicalize(root)?;
        if !root.is_dir() {
            return Err(WorkspaceError::Unsafe("root is not a directory".into()));
        }
        Ok(Self {
            root: Arc::new(root),
            timeout: DEFAULT_WRITE_LOCK_TIMEOUT,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn with_lock_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Read only: an absent generation is zero, without creating any paths.
    pub fn generation(&self) -> Result<u64, WorkspaceError> {
        let dir = self.root.join(".ziyuan");
        if !check_path(&dir, true)? {
            return Ok(0);
        }
        match read_control(&dir.join("write.generation"))? {
            None => Ok(0),
            Some(bytes) => decimal(&bytes),
        }
    }

    /// Read only. An absent marker is a legacy v1 workspace, without creating it.
    /// Recognized versions use canonical bytes; unknown future versions fail closed.
    pub fn write_protocol(&self) -> Result<Option<u64>, WorkspaceError> {
        let dir = self.root.join(".ziyuan");
        if !check_path(&dir, true)? {
            return Ok(None);
        }
        match read_control(&dir.join("write-protocol"))? {
            None => Ok(None),
            Some(bytes) if bytes == b"1\n" => Ok(Some(1)),
            Some(bytes) if bytes == b"2\n" => Ok(Some(2)),
            Some(bytes) => {
                let found = decimal(&bytes)?;
                Err(if found > WRITE_PROTOCOL {
                    WorkspaceError::Newer { found }
                } else {
                    WorkspaceError::Corrupt("unsupported write protocol".into())
                })
            }
        }
    }

    /// Acquire managed write exclusion. The scope is reserved for future expansion.
    pub fn lock(&self, _scope: LockScope) -> Result<WriteGuard, WorkspaceError> {
        let started = Instant::now();
        let reserved = Reservation::acquire(self.root.clone(), started, self.timeout)?;
        let dir = self.root.join(".ziyuan");
        if !check_path(&dir, true)? {
            match fs::create_dir(&dir) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
            check_path(&dir, true)?;
        }
        let path = dir.join("write.lock");
        check_path(&path, false)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)?;
        if !file.metadata()?.is_file() {
            return Err(WorkspaceError::Unsafe(path.display().to_string()));
        }
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::Error(e)) => return Err(e.into()),
                Err(TryLockError::WouldBlock) => {
                    let remaining = self.timeout.saturating_sub(started.elapsed());
                    if remaining.is_zero() {
                        return Err(WorkspaceError::Timeout {
                            waited: started.elapsed(),
                        });
                    }
                    std::thread::sleep(remaining.min(Duration::from_millis(10)));
                }
            }
        }
        let guard = WriteGuard {
            workspace: self.clone(),
            _file: file,
            _reserved: reserved,
        };
        if self.write_protocol()?.is_none() {
            atomic_replace(&dir.join("write-protocol"), b"1\n")?;
        }
        Ok(guard)
    }

    /// Read only: the single pending-or-terminal recovery record.
    ///
    /// The file is read without the write lock, so a caller holding the lock sees a
    /// stable record. An absent file is `None`; an unreadable one is an error rather
    /// than a reset.
    pub fn pending_record(&self) -> Result<Option<RecoveryRecord>, WorkspaceError> {
        let dir = self.root.join(".ziyuan");
        if !check_path(&dir, true)? {
            return Ok(None);
        }
        read_record(&dir.join(RECORD_FILE))
    }

    /// Read only: the same record decoded as either format. Callers that only
    /// understand the first format keep using [`Self::pending_record`].
    pub fn pending_record_any(&self) -> Result<Option<DecodedRecovery>, WorkspaceError> {
        let dir = self.root.join(".ziyuan");
        if !check_path(&dir, true)? {
            return Ok(None);
        }
        read_record_any(&dir.join(RECORD_FILE))
    }

    /// 未收尾恢复记录里引用的全部目标路径（`/` 分隔的工作区相对路径）。
    ///
    /// 清理临时文件时用它作受保护集合：记录引用的路径一律不动。
    /// 记录读不出来是错误而不是空集——宁可整轮不清理，也不要误删记录引用的项。
    ///
    /// 记录里的路径确实是目标文件的**最终**路径（如 `src/main.rs`），通常与临时名不同；
    /// 但项目文件可以恰好就叫 `.ziyuan-tmp-<pid>-<nanos>-<counter>`（写入禁区只排除
    /// `.ziyuan`、`.git`、`.jj`、`.env*`），那时它按严格命名正是清理候选，集合命中是
    /// 真实的保护而不只是接口。集合构造放在 storage：`ziyuan-app` 与 `ziyuan-cli` 都要
    /// 用同一份，runtime 不该为此依赖 storage。
    pub fn protected_targets(&self) -> Result<BTreeSet<String>, WorkspaceError> {
        let mut protected = BTreeSet::new();
        if let Some(record) = self.pending_record()? {
            for target in &record.targets {
                protected.insert(target.path.clone());
            }
        }
        Ok(protected)
    }

    /// Refuse ordinary managed writes while an interrupted or unfinished operation
    /// exists. A `Prepared` record is private staging and does not block.
    pub fn ensure_writable(&self) -> Result<(), WorkspaceError> {
        self.write_protocol()?;
        let generation = self.generation()?;
        let record = self.pending_record()?;
        if let Some(record) = &record {
            match record.state {
                RecordState::Published => {
                    return Err(WorkspaceError::PendingRecovery {
                        operation_id: record.operation_id.clone(),
                    });
                }
                RecordState::Completed | RecordState::Abandoned => {
                    if generation % 2 != 0 {
                        return Err(WorkspaceError::FinishPending {
                            operation_id: record.operation_id.clone(),
                        });
                    }
                }
                RecordState::Prepared => {}
            }
        }
        if generation % 2 != 0 {
            return Err(WorkspaceError::Unfinished { generation });
        }
        Ok(())
    }
}

#[cfg(test)]
mod recovery_tests;
#[cfg(test)]
mod tests;
