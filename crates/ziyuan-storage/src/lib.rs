//! 紫垣事件簿：事件存储接口与实现。文件实现为 append-only 文本日志（v1 格式），未来可换成 SQLite。
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use ziyuan_core::CourtEvent;

mod codec;
pub mod json_file;
pub mod recovery;
pub mod workspace;

pub use json_file::{JsonFile, JsonFileError, Stored, fail_next_replace_for_test};
pub use recovery::{RecordState, RecoveryError, RecoveryRecord};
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

/// 摘要的小写十六进制。
fn hex_digest(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// `<root>/.ziyuan/court.log` 文本事件簿，可由多个进程共用。
///
/// 读取持共享文件锁，追加持独占文件锁并先核对事件数，因此并发写入者不会产生重复 ID 或交错的行。
/// 每行一个事件；末尾没有换行的残行来自中断的写入，读取时忽略，下次追加前截掉。
///
/// 事件簿只追加、不改写，因此记下「前若干条事件止于第几字节」的游标后，
/// 增量读取与追加前的核对都只需读新增的部分。
pub struct EventLog {
    path: PathBuf,
    cursor: Mutex<Cursor>,
}

/// 事件簿前 `events` 条事件恰好占前 `bytes` 字节（`bytes` 处是行首）。
#[derive(Clone, Copy, Default)]
struct Cursor {
    events: usize,
    bytes: u64,
    /// 游标所指的文件（Unix 下为设备号与 inode），用于发现事件簿被删除重建。
    file: Option<(u64, u64)>,
}

#[cfg(unix)]
fn identity(file: &File) -> io::Result<Option<(u64, u64)>> {
    use std::os::unix::fs::MetadataExt;
    let meta = file.metadata()?;
    Ok(Some((meta.dev(), meta.ino())))
}
#[cfg(not(unix))]
fn identity(_: &File) -> io::Result<Option<(u64, u64)>> {
    Ok(None)
}

impl EventLog {
    pub fn new(root: &Path) -> Self {
        Self {
            path: root.join(".ziyuan").join("court.log"),
            cursor: Mutex::new(Cursor::default()),
        }
    }

    /// 游标仍然适用于 `file`：是同一个文件，文件不短于游标，且游标前一字节是换行
    /// （或游标在开头）。文件被删除重建等情形下不适用，退回从头读取。
    fn usable(file: &mut File, cursor: Cursor) -> io::Result<bool> {
        if cursor.bytes == 0 {
            return Ok(true);
        }
        if cursor.file.is_some() && cursor.file != identity(file)? {
            return Ok(false);
        }
        if file.metadata()?.len() < cursor.bytes {
            return Ok(false);
        }
        let mut last = [0u8];
        file.seek(SeekFrom::Start(cursor.bytes - 1))?;
        file.read_exact(&mut last)?;
        Ok(last[0] == b'\n')
    }

    /// 在已加锁的 `file` 上逐行读取游标之后（不适用则从头）的已提交内容，每行（不含换行符）
    /// 连同其序号（从 0 起）交给 `line`。边读边交，不把整段内容留在内存里：
    /// 事件簿有几百 MB 时，一次读完再解码会让内存峰值翻倍。
    fn read_tail(
        &self,
        file: &mut File,
        mut line: impl FnMut(usize, &[u8]) -> Result<(), StorageError>,
    ) -> Result<Tail, StorageError> {
        let mut start = *self.cursor.lock().expect("锁未中毒");
        let replaced = !Self::usable(file, start)?;
        if replaced {
            start = Cursor::default();
        }
        start.file = identity(file)?;
        file.seek(SeekFrom::Start(start.bytes))?;
        let mut reader = io::BufReader::with_capacity(1 << 16, &mut *file);
        let mut end = start;
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let n = reader.read_until(b'\n', &mut buf)?;
            if n == 0 || buf.last() != Some(&b'\n') {
                return Ok(Tail {
                    start,
                    end,
                    torn: n > 0,
                    replaced,
                });
            }
            line(end.events, &buf[..n - 1])?;
            end.events += 1;
            end.bytes += n as u64;
        }
    }

    fn set_cursor(&self, cursor: Cursor) {
        *self.cursor.lock().expect("锁未中毒") = cursor;
    }

    /// 执行者锁：同一朝廷同一时刻只允许一个进程执行诏令，这样未结束的已指派诏令只可能来自中断的进程，
    /// 可以安全地重新指派。已被占用时返回 `None`。进程退出（含崩溃）时由操作系统释放。
    pub fn try_lock_executor(&self) -> Result<Option<ExecutorLock>, StorageError> {
        let dir = self.path.parent().expect("事件簿路径含目录");
        fs::create_dir_all(dir)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("executor.lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(ExecutorLock { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e.into()),
        }
    }
}

