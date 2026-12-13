//! 紫垣事件簿：事件存储接口与实现。文件实现为 append-only 文本日志（v1 格式），未来可换成 SQLite。
use std::fmt;
use std::io::{self, Write};
use ziyuan_core::CourtEvent;

mod codec;
mod event_log;
pub mod json_file;
pub mod recovery;
mod releases;
pub mod workspace;

pub use event_log::{EventLog, ExecutorLock, LogReport};
pub use json_file::{JsonFile, JsonFileError, Stored, fail_next_replace_for_test};
pub use recovery::{RecordState, RecoveryError, RecoveryRecord};
pub use releases::{RELEASES, release_name};
pub use workspace::{LockScope, Untouched, Workspace, WorkspaceError, WriteGuard};

#[derive(Debug)]
pub enum StorageError {
    Io(io::Error),
    /// 事件簿第 `line` 行（从 1 开始）无法解码。
    Corrupt {
        line: usize,
        reason: String,
    },
    /// 第 `line` 行由更新版本的紫垣写入（`what` 为其格式或事件类型），本版无法读取。
    Newer {
        line: usize,
        what: String,
    },
    /// 乐观并发冲突：事件簿已有 `actual` 条事件，而调用者以为是 `expected` 条。未写入任何内容。
    Conflict {
        expected: usize,
        actual: usize,
    },
    /// The decoded event prefix changed, even if its length stayed the same.
    PrefixChanged,
}
impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "事件簿读写失败: {e}"),
            Self::Corrupt { line, reason } => write!(f, "日志第 {line} 行: {reason}"),
            Self::Newer { line, what } => write!(
                f,
                "事件簿第 {line} 行（{what}）由更新版本的紫垣写入，本版 v{} 读不了，请升级 ziyuan 后再打开",
                env!("CARGO_PKG_VERSION")
            ),
            Self::Conflict { expected, actual } => write!(
                f,
                "事件簿已被其他进程更新（预期 {expected} 条事件，实际 {actual} 条）"
            ),
            Self::PrefixChanged => write!(f, "事件簿前文已变化，须重新核对后再追记"),
        }
    }
}
impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Corrupt { .. }
            | Self::Newer { .. }
            | Self::Conflict { .. }
            | Self::PrefixChanged => None,
        }
    }
}
impl From<io::Error> for StorageError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// 朝廷事件流的持久化接口。
pub trait EventStore {
    /// 按写入顺序读取全部已提交事件；尚无事件时返回空列表。
    fn load(&self) -> Result<Vec<CourtEvent>, StorageError>;
    /// 第 `known` 条之后的事件（调用者已有前 `known` 条）。事件簿不足 `known` 条时返回
    /// [`StorageError::Conflict`]。文件实现只读取新增的部分。
    fn load_since(&self, known: usize) -> Result<Vec<CourtEvent>, StorageError> {
        let mut events = self.load()?;
        if events.len() < known {
            return Err(StorageError::Conflict {
                expected: known,
                actual: events.len(),
            });
        }
        Ok(events.split_off(known))
    }
    /// 目前已知的事件条数：按 `load_since` 的增量读取语义，是调用方已有的条数。
    /// 实现在读的同时得知这个数；报不出时为 `None`。
    fn known_events(&self) -> Result<Option<usize>, StorageError> {
        Ok(None)
    }
    /// 前 `upto` 条事件中 `keep` 选中的，按写入顺序。只为查几条事件时用：逐条解码、
    /// 只留选中的，不把整本事件簿留在内存里，也不动增量读取的位置。
    fn load_where(
        &self,
        upto: usize,
        keep: &dyn Fn(&CourtEvent) -> bool,
    ) -> Result<Vec<CourtEvent>, StorageError> {
        let mut events = self.load()?;
        events.truncate(upto);
        events.retain(|e| keep(e));
        Ok(events)
    }
    /// 仅当事件簿中恰好有 `expected` 条事件时追加 `events`（乐观并发），否则返回
    /// [`StorageError::Conflict`] 且不写入。调用者负责先校验事件（见 `ziyuan-app`）。
    fn append(&mut self, expected: usize, events: &[CourtEvent]) -> Result<(), StorageError>;
    /// 写入者是否记时辰（[`CourtEvent::Clock`]）。持久化的事件簿记；内存事件簿（测试）不记，
    /// 以免事件条数随时钟变化。
    fn stamps_time(&self) -> bool {
        false
    }
    /// 读会典（快照）：须由同一 `tag`（调用者的状态格式，如版本号）所修，且仍是本事件簿前若干条的。
    /// 没有会典时为 `Ok(None)`；有而用不得时返回原因，调用者应从头回放。
    /// 读到后，随后的 [`load_since`](Self::load_since)`(snapshot.events)` 只读会典之后的事件。
    fn load_snapshot(&self, _tag: &str) -> Result<Option<Snapshot>, String> {
        Ok(None)
    }
    /// 修会典：`write` 写出的状态涵盖事件簿的前 `events` 条。只在刚读到或刚写完第 `events` 条时
    /// 修得（否则不知其位置），修不得时返回 `Ok(false)`。会典随时可删，删了从头回放。
    fn save_snapshot(
        &mut self,
        _tag: &str,
        _events: usize,
        _write: &dyn Fn(&mut dyn Write) -> io::Result<()>,
    ) -> Result<bool, StorageError> {
        Ok(false)
    }
    /// 已提交事件的字节长度；`None` 表示这一实现报不出（内存事件簿、嵌入场景）。
    /// 恢复记录据此记下事件簿在追记前的确切长度。
    fn history_bytes(&self) -> Result<Option<u64>, StorageError> {
        Ok(None)
    }
    /// 事件簿前 `events` 条事件的 SHA-256（小写十六进制）。调用方保证 `events` 不超过
    /// 已提交的条数；实现报不出时为 `None`。
    fn history_sha256(&self, events: usize) -> Result<Option<String>, StorageError> {
        let _ = events;
        Ok(None)
    }
    /// 前至多 `events` 条已提交事件的 SHA-256（小写十六进制），末尾没有换行的残行不计。
    /// 调用方用「可能的批次上限」来问，因此少于 `events` 条不算错误、按实际条数算。
    /// 实现报不出时为 `None`。
    fn history_sha256_at_most(&self, events: usize) -> Result<Option<String>, StorageError> {
        let _ = events;
        Ok(None)
    }
}

