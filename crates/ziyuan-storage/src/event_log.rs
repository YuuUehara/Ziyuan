use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use ziyuan_core::CourtEvent;

use crate::{EventStore, Snapshot, StorageError, codec};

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
    pub(crate) path: PathBuf,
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

/// [`EventLog::inspect`] 的结果（`ziyuan migrate` 所用）。
#[derive(Debug)]
pub struct LogReport {
    /// 完整的事件行数（不含末尾未写完的残行）。
    pub events: usize,
    /// 末尾有未写完的残行（下次追加前截掉）。
    pub torn_tail: bool,
    /// 打开整本事件簿至少要哪个发布版本：[`crate::RELEASES`] 中的序号（从 1 起，见 [`crate::release_name`]）；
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
