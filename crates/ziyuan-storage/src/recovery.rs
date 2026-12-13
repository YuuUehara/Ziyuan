//! 恢复记录：应用改动前写下的、带校验和的独立记录，供崩溃后核对项目文件。
//!
//! 记录只描述一次应用尝试的参照（任务、事件、目标文件前后哈希），不是已交付事务：
//! 写入方须自行处理落盘顺序与项目内的真实内容，本模块只负责编解码与格式校验。
mod validation;

pub use validation::{SceneEvidence, classify_scene};

use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use validation::{validate_record, validate_record_v2};
use ziyuan_core::TranslationSource;

/// 本版默认写入的恢复记录格式版本。
pub const RECOVERY_FORMAT: u64 = 1;
/// 第二版恢复记录：显式区分模型与人工来源。本版只读，不默认写入。
pub const RECOVERY_FORMAT_V2: u64 = 2;
/// 恢复记录的字节上限（8 MiB）。
pub const MAX_RECORD_BYTES: usize = 8 * 1024 * 1024;

/// 记录所处的阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordState {
    Prepared,
    Published,
    Completed,
    Abandoned,
}

/// 单个文件的存在状态；存在的文件记下其内容哈希。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "state",
    content = "sha256",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum FileState {
    Absent,
    Present(String),
}

/// 一处目标文件：相对工作区根的路径，应用前后的状态。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TargetState {
    pub path: String,
    pub before: FileState,
    pub after: FileState,
}

/// 来源：此次应用对应的事件簿位置。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplicationSource {
    pub task: u64,
    pub changes_version: String,
    pub skipped: Vec<u32>,
}

/// 第二版模型来源：字段与第一版相同，但必须显式带 `kind: model`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelApplication {
    pub task: u64,
    pub changes_version: String,
    pub skipped: Vec<u32>,
}

/// 第二版人工来源。准奏操作身份以记录顶层的 `operation_id` 为唯一值。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HumanApplication {
    pub project: String,
    pub block: String,
    pub approval_request_id: String,
    pub approval_request_hash: String,
    pub previous: TranslationSource,
    pub target_format: String,
    pub logical_path: String,
    pub before: Option<String>,
    pub after: String,
}

/// 第二版来源分支：不猜、不许字段跨分支。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ApplicationV2 {
    Model(ModelApplication),
    Human(HumanApplication),
}

/// 第二版恢复记录：外壳与第一版相同，来源改为显式分支。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryRecordV2 {
    pub operation_id: String,
    pub workspace: PathBuf,
    pub generation_before: u64,
    pub generation_after: u64,
    pub state: RecordState,
    pub application: ApplicationV2,
    pub events: EventBatch,
    pub targets: Vec<TargetState>,
}

/// 解码结果：调用方按来源分派，第一版含义不变。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodedRecovery {
    V1(RecoveryRecord),
    V2(RecoveryRecordV2),
}

/// 记录内直接保存的事件行，免去重建时另读事件簿。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventBatch {
    pub expected_events: u64,
    pub expected_bytes: u64,
    pub history_sha256: String,
    pub encoded_events: Vec<String>,
}

/// 一份恢复记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryRecord {
    pub operation_id: String,
    pub workspace: PathBuf,
    pub generation_before: u64,
    pub generation_after: u64,
    pub state: RecordState,
    pub application: ApplicationSource,
    pub events: EventBatch,
    pub targets: Vec<TargetState>,
}

/// 恢复记录的编解码错误。只为固定的原因或版本号，不含记录内容。
#[derive(Debug)]
pub enum RecoveryError {
    /// 超过上限 `limit` 字节。
    TooLarge { limit: usize },
    /// 由更新版本的紫垣写入，本版只支持 `supported`。
    Newer { found: u64, supported: u64 },
    /// 格式或内容不合法。
    Corrupt(String),
}
impl fmt::Display for RecoveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { limit } => {
                write!(f, "恢复记录超过上限 {limit} 字节")
            }
            Self::Newer { found, supported } => write!(
                f,
                "恢复记录格式 {found} 由更新版本的紫垣写入，本版只支持 {supported}，请升级 ziyuan 后再打开"
            ),
            Self::Corrupt(reason) => write!(f, "恢复记录损坏: {reason}"),
        }
    }
}
impl std::error::Error for RecoveryError {}

