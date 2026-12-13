//! 索引格式：信封、完整性标记、逐条一致性校验与「先写临时文件再改名」的发布。
//!
//! 索引是**可重建的派生数据**：删掉不损失任何权威资料。因此损坏、格式更新、维度变化
//! 一律拒绝使用并提示重建，**绝不**重置为空后假装最新；也绝不「尽力使用」其中一部分记录。
//!
//! 文件形态（`.ziyuan/memory/index.json`）：
//!
//! ```text
//! {
//!   "format_version": 3,
//!   "signature": { "provider": …, "model": …, "revision": …, "dim": …, "metric": … },
//!   "watermark":  { "events": …, "history_sha256": …, "history_bytes": …, "generation": … },
//!   "records": [ … ],
//!   "vectors": [ … ],
//!   "integrity": { "count": …, "sha256": … }
//! }
//! ```
//!
//! `integrity.sha256` 覆盖排序后的记录和与之对齐的向量。记录数组用 `serde_json::to_vec`，且记录
//! 必须先按身份排序（`project`、`chapter`、`block`、`paragraph`，全同则按 `workspace_id`
//! 兜底，再全同则按记录的规范编码兜底，使排序成为全序）。排序**是格式的一部分**：同一组
//! 记录无论以什么顺序交进来，都必须编出同一串字节。
//!
//! 摘要**看不见顺序**——它算在排好序的字节上，乱序的文件摘要照样对得上。因此解码时另有
//! 一道显式的顺序核对：文件的记录顺序必须等于规范顺序，否则按损坏拒收（见 [`MemoryIndex::decode`]）。
//! 只靠摘要就会把乱序文件当成合格索引读出来，而读出的对象不再与 `encode` 的产出逐字节相同。
//!
//! 身份的**唯一性**同样是格式的一部分：同一段落只能有一条记录（重新定稿是**换掉**现行版本，
//! 不是并排堆两条）。编码前发现重复即拒收，绝不让「同一身份、不同内容」的两条记录靠输入
//! 顺序决定谁先谁后。

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::MemoryError;
use crate::embed::ModelSignature;
use crate::record::{Identity, MemoryRecord, Watermark, sha256_hex};
use crate::watermark::{WatermarkReader, require_publishable};

/// 本版认识的索引格式版本。第 3 版起把向量写进索引，查询时不再重发原文。
pub const FORMAT_VERSION: u64 = 3;

/// `.ziyuan/` 下的记忆库目录（相对工作区根）。
const MEMORY_DIR: [&str; 2] = [".ziyuan", "memory"];
/// 索引文件名。
const INDEX_FILE: &str = "index.json";
/// 排他锁文件名，与 `translation::DirLock` 同名同义。
const LOCK_FILE: &str = ".lock";
const LOCK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
const LOCK_POLL: std::time::Duration = std::time::Duration::from_millis(10);

/// 完整性标记：记录条数与记录数组规范编码的摘要。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
struct Integrity {
    count: usize,
    sha256: String,
}

/// 写出去的整个对象。
#[derive(Serialize)]
struct Envelope<'a> {
    format_version: u64,
    signature: &'a ModelSignature,
    watermark: &'a Watermark,
    records: &'a [MemoryRecord],
    vectors: &'a [Vec<f32>],
    integrity: Integrity,
}

/// 只读版本号。旧文件可以没有后来的字段，不能在这里用 `deny_unknown_fields`。
#[derive(Deserialize)]
struct FormatHeader {
    format_version: u64,
}

/// 读进来的整个对象。字段形状与写出去的相同，`deny_unknown_fields` 防止夹带。
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
struct RawEnvelope {
    format_version: u64,
    signature: ModelSignature,
    watermark: Watermark,
    records: Vec<MemoryRecord>,
    vectors: Vec<Vec<f32>>,
    integrity: Integrity,
}

/// 一份索引：信封签名、水位、记录，以及建库时算好的向量。
///
/// 向量与记录一一对应，顺序相同。查询只把当次查询文字交给嵌入服务。
#[derive(Clone, Debug)]
pub struct MemoryIndex {
    pub format_version: u64,
    pub signature: ModelSignature,
    pub watermark: Watermark,
    pub records: Vec<MemoryRecord>,
    pub vectors: Vec<Vec<f32>>,
}

impl PartialEq for MemoryIndex {
    fn eq(&self, other: &Self) -> bool {
        self.format_version == other.format_version
            && self.signature == other.signature
            && self.watermark == other.watermark
            && self.records == other.records
            && vectors_eq(&self.vectors, &other.vectors)
    }
}