/// 会典（快照）：调用者序列化的状态，涵盖事件簿的前 `events` 条。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub events: usize,
    pub data: Vec<u8>,
}

/// 事件类型的代码（事件簿中的类型字段，小写），如 `edict`、`tool`、`usage`。
pub fn event_kind(event: &CourtEvent) -> String {
    codec::kind_of(event).to_lowercase()
}

/// 事件在事件簿中的那一行（不含换行符）。恢复记录按它记下将要追记的事件。
pub fn encode_event_line(event: &CourtEvent) -> String {
    codec::encode_event(event)
}

/// Identity of a canonical event, not the hash of a raw log prefix.
/// The caller supplies the event's zero-based position in that log.
pub fn event_reference(index: u64, event: &CourtEvent) -> ziyuan_core::EventReference {
    ziyuan_core::EventReference {
        index,
        hash: content_sha256(encode_event_line(event).as_bytes()),
    }
}

/// 恢复记录里目标摘要的格式：64 位小写十六进制（不带 `sha256:` 前缀）。
/// Decode one event line (without the trailing newline) for recovery callers.
pub fn decode_event_line(line: &str) -> Result<CourtEvent, String> {
    crate::codec::decode_event(line).map_err(|_| "事件行无法解码".to_owned())
}

pub fn content_sha256(bytes: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
    let mut out = String::with_capacity(64);
    for byte in digest.as_ref() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

impl<T: EventStore + ?Sized> EventStore for &mut T {
    fn stamps_time(&self) -> bool {
        (**self).stamps_time()
    }
    fn load(&self) -> Result<Vec<CourtEvent>, StorageError> {
        (**self).load()
    }
    fn load_since(&self, known: usize) -> Result<Vec<CourtEvent>, StorageError> {
        (**self).load_since(known)
    }
    fn load_snapshot(&self, tag: &str) -> Result<Option<Snapshot>, String> {
        (**self).load_snapshot(tag)
    }
    fn load_where(
        &self,
        upto: usize,
        keep: &dyn Fn(&CourtEvent) -> bool,
    ) -> Result<Vec<CourtEvent>, StorageError> {
        (**self).load_where(upto, keep)
    }
    fn known_events(&self) -> Result<Option<usize>, StorageError> {
        (**self).known_events()
    }
    fn save_snapshot(
        &mut self,
        tag: &str,
        events: usize,
        write: &dyn Fn(&mut dyn Write) -> io::Result<()>,
    ) -> Result<bool, StorageError> {
        (**self).save_snapshot(tag, events, write)
    }
    fn append(&mut self, expected: usize, events: &[CourtEvent]) -> Result<(), StorageError> {
        (**self).append(expected, events)
    }
    fn history_bytes(&self) -> Result<Option<u64>, StorageError> {
        (**self).history_bytes()
    }
    fn history_sha256(&self, events: usize) -> Result<Option<String>, StorageError> {
        (**self).history_sha256(events)
    }
    fn history_sha256_at_most(&self, events: usize) -> Result<Option<String>, StorageError> {
        (**self).history_sha256_at_most(events)
    }
}

/// 内存事件簿：用于测试，或嵌入时不需要持久化的场景。
#[derive(Clone, Debug, Default)]
pub struct MemoryEventLog {
    events: Vec<CourtEvent>,
    /// 会典：(tag, 涵盖的事件条数, 内容)。
    snapshot: Option<(String, usize, Vec<u8>)>,
}
impl EventStore for MemoryEventLog {
    fn load_snapshot(&self, tag: &str) -> Result<Option<Snapshot>, String> {
        match &self.snapshot {
            None => Ok(None),
            Some((made_by, ..)) if made_by != tag => Err(format!("会典为 {made_by} 所修")),
            Some((_, events, _)) if *events > self.events.len() => Err("会典与事件簿对不上".into()),
            Some((_, events, data)) => Ok(Some(Snapshot {
                events: *events,
                data: data.clone(),
            })),
        }
    }
    fn save_snapshot(
        &mut self,
        tag: &str,
        events: usize,
        write: &dyn Fn(&mut dyn Write) -> io::Result<()>,
    ) -> Result<bool, StorageError> {
        if events == 0 || events > self.events.len() {
            return Ok(false);
        }
        let mut data = Vec::new();
        write(&mut data)?;
        self.snapshot = Some((tag.to_owned(), events, data));
        Ok(true)
    }
    fn load(&self) -> Result<Vec<CourtEvent>, StorageError> {
        Ok(self.events.clone())
    }
    fn append(&mut self, expected: usize, events: &[CourtEvent]) -> Result<(), StorageError> {
        if self.events.len() != expected {
            return Err(StorageError::Conflict {
                expected,
                actual: self.events.len(),
            });
        }
        self.events.extend_from_slice(events);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