/// [`EventLog::read_tail`] 读到的范围：起止游标、末尾有无残行、游标是否因文件被替换而作废。
struct Tail {
    start: Cursor,
    end: Cursor,
    torn: bool,
    replaced: bool,
}

/// 持有期间本进程是唯一的执行者；drop 时释放。
pub struct ExecutorLock {
    _file: File,
}

impl EventStore for EventLog {
    fn stamps_time(&self) -> bool {
        true
    }

    fn known_events(&self) -> Result<Option<usize>, StorageError> {
        Ok(Some(self.cursor.lock().expect("锁未中毒").events))
    }
    fn load(&self) -> Result<Vec<CourtEvent>, StorageError> {
        self.set_cursor(Cursor::default());
        self.load_since(0)
    }

    fn load_since(&self, known: usize) -> Result<Vec<CourtEvent>, StorageError> {
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.set_cursor(Cursor::default());
                return match known {
                    0 => Ok(Vec::new()),
                    _ => Err(StorageError::Conflict {
                        expected: known,
                        actual: 0,
                    }),
                };
            }
            Err(e) => return Err(e.into()),
        };
        file.lock_shared()?;
        // 游标超前于调用者（如本进程刚追加过）则从头读，跳过调用者已有的。
        let cursor = *self.cursor.lock().expect("锁未中毒");
        if cursor.events > known && Self::usable(&mut file, cursor)? {
            self.set_cursor(Cursor::default());
        }
        let mut events = Vec::new();
        let tail = self.read_tail(&mut file, |number, line| {
            if number >= known {
                events.push(decode_line(number, line)?);
            }
            Ok(())
        })?;
        self.set_cursor(tail.end);
        let total = tail.end.events;
        // 文件已被替换：调用者已有的前 `known` 条不再可信，让其从头读取。
        if total < known || (tail.replaced && known > 0) {
            return Err(StorageError::Conflict {
                expected: known,
                actual: total,
            });
        }
        Ok(events)
    }

    fn load_where(
        &self,
        upto: usize,
        keep: &dyn Fn(&CourtEvent) -> bool,
    ) -> Result<Vec<CourtEvent>, StorageError> {
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        file.lock_shared()?;
        let mut reader = io::BufReader::with_capacity(1 << 16, file);
        let (mut events, mut line) = (Vec::new(), Vec::new());
        for number in 0..upto {
            line.clear();
            let n = reader.read_until(b'\n', &mut line)?;
            if n == 0 || line.last() != Some(&b'\n') {
                break;
            }
            let event = decode_line(number, &line[..n - 1])?;
            if keep(&event) {
                events.push(event);
            }
        }
        Ok(events)
    }

    fn load_snapshot(&self, tag: &str) -> Result<Option<Snapshot>, String> {
        let file = match File::open(self.snapshot_path()) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("读不了会典：{e}")),
        };
        let mut reader = io::BufReader::with_capacity(1 << 16, file);
        let mut header = String::new();
        reader
            .read_line(&mut header)
            .map_err(|e| format!("会典首行读不出：{e}"))?;
        let fields: Vec<&str> = header.trim_end_matches('\n').split('\t').collect();
        let [HUIDIAN, HUIDIAN_FORMAT, made_by, events, bytes, hash] = fields.as_slice() else {
            return Err("会典格式不认得".into());
        };
        if *made_by != tag {
            return Err(format!("会典为 {made_by} 所修，本版为 {tag}"));
        }
        let parse = |v: &str| v.parse::<u64>().map_err(|_| "会典首行数字不对".to_owned());
        let (events, bytes) = (parse(events)? as usize, parse(bytes)?);
        let hash = u64::from_str_radix(hash, 16).map_err(|_| "会典首行摘要不对")?;
        let mut file = File::open(&self.path).map_err(|e| format!("打不开事件簿：{e}"))?;
        file.lock_shared().map_err(|e| e.to_string())?;
        let cursor = Cursor {
            events,
            bytes,
            file: identity(&file).map_err(|e| e.to_string())?,
        };
        let matches = events > 0
            && Self::usable(&mut file, cursor).map_err(|e| e.to_string())?
            && Self::fingerprint(&mut file, bytes).map_err(|e| e.to_string())? == hash;
        if !matches {
            return Err("会典与事件簿对不上".into());
        }
        // 按文件大小一次分配，免得边读边扩容时占到两倍。
        let size = reader.get_ref().metadata().map_or(0, |m| m.len()) as usize;
        let mut data = Vec::with_capacity(size.saturating_sub(header.len()));
        reader
            .read_to_end(&mut data)
            .map_err(|e| format!("读不了会典：{e}"))?;
        self.set_cursor(cursor);
        Ok(Some(Snapshot { events, data }))
    }

    fn save_snapshot(
        &mut self,
        tag: &str,
        events: usize,
        write: &dyn Fn(&mut dyn Write) -> io::Result<()>,
    ) -> Result<bool, StorageError> {
        let cursor = *self.cursor.lock().expect("锁未中毒");
        if events == 0 || cursor.events != events || tag.contains(['\t', '\n']) {
            return Ok(false);
        }
        let mut file = File::open(&self.path)?;
        file.lock_shared()?;
        if !Self::usable(&mut file, cursor)? {
            return Ok(false);
        }
        let hash = Self::fingerprint(&mut file, cursor.bytes)?;
        drop(file);
        let path = self.snapshot_path();
        // 各进程各写各的临时文件，改名是原子的：读者只见旧会典或新会典。
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        let mut out = io::BufWriter::new(File::create(&tmp)?);
        writeln!(
            out,
            "{HUIDIAN}\t{HUIDIAN_FORMAT}\t{tag}\t{events}\t{}\t{hash:016x}",
            cursor.bytes
        )?;
        if let Err(e) = write(&mut out) {
            drop(out);
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        out.into_inner().map_err(|e| e.into_error())?.sync_data()?;
        fs::rename(&tmp, &path)?;
        Ok(true)
    }

    fn history_bytes(&self) -> Result<Option<u64>, StorageError> {
        match File::open(&self.path) {
            Ok(file) => {
                file.lock_shared()?;
                let mut reader = io::BufReader::with_capacity(1 << 16, file);
                let mut line = Vec::new();
                let mut bytes = 0u64;
                loop {
                    line.clear();
                    let n = reader.read_until(b'\n', &mut line)?;
                    // 末尾没有换行的残行不计入已提交的字节。
                    if n == 0 || line.last() != Some(&b'\n') {
                        return Ok(Some(bytes));
                    }
                    bytes += n as u64;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Some(0)),
            Err(e) => Err(e.into()),
        }
    }

    fn history_sha256(&self, events: usize) -> Result<Option<String>, StorageError> {
        self.history_sha256_at_most(events)
    }

    fn history_sha256_at_most(&self, events: usize) -> Result<Option<String>, StorageError> {
        // 与游标无关：调用方给的是「前至多 `events` 条事件」，这里每次都从文件开头数。
        // （调用方的会话与恢复记录可能各持一个 `EventLog`，彼此的游标并不相同。）
        let file = match File::open(&self.path) {
            Ok(file) => file,
            // 事件簿尚未创建，等同于零条已提交事件：摘要须与「存在但为空」的文件一致，
            // 即空输入的 SHA-256，而不是空字符串——否则记录通不过 `is_sha256` 的校验。
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let empty = ring::digest::digest(&ring::digest::SHA256, &[]);
                return Ok(Some(hex_digest(empty.as_ref())));
            }
            Err(e) => return Err(e.into()),
        };
        file.lock_shared()?;
        let mut reader = io::BufReader::with_capacity(1 << 16, file);
        let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
        let mut line = Vec::new();
        for _ in 0..events {
            line.clear();
            let n = reader.read_until(b'\n', &mut line)?;
            // 末尾残行不计，也不报错：只算到已提交的条数为止。
            if n == 0 || line.last() != Some(&b'\n') {
                break;
            }
            ctx.update(&line);
        }
        Ok(Some(hex_digest(ctx.finish().as_ref())))
    }

    fn append(&mut self, expected: usize, events: &[CourtEvent]) -> Result<(), StorageError> {
        never_refused(self.append_checked(expected, None, events, || Ok(()))?)
    }
}