/// 编码一份恢复记录：先校验内容，再整体加上格式版本与校验和。
pub fn encode_record(record: &RecoveryRecord) -> Result<Vec<u8>, RecoveryError> {
    validate_record(record)?;
    let record_bytes = to_bytes(record)?;
    let envelope = EnvelopeRef::<RecoveryRecord> {
        format_version: RECOVERY_FORMAT,
        sha256: &checksum(&record_bytes),
        record,
    };
    let bytes = to_bytes(&envelope)?;
    match bytes.len() > MAX_RECORD_BYTES {
        true => Err(RecoveryError::TooLarge {
            limit: MAX_RECORD_BYTES,
        }),
        false => Ok(bytes),
    }
}

/// 编码第二版恢复记录。本版命令行不写入第二版，也没有人工准奏调用点；
/// 导出它只为构造和核对协议样本，不改变第一版默认写入。
pub fn encode_record_v2(record: &RecoveryRecordV2) -> Result<Vec<u8>, RecoveryError> {
    validate_record_v2(record)?;
    let record_bytes = to_bytes(record)?;
    let envelope = EnvelopeRef::<RecoveryRecordV2> {
        format_version: RECOVERY_FORMAT_V2,
        sha256: &checksum(&record_bytes),
        record,
    };
    let bytes = to_bytes(&envelope)?;
    match bytes.len() > MAX_RECORD_BYTES {
        true => Err(RecoveryError::TooLarge {
            limit: MAX_RECORD_BYTES,
        }),
        false => Ok(bytes),
    }
}

/// 解码一份恢复记录：先看大小，再看格式版本，最后校验和与内容。
///
/// 校验和只表明字节未被改动，不是身份认证；字段顺序与空白可以重排，
/// 校验的是记录本身的固定序列化。
pub fn decode_record(bytes: &[u8]) -> Result<RecoveryRecord, RecoveryError> {
    let version = peek_version(bytes)?;
    if version != RECOVERY_FORMAT {
        return Err(RecoveryError::Newer {
            found: version,
            supported: RECOVERY_FORMAT,
        });
    }
    let record = decode_envelope::<RecoveryRecord>(bytes, version)?;
    validate_record(&record)?;
    Ok(record)
}

/// 第二版恢复记录也按完整信封读取；第一版默认写入路径不变。
pub fn decode_record_any(bytes: &[u8]) -> Result<DecodedRecovery, RecoveryError> {
    let version = peek_version(bytes)?;
    match version {
        RECOVERY_FORMAT => {
            let record = decode_envelope::<RecoveryRecord>(bytes, version)?;
            validate_record(&record)?;
            Ok(DecodedRecovery::V1(record))
        }
        RECOVERY_FORMAT_V2 => {
            let record = decode_envelope::<RecoveryRecordV2>(bytes, version)?;
            validate_record_v2(&record)?;
            Ok(DecodedRecovery::V2(record))
        }
        found => Err(RecoveryError::Newer {
            found,
            supported: RECOVERY_FORMAT_V2,
        }),
    }
}

/// 只看大小与版本号：其余字段不认识也能认出「由更新版本写入」。
fn peek_version(bytes: &[u8]) -> Result<u64, RecoveryError> {
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(RecoveryError::TooLarge {
            limit: MAX_RECORD_BYTES,
        });
    }
    let header: Header =
        serde_json::from_slice(bytes).map_err(|_| corrupt("不是合法的 JSON 对象"))?;
    if header.format_version == 0 {
        return Err(corrupt("不支持的格式版本"));
    }
    Ok(header.format_version)
}