impl Eq for MemoryIndex {}

fn vectors_eq(left: &[Vec<f32>], right: &[Vec<f32>]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(a, b)| {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
        })
}

impl MemoryIndex {
    /// 编成索引文件字节：外层美观排版并带末尾换行（仓库惯例）。
    ///
    /// **排版只在外层**：记录数组也是美观排版的一部分，逐条多行；紧凑编码只用在
    /// `integrity.sha256` 的计算上（`serde_json::to_vec`），与文件里的排版无关。
    ///
    /// 记录在这里先查身份唯一性、再排序，摘要按排序后的字节算。记录或信封签名不合法
    /// 即拒绝编码——宁可编不出来，也不写出会被自己拒收的文件。
    pub fn encode(&self) -> Result<Vec<u8>, MemoryError> {
        self.signature.validate().map_err(MemoryError::Invalid)?;
        for record in &self.records {
            record.validate_format()?;
        }
        // 先查重再排序：排序是全序，重复身份也能排出确定顺序，但那会让「同一身份、不同内容」
        // 的两条记录悄悄共存，且谁先谁后由输入顺序决定。设计中重新定稿是换掉现行版本，
        // 因此重复就是调用方的错，宁可编不出来。
        require_unique_identities(&self.records).map_err(MemoryError::Invalid)?;
        self.check_vectors()?;
        let records = sorted_records(&self.records)?;
        let order = record_order(&self.records)?;
        let vectors = order
            .iter()
            .map(|index| self.vectors[*index].clone())
            .collect::<Vec<_>>();
        let integrity = Integrity {
            count: records.len(),
            sha256: sha256_hex(&integrity_bytes(&records, &vectors)?),
        };
        let envelope = Envelope {
            format_version: self.format_version,
            signature: &self.signature,
            watermark: &self.watermark,
            records: &records,
            vectors: &vectors,
            integrity,
        };
        let mut bytes = serde_json::to_vec_pretty(&envelope)
            .map_err(|e| MemoryError::Corrupt(format!("索引无法序列化: {e}")))?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// 解码并校验整份索引；任一处不合格即整份拒收，**绝不**返回部分索引。
    ///
    /// 除摘要之外还显式核对记录顺序：摘要算在规范顺序的字节上，乱序文件的摘要照样对得上，
    /// 只比摘要就会读出一份与 `encode` 产出不再逐字节相同的对象。
    pub fn decode(bytes: &[u8]) -> Result<Self, MemoryError> {
        // 先只读版本。旧索引没有 vectors 字段，整份反序列化会报缺字段，盖住「请重建」。
        let header: FormatHeader = serde_json::from_slice(bytes)
            .map_err(|e| MemoryError::Corrupt(format!("无法解码: {e}")))?;
        if header.format_version == 0 {
            return Err(MemoryError::Corrupt("索引格式 0 不受支持".into()));
        }
        if header.format_version < FORMAT_VERSION {
            return Err(MemoryError::Corrupt("索引格式过旧，请重建".into()));
        }
        if header.format_version > FORMAT_VERSION {
            return Err(MemoryError::Newer {
                found: header.format_version,
                supported: FORMAT_VERSION,
            });
        }
        let raw: RawEnvelope = serde_json::from_slice(bytes)
            .map_err(|e| MemoryError::Corrupt(format!("无法解码: {e}")))?;
        raw.signature
            .validate()
            .map_err(|reason| MemoryError::Corrupt(format!("信封签名不合规: {reason}")))?;
        if raw.integrity.count != raw.records.len() {
            return Err(MemoryError::Corrupt(format!(
                "记录条数不符: integrity.count 为 {}，实有 {} 条",
                raw.integrity.count,
                raw.records.len()
            )));
        }
        if raw.vectors.len() != raw.records.len() {
            return Err(MemoryError::Corrupt("向量条数与记录不符".into()));
        }
        for vector in &raw.vectors {
            if vector.len() != raw.signature.dim || vector.iter().any(|value| !value.is_finite()) {
                return Err(MemoryError::Corrupt("向量维度或数值不合规".into()));
            }
        }
        let canonical = integrity_bytes(&raw.records, &raw.vectors)?;
        if raw.integrity.sha256 != sha256_hex(&canonical) {
            return Err(MemoryError::Corrupt(
                "integrity.sha256 与记录内容不符".into(),
            ));
        }
        // 摘要看不见顺序，所以这里单独核对。经过这一关，`raw.records` 就是规范顺序，
        // 读出的对象与 `encode` 的产出逐字节相同。
        if raw.records != sorted_records(&raw.records)? {
            return Err(MemoryError::Corrupt(
                "记录未按规范顺序排列；索引损坏可删去，重建即可".into(),
            ));
        }
        // 与 `encode` 对称：手写或旧版写入的文件同样可能带进两条同身份记录，而排序是全序，
        // 它们会整整齐齐地排在一起、摘要照样配平——不在这里拒，旧译文就能与新译文并存。
        require_unique_identities(&raw.records).map_err(MemoryError::Corrupt)?;
        for record in &raw.records {
            let label = record_label(&record.identity);
            record
                .validate_format()
                .map_err(|e| corrupt_record(&label, "格式不合规", &e))?;
            // 记录里的签名／水位是冗余副本：一旦与信封走散，检索就会拿着与构建时不同的
            // 签名或水位去算，而这种错配没有别的地方能发现。逐条比对，任一条不符即整份拒收。
            if !raw.signature.matches(&record.embedding) {
                return Err(MemoryError::Corrupt(format!(
                    "记录 {label} 的嵌入签名与索引信封不一致"
                )));
            }
            if record.watermark != raw.watermark {
                return Err(MemoryError::Corrupt(format!(
                    "记录 {label} 的水位与索引信封不一致"
                )));
            }
        }
        Ok(Self {
            format_version: raw.format_version,
            signature: raw.signature,
            watermark: raw.watermark,
            records: raw.records,
            vectors: raw.vectors,
        })
    }

    /// 发布到 `<root>/.ziyuan/memory/index.json`，返回写下的路径。
    ///
    /// 先编码、后建目录：这份索引因记录不合规而编不出来时，不该在磁盘上留下一个空的
    /// `memory/`，让人误以为「建过但没内容」。目录不存在就建；写入走 [`DirLock`]
    /// （`<root>/.ziyuan/memory/.lock`，超时 5 秒），再「同目录临时文件 → 刷盘 → 改名」。
    /// 绝不写到 `.ziyuan/memory/` 之外。
    ///
    /// 只覆盖 `index.json`：它存在但是坏的，发布就把它整个换掉（索引是派生数据，
    /// 覆盖坏文件正是想要的结果）。
    pub fn publish(&self, root: &Path) -> Result<PathBuf, MemoryError> {
        let bytes = self.encode()?;
        let dir = memory_dir(root);
        fs::create_dir_all(&dir)?;
        let path = dir.join(INDEX_FILE);
        let _lock = DirLock::acquire(&dir)?;
        write_atomic(&path, &bytes)?;
        Ok(path)
    }

    /// 发布，但先重读一次水位：与索引里记的不一致就不写。
    ///
    /// 「记的水位」是构建开始时拍下的（[`Self::watermark`]），`read` 是发布前这一刻的实况。
    /// 两者对不上（资料变了，或工作区还有未收尾的受管写入）就整批放弃，磁盘上原有的索引
    /// 一字不动——留着旧索引好过发布一份说不清覆盖到哪一步的新索引。
    ///
    /// `read` 由调用方注入：生产里是去读事件簿与世代，测试里可以给一个反例闭包，
    /// 从而不必造真实并发就能测「构建期间事件簿变了」。
    pub fn publish_checked(
        &self,
        root: &Path,
        read: WatermarkReader<'_>,
    ) -> Result<PathBuf, MemoryError> {
        let after = read()?;
        require_publishable(&self.watermark, &after)?;
        self.publish(root)
    }

    /// 读 `<root>/.ziyuan/memory/index.json`；不存在即 `Ok(None)`。
    ///
    /// 存在但损坏是**错误**，绝不是 `None`：把损坏当成「还没建过」就等于悄悄重置。
    ///
    /// 这里**不取共享锁**：读只碰一个路径，与 [`Self::publish`] 的改名是原子的，没必要
    /// 为此付出锁的文件句柄。代价是读的这一刻可能正好撞上改名——此时要么读到旧的完整
    /// 内容，要么在极窄的窗口里失败。索引是派生数据，这种瞬时失败可以接受：调用方重试
    /// 一次，或直接重建即可。
    pub fn load(root: &Path) -> Result<Option<Self>, MemoryError> {
        let path = index_path(root);
        match fs::read(&path) {
            Ok(bytes) => Self::decode(&bytes).map(Some),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}

/// `<root>/.ziyuan/memory/index.json`。
pub fn index_path(root: &Path) -> PathBuf {
    memory_dir(root).join(INDEX_FILE)
}

fn memory_dir(root: &Path) -> PathBuf {
    MEMORY_DIR
        .iter()
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

/// 按身份排序：`(project, chapter, block, paragraph)`，全同则按 `workspace_id` 兜底，
/// 再全同则按记录自身的规范编码兜底。前者保证同一组记录无论输入顺序都编出同一串字节；
/// 后者让排序成为**全序**——将来 `Identity` 若加了字段而这里没跟上，也不会退化成
/// 「同身份记录按输入顺序排列」（`sort_by` 是稳定排序，稳定正是问题：它对「谁先谁后」
/// 不吭声，输入顺序就这么渗进了输出字节）。
fn sorted_records(records: &[MemoryRecord]) -> Result<Vec<MemoryRecord>, MemoryError> {
    // 每条记录的规范编码只算一次：既是兜底排序键，也与摘要用的是同一串字节。
    let mut keyed: Vec<(Vec<u8>, &MemoryRecord)> = Vec::with_capacity(records.len());
    for record in records {
        keyed.push((record_bytes(record)?, record));
    }
    keyed.sort_by(|(left_bytes, left), (right_bytes, right)| {
        sort_key(&left.identity)
            .cmp(&sort_key(&right.identity))
            .then_with(|| left_bytes.cmp(right_bytes))
    });
    Ok(keyed
        .into_iter()
        .map(|(_, record)| record.clone())
        .collect())
}

fn sort_key(identity: &Identity) -> (&str, &str, &str, &str, &str) {
    (
        &identity.project,
        &identity.chapter,
        &identity.block,
        &identity.paragraph,
        &identity.workspace_id,
    )
}

/// 一条记录的紧凑编码。
fn record_bytes(record: &MemoryRecord) -> Result<Vec<u8>, MemoryError> {
    serde_json::to_vec(record).map_err(|e| MemoryError::Corrupt(format!("记录无法序列化: {e}")))
}

/// 同一身份只能有一条记录：重新定稿是**替换**现行版本，不是并排堆两条。
///
/// 少了这一关，两条同身份不同内容的记录会被稳定排序按输入顺序编出去，输入顺序一变字节就变，
/// 而旧版本还能与新的那条共存——检索时命中哪一条全看排序位置。
///
/// 返回的是原因文本而非错误变体：同一个不变量在 `encode` 里是调用方给错了记录（`Invalid`），
/// 在 `decode` 里是文件本身坏了（`Corrupt`），下一步该做什么不一样，由调用方决定归类。
fn require_unique_identities(records: &[MemoryRecord]) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for record in records {
        if !seen.insert(sort_key(&record.identity)) {
            return Err(format!(
                "同一段落只能有一条记录: {}",
                record_label(&record.identity)
            ));
        }
    }
    Ok(())
}

/// 记录的规范编码：先排序，再 `serde_json::to_vec`。`integrity.sha256` 就是这个摘要。
fn record_order(records: &[MemoryRecord]) -> Result<Vec<usize>, MemoryError> {
    let mut keyed = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        keyed.push((record_bytes(record)?, index));
    }
    keyed.sort_by(|(left_bytes, left), (right_bytes, right)| {
        sort_key(&records[*left].identity)
            .cmp(&sort_key(&records[*right].identity))
            .then_with(|| left_bytes.cmp(right_bytes))
    });
    Ok(keyed.into_iter().map(|(_, index)| index).collect())
}

fn integrity_bytes(records: &[MemoryRecord], vectors: &[Vec<f32>]) -> Result<Vec<u8>, MemoryError> {
    let mut bytes = canonical_record_bytes(records)?;
    for vector in vectors {
        bytes.extend((vector.len() as u32).to_le_bytes());
        for value in vector {
            bytes.extend(value.to_le_bytes());
        }
    }
    Ok(bytes)
}

impl MemoryIndex {
    fn check_vectors(&self) -> Result<(), MemoryError> {
        if self.vectors.len() != self.records.len() {
            return Err(MemoryError::Invalid("向量条数与记录不符".into()));
        }
        for vector in &self.vectors {
            if vector.len() != self.signature.dim || vector.iter().any(|value| !value.is_finite()) {
                return Err(MemoryError::Invalid("向量维度或数值不合规".into()));
            }
        }
        Ok(())
    }
}

fn canonical_record_bytes(records: &[MemoryRecord]) -> Result<Vec<u8>, MemoryError> {
    serde_json::to_vec(&sorted_records(records)?)
        .map_err(|e| MemoryError::Corrupt(format!("记录无法序列化: {e}")))
}

/// 记录的身份标签：只含 ID，不含原文、译文或路径。
fn record_label(identity: &Identity) -> String {
    format!(
        "{}/{}/{}/{}",
        identity.project, identity.chapter, identity.block, identity.paragraph
    )
}

/// 把记录级的错误包成整份索引的 [`MemoryError::Corrupt`]。
///
/// 逐项列出而不是留一个 `other => other.clone()` 的兜底：新增错误种类时编译器会在这里
/// 提醒「想清楚它该不该被包成损坏」，而不是默默透传过去、让调用方以为记录坏了。
fn corrupt_record(label: &str, what: &str, cause: &MemoryError) -> MemoryError {
    match cause {
        MemoryError::Invalid(reason) => {
            MemoryError::Corrupt(format!("记录 {label} {what}: {reason}"))
        }
        // 记录级校验只报 `Invalid`；其余种类说明这个包装器用错了地方。原样透传，
        // 让真正的种类（配置、IO、新版本、签名不符、资料漂移、待收尾）不被伪装成损坏。
        other @ (MemoryError::Unavailable
        | MemoryError::Config(_)
        | MemoryError::Corrupt(_)
        | MemoryError::Newer { .. }
        | MemoryError::SignatureMismatch { .. }
        | MemoryError::Stale { .. }
        | MemoryError::RecoveryPending { .. }
        | MemoryError::Io { .. }) => other.clone(),
    }
}

/// 写普通文件：先写同目录临时文件、刷盘，再改名覆盖，最后刷目录项。失败时删掉临时文件。
///
/// 刷目录项是**尽力而为**：此时新内容已经就位，报错只会让调用方以为没写成。对索引这种
/// 可重建的派生数据，断电后丢了目录项也不过是 `load` 读不到（`Ok(None)`）后重建一次；
/// 因此这里不返回目录刷盘的错误，比照 `ziyuan-storage` 的 `json_file::sync_dir`。
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), MemoryError> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().ok_or_else(|| MemoryError::Io {
        reason: "索引路径没有上级目录".into(),
    })?;
    let name = path.file_name().ok_or_else(|| MemoryError::Io {
        reason: "索引路径没有文件名".into(),
    })?;
    let (tmp, mut file) = loop {
        let mut tmp_name = std::ffi::OsString::from(".");
        tmp_name.push(name);
        tmp_name.push(format!(
            ".{}.{}.tmp",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let tmp = dir.join(tmp_name);
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    match written.and_then(|()| fs::rename(&tmp, path)) {
        Ok(()) => {
            sync_dir(dir);
            Ok(())
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e.into())
        }
    }
}

/// 改名后刷目录项，使替换在断电后也持久。只是尽力而为，见 [`write_atomic`]。
/// Windows 的 std 打不开目录句柄，跳过。
fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(dir) = File::open(dir) {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// 记忆库目录的排他锁：读改写期间不让另一个进程同时写。模式照 `translation::DirLock`。
struct DirLock {
    _file: File,
}

impl DirLock {
    /// 锁 `dir/.lock`；锁文件本身留在目录里（无内容）。
    fn acquire(dir: &Path) -> Result<Self, MemoryError> {
        let path = dir.join(LOCK_FILE);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)?;
        let started = std::time::Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Self { _file: file }),
                Err(fs::TryLockError::WouldBlock) => {}
                Err(fs::TryLockError::Error(e)) => return Err(e.into()),
            }
            let waited = started.elapsed();
            if waited >= LOCK_TIMEOUT {
                // 消息不带路径：本 crate 的消息只含固定原因、字段名与版本号，
                // 绝对路径既会泄露目录布局，也不便贴进问题单。
                return Err(MemoryError::Io {
                    reason: format!(
                        "记忆库被另一个紫垣进程占用超过 {} 秒；请稍后重试",
                        LOCK_TIMEOUT.as_secs()
                    ),
                });
            }
            std::thread::sleep(LOCK_POLL.min(LOCK_TIMEOUT - waited));
        }
    }
}

#[cfg(test)]
mod tests;