impl EventLog {
    /// Append only if the complete decoded history still matches `expected`.
    /// Comparison and append share the exclusive file lock. Canonically equivalent
    /// wire representations count as the same events; this is not a raw-byte hash.
    pub fn append_if_unchanged(
        &mut self,
        expected: &[CourtEvent],
        events: &[CourtEvent],
    ) -> Result<(), StorageError> {
        never_refused(self.append_checked(expected.len(), Some(expected), events, || Ok(()))?)
    }

    /// Like [`Self::append_if_unchanged`], but runs `ready` while still holding the
    /// exclusive lock, after the count and prefix checks passed and before any byte
    /// is written. If `ready` refuses, nothing is appended and its error is returned
    /// in the inner result; a failed check never reaches `ready`.
    pub fn append_if_unchanged_then<E>(
        &mut self,
        expected: &[CourtEvent],
        events: &[CourtEvent],
        ready: impl FnOnce() -> Result<(), E>,
    ) -> Result<Result<(), E>, StorageError> {
        self.append_checked(expected.len(), Some(expected), events, ready)
    }

    fn append_checked<E>(
        &mut self,
        expected: usize,
        prefix: Option<&[CourtEvent]>,
        events: &[CourtEvent],
        ready: impl FnOnce() -> Result<(), E>,
    ) -> Result<Result<(), E>, StorageError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        // 不用 append 模式：Windows 上追加句柄没有截断残行所需的写权限（set_len 报拒绝访问）。
        // 持独占锁后定位到已提交的末尾再写，效果相同。
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&self.path)?;
        file.lock()?;
        if prefix.is_some() {
            // Never trust an incremental cursor when verifying the full prefix.
            self.set_cursor(Cursor::default());
        }
        let mut changed = false;
        let tail = self.read_tail(&mut file, |index, line| {
            if let Some(prefix) = prefix {
                let event = decode_line(index, line)?;
                changed |= prefix.get(index) != Some(&event);
            }
            Ok(())
        })?;
        let (committed, actual, start) = (tail.end.bytes, tail.end.events, tail.start);
        self.set_cursor(tail.end);
        if actual != expected {
            return Err(StorageError::Conflict { expected, actual });
        }
        if changed {
            return Err(StorageError::PrefixChanged);
        }
        if let Err(refused) = ready() {
            return Ok(Err(refused));
        }
        if tail.torn {
            file.set_len(committed)?;
        }
        file.seek(SeekFrom::Start(committed))?;
        let mut content = String::new();
        for event in events {
            content.push_str(&codec::encode_event(event));
            content.push('\n');
        }
        file.write_all(content.as_bytes())?;
        file.sync_data()?;
        self.set_cursor(Cursor {
            events: actual + events.len(),
            bytes: committed + content.len() as u64,
            file: start.file,
        });
        Ok(Ok(()))
    }
}