/// 解析外壳，并按记录类型固定字段序核对校验和。
fn decode_envelope<T>(bytes: &[u8], version: u64) -> Result<T, RecoveryError>
where
    T: serde::de::DeserializeOwned + Serialize,
{
    // 外壳、记录及嵌套来源均严格解析，未知字段直接拒绝，
    // 不能先丢掉来源标签再用旧布局通过校验和。
    let envelope: Envelope<T> =
        serde_json::from_slice(bytes).map_err(|_| corrupt("字段缺失或含有未知字段"))?;
    if envelope.format_version != version {
        return Err(corrupt("格式版本不一致"));
    }
    if !envelope.sha256.starts_with("sha256:") || envelope.sha256.len() != 7 + 64 {
        return Err(corrupt("校验和格式不合法"));
    }
    let digest = envelope
        .sha256
        .get(7..)
        .ok_or_else(|| corrupt("校验和格式不合法"))?;
    if !is_sha256(digest) {
        return Err(corrupt("校验和格式不合法"));
    }
    // 按记录类型固定字段序重新序列化，与原文的空白、字段次序无关。
    let record_bytes = to_bytes(&envelope.record)?;
    if !checksum_matches(&record_bytes, &digest_bytes(digest)) {
        return Err(corrupt("校验和不符"));
    }
    Ok(envelope.record)
}

fn checksum_matches(bytes: &[u8], expected: &[u8]) -> bool {
    // 上限只有 8 MiB，一次算完；先算再比，避免分块拼接的边界错误。
    digest(bytes).as_ref() == expected
}

/// 固定布局的校验和外壳；`sha256` 覆盖 `record` 按 `RecoveryRecord` 字段序序列化的字节。
/// 编码时借入记录（不另存副本），解码时取回记录。
#[derive(Serialize)]
struct EnvelopeRef<'a, T> {
    format_version: u64,
    sha256: &'a str,
    record: &'a T,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "T: Deserialize<'de>"))]
struct Envelope<T> {
    /// 只作严格解析的字段之一：版本已由 [`Header`] 判定，这里再核对它存在、不重复且一致。
    format_version: u64,
    sha256: String,
    record: T,
}

/// 只读版本号的头部：旧版记录即便其余字段不认识，也能认出「由更新版本写入」。
#[derive(Deserialize)]
struct Header {
    format_version: u64,
}

fn corrupt(reason: &str) -> RecoveryError {
    RecoveryError::Corrupt(reason.into())
}

/// 以 8 MiB 为上限序列化：写出过程中越界即停，不产出超限的缓冲。
fn to_bytes<T: Serialize>(value: &T) -> Result<Vec<u8>, RecoveryError> {
    to_bounded(value, MAX_RECORD_BYTES)
}

fn to_bounded<T: Serialize>(value: &T, limit: usize) -> Result<Vec<u8>, RecoveryError> {
    let mut out = BoundedWriter {
        buf: Vec::new(),
        limit,
    };
    serde_json::to_writer(&mut out, value).map_err(|e| {
        if e.io_error_kind() == Some(std::io::ErrorKind::FileTooLarge) {
            RecoveryError::TooLarge { limit }
        } else {
            corrupt("无法序列化为 JSON")
        }
    })?;
    if out.buf.len() > limit {
        return Err(RecoveryError::TooLarge { limit });
    }
    Ok(out.buf)
}

/// 写满 `limit` 即拒绝继续写，并丢弃已写的部分。
struct BoundedWriter {
    buf: Vec<u8>,
    limit: usize,
}
impl std::io::Write for BoundedWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.buf.len().saturating_add(buf.len()) > self.limit {
            self.buf.clear();
            self.buf.shrink_to(0);
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        self.buf.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `sha256:` 加 64 位小写十六进制。
fn checksum(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(7 + 64);
    out.push_str("sha256:");
    push_hex(&mut out, digest(bytes).as_ref());
    out
}

fn digest(bytes: &[u8]) -> ring::digest::Digest {
    ring::digest::digest(&ring::digest::SHA256, bytes)
}

fn push_hex(out: &mut String, bytes: &[u8]) {
    const HEX: &[u8] = b"0123456789abcdef";
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 15) as usize] as char);
    }
}

/// 把 64 位小写十六进制读成字节。
fn digest_bytes(hex: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(32);
    for pair in hex.as_bytes().as_chunks::<2>().0 {
        let nibble = |b: u8| match b {
            b'0'..=b'9' => b - b'0',
            _ => b - b'a' + 10,
        };
        out.push(nibble(pair[0]) << 4 | nibble(pair[1]));
    }
    out
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(is_lower_hex)
}

fn is_operation_id(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(is_lower_hex)
}

fn is_lower_hex(b: u8) -> bool {
    b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod v2_tests;