fn never_refused(result: Result<(), std::convert::Infallible>) -> Result<(), StorageError> {
    match result {
        Ok(()) => Ok(()),
        Err(never) => match never {},
    }
}

/// 解码第 `number` 行（从 0 起）。
fn decode_line(number: usize, line: &[u8]) -> Result<CourtEvent, StorageError> {
    let corrupt = |reason| StorageError::Corrupt {
        line: number + 1,
        reason,
    };
    let text = std::str::from_utf8(line).map_err(|e| corrupt(e.to_string()))?;
    codec::decode_event(text).map_err(|e| match e {
        codec::DecodeError::Newer(what) => StorageError::Newer {
            line: number + 1,
            what,
        },
        codec::DecodeError::Malformed(reason) => corrupt(reason),
    })
}

/// 会典文件的首行标记与格式。
const HUIDIAN: &str = "ZIYUAN-HUIDIAN";
const HUIDIAN_FORMAT: &str = "1";
/// 核对会典与事件簿时，取事件簿开头与会典止处之前各这么多字节求摘要。
const FINGERPRINT_SPAN: u64 = 4096;

impl EventLog {
    fn snapshot_path(&self) -> PathBuf {
        self.path.with_file_name("huidian")
    }

    /// 事件簿前 `bytes` 字节的指纹：开头与末尾各一段的 FNV-1a 摘要。开头含建朝的种子，
    /// 换了一本事件簿便对不上；末尾一段核对会典止处之前没有被改动。
    fn fingerprint(file: &mut File, bytes: u64) -> io::Result<u64> {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut feed = |file: &mut File, start: u64, len: u64| -> io::Result<()> {
            let mut buf = vec![0; len as usize];
            file.seek(SeekFrom::Start(start))?;
            file.read_exact(&mut buf)?;
            for b in buf {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
            Ok(())
        };
        let span = bytes.min(FINGERPRINT_SPAN);
        feed(file, 0, span)?;
        feed(file, bytes - span, span)?;
        Ok(hash)
    }

    /// 会典的状况（`ziyuan migrate` 所用）：涵盖的事件条数与所修的 `tag`；没有会典时为 `None`。
    pub fn snapshot_header(&self) -> Option<(usize, String)> {
        let file = File::open(self.snapshot_path()).ok()?;
        let mut line = String::new();
        io::BufReader::new(file).read_line(&mut line).ok()?;
        let fields: Vec<&str> = line.trim_end().split('\t').collect();
        match fields.as_slice() {
            [HUIDIAN, HUIDIAN_FORMAT, tag, events, ..] => {
                Some((events.parse().ok()?, (*tag).to_owned()))
            }
            _ => None,
        }
    }
}

/// 各发布版本，按序号（[`LogReport::readable_since`] 所用，从 1 起）排列。
pub const RELEASES: [&str; 93] = [
    "0.1.0",
    "0.2.0",
    "0.3.0",
    "0.4.0",
    "0.5.0",
    "0.6.0",
    "0.7.0",
    "0.8.0",
    "0.9.0",
    "0.10.0",
    "1.0.0-rc.1",
    "1.0.0-rc.2",
    "1.0.0-rc.3",
    "1.0.0-rc.4",
    "1.0.0",
    "1.1.0",
    "1.2.0",
    // 以下版本没有新增事件类型；只登记版本，不提高旧事件簿的读取门槛。
    "1.2.1",
    "1.2.2",
    "1.2.3",
    "1.3.0",
    "1.4.0",
    "1.4.1",
    // Reserved development reader floors; not published releases or package bumps.
    "1.5.0-dev.1",
    "1.5.0-dev.2",
    "1.5.0-dev.3",
    "1.5.0",
    "1.5.1",
    "1.5.2",
    "1.5.3",
    "1.6.0",
    "1.6.1",
    "1.7.0",
    "1.8.0",
    "1.9.0",
    "1.10.0",
    "1.11.0",
    "1.12.0",
    "1.13.0",
    "1.13.1",
    "1.14.0",
    // 1.14.1 没有新增事件类型；只登记版本，不提高旧事件簿的读取门槛。
    "1.14.1",
    // 1.15.0 没有新增事件类型；只登记版本，不提高旧事件簿的读取门槛。
    "1.15.0",
    // 1.15.1 沿用事件类型与读取门槛。
    "1.15.1",
    // 1.15.2 沿用事件类型与读取门槛。
    "1.15.2",
    // 1.15.3 沿用事件类型与读取门槛。
    "1.15.3",
    // 1.15.4 沿用事件类型与读取门槛。
    "1.15.4",
    // 1.15.5 沿用事件类型与读取门槛。
    "1.15.5",
    // 1.16.0 沿用事件类型与读取门槛。
    "1.16.0",
    // 1.16.1 沿用事件类型与读取门槛。
    "1.16.1",
    // 1.17.0 沿用事件类型与读取门槛。
    "1.17.0",
    // 1.18.0 沿用事件类型与读取门槛。
    "1.18.0",
    "1.19.0",
    // 1.20.0 沿用事件类型与读取门槛。
    "1.20.0",
    // 1.21.0 新增运行中调整 DAG 事件（DAGADD、DAGDEPS），序号 55。
    "1.21.0",
    // 1.22.0 沿用事件类型与读取门槛（导入文件 JIS 支持与文档修订）。
    "1.22.0",
    // 1.23.0 扩展 CHANGES 支持删除标记（after 为 `-`），序号 57；不含删除的 CHANGES 仍为 0.3。
    "1.23.0",
    // 1.24.0 新增「打回再改一轮」一键修订闭环（`edict --revise` / Web / TUI），零新增事件。
    "1.24.0",
    // 1.25.0 新增只读版本库上下文工具（`vcs_status` / `vcs_diff` / `vcs_log`），零新增事件、玉玺编码不变。
    "1.25.0",
    // 1.26.0 新增 `ZIYUAN_TEST_COMMANDS` 命名检查白名单与 rustc/tsc/mypy 编译诊断摘录，零新增事件。
    "1.26.0",
    // 1.27.0 增强搜索（regex/glob/上下文行）、list_files glob 与跨文件引用查找 find_references，零新增事件与玉玺代码。
    "1.27.0",
    "1.28.0",
    "1.29.0",
    "1.30.0",
    "1.31.0",
    "1.31.1",
    "1.31.2",
    "1.32.0",
    "1.33.0",
    "1.34.0",
    "1.35.0",
    "1.36.0",
    "1.37.0",
    "1.38.0",
    "1.39.0",
    "1.40.0",
    "1.41.0",
    "1.42.0",
    "1.43.0",
    "1.44.0",
    "1.45.0",
    "1.45.1",
    "1.46.0",
    "1.47.0",
    "1.47.1",
    "1.48.0",
    "1.49.0",
    "1.49.1",
    "1.50.0",
    "1.51.0",
    "1.52.0",
    "1.53.0",
    "1.54.0",
];

/// 序号对应的发布版本号；超出所知的报本版。
pub fn release_name(ordinal: u32) -> &'static str {
    ordinal
        .checked_sub(1)
        .and_then(|i| RELEASES.get(i as usize))
        .copied()
        .unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// [`EventLog::inspect`] 的结果（`ziyuan migrate` 所用）。
#[derive(Debug)]
pub struct LogReport {
    /// 完整的事件行数（不含末尾未写完的残行）。
    pub events: usize,
    /// 末尾有未写完的残行（下次追加前截掉）。
    pub torn_tail: bool,
    /// 打开整本事件簿至少要哪个发布版本：[`RELEASES`] 中的序号（从 1 起，见 [`release_name`]）；
    /// 空事件簿为 1。
    pub readable_since: u32,
    /// 最先要求 `readable_since` 的一行：行号与事件类型（小写）。
    pub first_needing: Option<(usize, String)>,
    /// 本版读不了的第一行（损坏或由更新版本写入）；有则其后不再检查。
    pub problem: Option<StorageError>,
}

impl EventLog {
    /// 逐行检查事件簿：本版能否读、至少要哪个发布版本才能打开。只读，不取执行者锁。
    pub fn inspect(&self) -> Result<LogReport, StorageError> {
        let file = File::open(&self.path)?;
        file.lock_shared()?;
        let mut report = LogReport {
            events: 0,
            torn_tail: false,
            readable_since: 1,
            first_needing: None,
            problem: None,
        };
        // 逐行读，不把整本事件簿读进内存。
        let mut reader = io::BufReader::with_capacity(1 << 16, file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = reader.read_until(b'\n', &mut line)?;
            if n == 0 || line.last() != Some(&b'\n') {
                report.torn_tail = n > 0;
                break;
            }
            let number = report.events + 1;
            report.events = number;
            let since = std::str::from_utf8(&line[..n - 1])
                .map_err(|e| codec::DecodeError::Malformed(e.to_string()))
                .and_then(|text| Ok((codec::readable_since(text)?, text)));
            match since {
                Ok((minor, text)) if minor > report.readable_since => {
                    report.readable_since = minor;
                    let kind = text.split('\t').nth(1).unwrap_or_default().to_lowercase();
                    report.first_needing = Some((number, kind));
                }
                Ok(_) => {}
                Err(codec::DecodeError::Newer(what)) => {
                    report.problem = Some(StorageError::Newer { line: number, what });
                    break;
                }
                Err(codec::DecodeError::Malformed(reason)) => {
                    report.problem = Some(StorageError::Corrupt {
                        line: number,
                        reason,
                    });
                    break;
                }
            }
        }
        Ok(report)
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
mod tests {
    use super::*;
    use ziyuan_core::GovernanceMode;

    fn temp_root(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ziyuan-storage-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn reform(mode: GovernanceMode) -> CourtEvent {
        CourtEvent::InstitutionReformed(mode)
    }

    #[test]
    fn stale_writer_gets_conflict_and_writes_nothing() {
        let root = temp_root("conflict");
        let (mut a, mut b) = (EventLog::new(&root), EventLog::new(&root));
        a.append(0, &[CourtEvent::Founded(GovernanceMode::Chancellor)])
            .unwrap();
        let err = b.append(0, &[reform(GovernanceMode::Cabinet)]).unwrap_err();
        assert!(matches!(
            err,
            StorageError::Conflict {
                expected: 0,
                actual: 1
            }
        ));
        b.append(1, &[reform(GovernanceMode::Cabinet)]).unwrap();
        assert_eq!(a.load().unwrap().len(), 2);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ready_runs_only_after_checks_and_its_refusal_writes_nothing() {
        let root = temp_root("append-ready");
        let mut log = EventLog::new(&root);
        log.append(0, &[CourtEvent::Founded(GovernanceMode::Chancellor)])
            .unwrap();
        let expected = log.load().unwrap();
        let event = reform(GovernanceMode::Cabinet);
        let path = root.join(".ziyuan/court.log");
        let before = fs::read(&path).unwrap();

        let mut called = false;
        let stale: &[CourtEvent] = &[];
        let result = log.append_if_unchanged_then(stale, std::slice::from_ref(&event), || {
            called = true;
            Ok::<(), ()>(())
        });
        assert!(matches!(result, Err(StorageError::Conflict { .. })));
        assert!(!called, "条数核对失败时不得调用 ready");
        assert_eq!(fs::read(&path).unwrap(), before);

        let refused =
            log.append_if_unchanged_then(&expected, std::slice::from_ref(&event), || Err("拒绝"));
        assert!(matches!(refused, Ok(Err("拒绝"))));
        assert_eq!(fs::read(&path).unwrap(), before, "ready 拒绝时不得追加");

        let accepted =
            log.append_if_unchanged_then(&expected, std::slice::from_ref(&event), || {
                Ok::<(), ()>(())
            });
        assert!(matches!(accepted, Ok(Ok(()))));
        assert_eq!(log.load().unwrap(), [expected[0].clone(), event]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn prefix_append_rejects_growth_and_same_length_replacement_without_writing() {
        let root = temp_root("prefix-conflict");
        let mut log = EventLog::new(&root);
        log.append(0, &[CourtEvent::Founded(GovernanceMode::Chancellor)])
            .unwrap();
        let expected = log.load().unwrap(); // Also populate the incremental cursor.
        let event = reform(GovernanceMode::Cabinet);
        let path = root.join(".ziyuan/court.log");
        let replacement = format!(
            "{}\nunfinished",
            encode_event_line(&CourtEvent::Founded(GovernanceMode::Cabinet))
        );
        fs::write(&path, &replacement).unwrap();
        assert!(matches!(
            log.append_if_unchanged(&expected, std::slice::from_ref(&event)),
            Err(StorageError::PrefixChanged)
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), replacement);
        let current = EventLog::new(&root).load().unwrap();
        log.append_if_unchanged(&current, std::slice::from_ref(&event))
            .unwrap();
        assert_eq!(log.load().unwrap(), [current[0].clone(), event.clone()]);
        let before = fs::read(&path).unwrap();
        assert!(matches!(
            log.append_if_unchanged(&current, std::slice::from_ref(&event)),
            Err(StorageError::Conflict {
                expected: 1,
                actual: 2
            })
        ));
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn load_where_keeps_matches_within_upto() {
        let root = temp_root("where");
        let mut log = EventLog::new(&root);
        let tool = |task, ok| CourtEvent::ToolInvoked {
            task: ziyuan_core::TaskId(task),
            tool: "read_file".into(),
            args_json: "{}".into(),
            ok,
        };
        log.append(
            0,
            &[
                CourtEvent::Founded(GovernanceMode::Chancellor),
                tool(1, true),
                tool(2, true),
                tool(1, false),
                tool(1, true),
            ],
        )
        .unwrap();
        let keep =
            |e: &CourtEvent| matches!(e, CourtEvent::ToolInvoked { task, .. } if task.0 == 1);
        // 第 5 条在 `upto` 之外，不取。
        assert_eq!(
            log.load_where(4, &keep).unwrap(),
            [tool(1, true), tool(1, false)]
        );
        assert_eq!(MemoryEventLog::default().load_where(9, &keep).unwrap(), []);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_missing_log_hashes_like_an_empty_log() {
        // 恢复记录要存 `history_sha256`，它必须是 64 位十六进制。事件簿尚未创建时
        // 若返回空字符串，记录就无法通过校验；两种「没有事件」的情形须给出同一个值。
        let root = temp_root("missing-log");
        let mut log = EventLog::new(&root);
        let missing = log.history_sha256_at_most(0).unwrap().unwrap();
        assert_eq!(
            missing, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            "不存在的日志应等于空输入的 SHA-256"
        );
        // 建一个存在但零事件的文件，摘要必须相同。
        log.append(0, &[]).unwrap();
        assert_eq!(log.history_sha256_at_most(0).unwrap().unwrap(), missing);
    }

    #[test]
    fn torn_tail_is_ignored_then_trimmed() {
        let root = temp_root("torn");
        let mut log = EventLog::new(&root);
        log.append(0, &[CourtEvent::Founded(GovernanceMode::Chancellor)])
            .unwrap();
        // 模拟写到一半时崩溃。
        let mut file = OpenOptions::new().append(true).open(&log.path).unwrap();
        file.write_all(b"v1\tREFORMED\tcab").unwrap();
        drop(file); // Windows 删不掉仍开着的文件。
        assert_eq!(log.load().unwrap().len(), 1);
        log.append(1, &[reform(GovernanceMode::DirectRule)])
            .unwrap();
        assert_eq!(
            log.load().unwrap(),
            [
                CourtEvent::Founded(GovernanceMode::Chancellor),
                reform(GovernanceMode::DirectRule)
            ]
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn incremental_reads_see_other_writers_and_survive_replacement() {
        use GovernanceMode::*;
        let root = temp_root("incremental");
        let (mut a, mut b) = (EventLog::new(&root), EventLog::new(&root));
        assert_eq!(a.load_since(0).unwrap(), []);
        a.append(0, &[CourtEvent::Founded(Chancellor)]).unwrap();
        assert_eq!(a.load_since(1).unwrap(), []);
        // b 追加两条：a 只读到新增的两条；a 的游标随后据此核对追加。
        b.append(1, &[reform(Cabinet), reform(DirectRule)]).unwrap();
        assert_eq!(
            a.load_since(1).unwrap(),
            [reform(Cabinet), reform(DirectRule)]
        );
        assert!(matches!(
            a.append(1, &[reform(Chancellor)]),
            Err(StorageError::Conflict {
                expected: 1,
                actual: 3
            })
        ));
        a.append(3, &[reform(Chancellor)]).unwrap();
        // 游标超前于调用者：从头读，跳过已有的。
        assert_eq!(
            a.load_since(2).unwrap(),
            [reform(DirectRule), reform(Chancellor)]
        );
        assert!(matches!(
            b.load_since(9),
            Err(StorageError::Conflict {
                expected: 9,
                actual: 4
            })
        ));
        // 坏行的行号按全文计。
        let mut file = OpenOptions::new().append(true).open(&a.path).unwrap();
        file.write_all(b"v1\tREFORMED\tnope\n").unwrap();
        drop(file);
        assert!(matches!(
            a.load_since(4),
            Err(StorageError::Corrupt { line: 5, .. })
        ));
        // 文件被删除重建（更短、内容不同）：游标作废，从头读。
        fs::remove_file(&a.path).unwrap();
        b.append(0, &[CourtEvent::Founded(Cabinet)]).unwrap();
        assert!(matches!(
            a.load_since(4),
            Err(StorageError::Conflict { actual: 1, .. })
        ));
        assert_eq!(a.load().unwrap(), [CourtEvent::Founded(Cabinet)]);
        // 重建得更长、游标处不在行首：同样从头读。
        fs::remove_file(&a.path).unwrap();
        let long = CourtEvent::EmperorRetreat(true);
        b.append(0, &[reform(Cabinet), long.clone(), long.clone()])
            .unwrap();
        // 已有的一条不再可信：报冲突，调用者从头读。
        assert!(matches!(
            a.load_since(1),
            Err(StorageError::Conflict { actual: 3, .. })
        ));
        assert_eq!(a.load_since(1).unwrap(), [long.clone(), long]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn inspect_reports_the_oldest_release_that_can_open_the_log() {
        let root = temp_root("inspect");
        let log = EventLog::new(&root);
        let path = root.join(".ziyuan/court.log");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // v0.1 写下的事件簿：v0.1 即可打开。
        fs::write(
            &path,
            "v1\tFOUNDED\tchancellor\nv1\tEDICT\t1\tworks\te69fa5\n",
        )
        .unwrap();
        let r = log.inspect().unwrap();
        assert_eq!((r.events, r.readable_since, r.first_needing), (2, 1, None));
        // 第 3 行复核（v0.3 起）、第 4 行授外藩的诏令（v0.5 起）、末尾残行。
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"v1\tRETREAT\t1\nv1\tEDICT\t2\tworks\t78\tmcp:docs\t2e\nv1\tAPPRO")
            .unwrap();
        let r = log.inspect().unwrap();
        assert_eq!((r.events, r.torn_tail), (4, true));
        assert_eq!(
            (r.readable_since, r.first_needing),
            (5, Some((4, "edict".into())))
        );
        assert!(r.problem.is_none());
        // 更新版本写入的一行：指出行号，其后不查。
        fs::write(
            &path,
            "v1\tFOUNDED\tchancellor\nv1\tCOURT_BANQUET\t1\nv1\tRETREAT\t1\n",
        )
        .unwrap();
        let r = log.inspect().unwrap();
        assert!(
            matches!(r.problem, Some(StorageError::Newer { line: 2, .. })),
            "{r:?}"
        );
        assert_eq!((r.events, r.readable_since), (2, 1));
    }

    #[test]
    fn translation_events_need_release_1_2_0() {
        let root = temp_root("inspect-translation");
        let log = EventLog::new(&root);
        let path = root.join(".ziyuan/court.log");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let reopen = codec::encode_event(&CourtEvent::TranslationReopened {
            project: "0123456789abcdef0123456789abcdef".into(),
            block: "c0001-b0001".into(),
            reason: "重译".into(),
        });
        fs::write(&path, format!("v1\tFOUNDED\tchancellor\n{reopen}\n")).unwrap();
        let r = log.inspect().unwrap();
        assert!(r.problem.is_none(), "{r:?}");
        assert_eq!(
            (r.readable_since, r.first_needing),
            (17, Some((2, "transreopen".into())))
        );
        assert_eq!(release_name(r.readable_since), "1.2.0");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn events_from_a_newer_version_ask_for_an_upgrade() {
        let root = temp_root("newer");
        let mut log = EventLog::new(&root);
        log.append(0, &[CourtEvent::Founded(GovernanceMode::Chancellor)])
            .unwrap();
        let mut file = OpenOptions::new().append(true).open(&log.path).unwrap();
        file.write_all(b"v1\tCOURT_BANQUET\t1\n").unwrap();
        drop(file);
        let err = log.load_since(1).unwrap_err();
        assert!(matches!(err, StorageError::Newer { line: 2, .. }), "{err}");
        assert!(err.to_string().contains("请升级"), "{err}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn executor_lock_is_exclusive_until_dropped() {
        let root = temp_root("executor");
        let log = EventLog::new(&root);
        let held = log.try_lock_executor().unwrap();
        assert!(held.is_some());
        assert!(EventLog::new(&root).try_lock_executor().unwrap().is_none());
        drop(held);
        assert!(log.try_lock_executor().unwrap().is_some());
        fs::remove_dir_all(root).unwrap();
    }
}
