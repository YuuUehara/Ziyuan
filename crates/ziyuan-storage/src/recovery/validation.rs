//! 恢复记录语义校验与事件簿现场判别。
use ziyuan_core::{CourtEvent, TranslationSource};

use super::{
    ApplicationV2, EventBatch, FileState, HumanApplication, MAX_RECORD_BYTES, RecoveryError,
    RecoveryRecord, RecoveryRecordV2, TargetState, checksum_matches, corrupt, digest_bytes,
    is_operation_id, is_sha256,
};

/// 第二版解码后的内容校验；分支字段不得混用，人工批次的日志位置仍由调用方核对。
pub(super) fn validate_record_v2(record: &RecoveryRecordV2) -> Result<(), RecoveryError> {
    match &record.application {
        ApplicationV2::Model(app) => {
            validate_bounds(&record.events, &record.targets, app.skipped.len())?;
            validate_common(
                &record.operation_id,
                &record.workspace,
                record.generation_before,
                record.generation_after,
                &record.events,
                &record.targets,
            )?;
            validate_model_application(app.task, &app.changes_version, &app.skipped, &record.events)
        }
        ApplicationV2::Human(app) => {
            validate_bounds(&record.events, &record.targets, 0)?;
            validate_common(
                &record.operation_id,
                &record.workspace,
                record.generation_before,
                record.generation_after,
                &record.events,
                &record.targets,
            )?;
            validate_human_application(app)?;
            validate_human_events(&record.events, app, &record.operation_id)?;
            validate_human_targets(app, &record.targets)
        }
    }
}

/// 现场判据：只描述事件簿在记录批次附近的样子，不判断该收尾还是继续。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneEvidence {
    /// 前缀完整，批次一个字节也没追加。
    CleanAbsent,
    /// 前缀完整，批次正好从固定位置开始（其后可有其他事件）。
    ExactAtSlot,
    /// 批次只写了一半，保留现场。
    Partial,
    /// 前缀、条数或批次位置对不上。
    Diverged,
}

/// 核对记录声明的批次窗口。调用方须读入至少
/// `expected_bytes + 批次字节数 + 1` 字节；窗口短于前缀即视为分歧。
pub fn classify_scene(
    record: &RecoveryRecordV2,
    window: &[u8],
) -> Result<SceneEvidence, RecoveryError> {
    let events = &record.events;
    let batch_len = events
        .encoded_events
        .iter()
        .try_fold(0usize, |sum, line| sum.checked_add(line.len() + 1));
    let batch_len = batch_len.ok_or_else(|| corrupt("事件批过大"))?;
    let prefix_events = events
        .expected_events
        .checked_sub(events.encoded_events.len() as u64)
        .ok_or_else(|| corrupt("事件批条数超过预期"))?;
    let prefix_bytes = usize::try_from(events.expected_bytes).map_err(|_| corrupt("前缀过长"))?;
    if window.len() < prefix_bytes {
        return Ok(SceneEvidence::Diverged);
    }
    let prefix = &window[..prefix_bytes];
    if !checksum_matches(prefix, &digest_bytes(&events.history_sha256))
        || prefix.last().is_some_and(|b| *b != b'\n')
        || prefix.iter().filter(|b| **b == b'\n').count() as u64 != prefix_events
    {
        return Ok(SceneEvidence::Diverged);
    }
    let rest = &window[prefix_bytes..];
    if rest.is_empty() {
        return Ok(SceneEvidence::CleanAbsent);
    }
    let mut batch = Vec::with_capacity(batch_len);
    for line in &events.encoded_events {
        batch.extend_from_slice(line.as_bytes());
        batch.push(b'\n');
    }
    if rest.starts_with(&batch) {
        Ok(SceneEvidence::ExactAtSlot)
    } else if batch.starts_with(rest) {
        Ok(SceneEvidence::Partial)
    } else {
        Ok(SceneEvidence::Diverged)
    }
}

/// 校验记录内容；只返回固定的原因，不回显记录里的值。
///
/// 解析到真实文件的各种别名与权限须由写入方在读取工作区根之后另行核对，
/// 本函数只保证记录本身自洽。
pub(super) fn validate_record(record: &RecoveryRecord) -> Result<(), RecoveryError> {
    validate_bounds(
        &record.events,
        &record.targets,
        record.application.skipped.len(),
    )?;
    validate_common(
        &record.operation_id,
        &record.workspace,
        record.generation_before,
        record.generation_after,
        &record.events,
        &record.targets,
    )?;
    validate_model_application(
        record.application.task,
        &record.application.changes_version,
        &record.application.skipped,
        &record.events,
    )
}

fn validate_common(
    operation_id: &str,
    workspace: &std::path::Path,
    generation_before: u64,
    generation_after: u64,
    events: &EventBatch,
    targets: &[TargetState],
) -> Result<(), RecoveryError> {
    if !is_operation_id(operation_id) {
        return Err(corrupt("操作编号须为 32 位小写十六进制"));
    }
    if !is_absolute(workspace) {
        return Err(corrupt("工作区须为绝对路径"));
    }
    if !is_sha256(&events.history_sha256) {
        return Err(corrupt("事件簿校验和不合法"));
    }
    let even_and_next = generation_before.is_multiple_of(2)
        && generation_before.checked_add(2) == Some(generation_after);
    if !even_and_next {
        return Err(corrupt("代次须为偶数且前进 2"));
    }
    validate_targets(targets)
}

/// 第一版与第二版的 model 分支共用：真实任务、旧改动版本字面量与事件批。
fn validate_model_application(
    task: u64,
    changes_version: &str,
    skipped: &[u32],
    events: &EventBatch,
) -> Result<(), RecoveryError> {
    if task == 0 {
        return Err(corrupt("任务编号不得为 0"));
    }
    if !matches!(changes_version, "v1") {
        return Err(corrupt("改动版本不合法"));
    }
    let mut sorted = skipped.to_vec();
    sorted.sort_unstable();
    if sorted.windows(2).any(|w| w[0] == w[1]) {
        return Err(corrupt("驳回段号重复"));
    }
    validate_model_events(events, task, skipped)
}

/// 先看规模再细查：8 MiB 的字节里装不下这么多事件或目标，故按字段声明的上限
/// 预分配不会放大内存；超出者一律损坏。
fn validate_bounds(
    events: &EventBatch,
    targets: &[TargetState],
    skipped_len: usize,
) -> Result<(), RecoveryError> {
    const MAX_EVENTS: usize = 1_048_576;
    if events.encoded_events.len() > MAX_EVENTS {
        return Err(corrupt("事件过多"));
    }
    if targets.len() > (MAX_RECORD_BYTES / 5) * 2 {
        return Err(corrupt("目标过多"));
    }
    if skipped_len > MAX_RECORD_BYTES / 2 {
        return Err(corrupt("驳回段号过多"));
    }
    Ok(())
}

/// 绝对路径：以 `/` 或盘符 `X:/`、`X:\` 开头。按原始字节判断，不做有损转换，
/// 也不触碰文件系统（真实根由调用方另行比对）。
fn is_absolute(path: &std::path::Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    match bytes.first() {
        Some(b'/') => bytes.len() > 1,
        Some(first) if first.is_ascii_alphabetic() => {
            matches!(bytes.get(1..3), Some([b':', b'/' | b'\\']))
        }
        _ => false,
    }
}

fn validate_targets(targets: &[TargetState]) -> Result<(), RecoveryError> {
    let mut seen = std::collections::HashSet::with_capacity(targets.len());
    for target in targets {
        if !is_portable_relative(&target.path) {
            return Err(corrupt("目标路径须为安全的相对路径"));
        }
        if !seen.insert(target.path.as_str()) {
            return Err(corrupt("目标路径重复"));
        }
        for state in [&target.before, &target.after] {
            if matches!(state, FileState::Present(hash) if !is_sha256(hash)) {
                return Err(corrupt("目标哈希不合法"));
            }
        }
        // 支持新建（Absent -> Present）、改写（Present -> Present）与删除（Present -> Absent）。
        if target.before == target.after {
            return Err(corrupt("目标前后状态须不同"));
        }
    }
    Ok(())
}

/// 以 `/` 分隔的相对路径：无空段、`.`、`..`，无反斜杠、盘符冒号与 NUL。
/// 按字节判断，全角斜杠之类不会在平台上被当作分隔符，故照常接受。
fn is_portable_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.bytes().any(|b| matches!(b, b'\\' | b':' | 0))
        && path
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."))
}

fn validate_model_events(
    events: &EventBatch,
    task: u64,
    skipped: &[u32],
) -> Result<(), RecoveryError> {
    if events.encoded_events.is_empty() {
        return Err(corrupt("恢复记录须含事件"));
    }
    let mut applied_seen = false;
    let mut clocks = 0usize;
    for line in &events.encoded_events {
        if line.contains(['\r', '\n']) {
            return Err(corrupt("事件行不得含换行"));
        }
        let event = crate::codec::decode_event(line).map_err(|_| corrupt("事件无法解码"))?;
        match event {
            CourtEvent::Clock(_) => {
                if applied_seen {
                    return Err(corrupt("时辰须在应用事件之前"));
                }
                clocks += 1;
            }
            CourtEvent::ChangesApplied {
                task: applied_task,
                skipped: applied_skipped,
            } => {
                let matches_source = applied_task.0 == task && applied_skipped == skipped;
                if !matches_source || applied_seen {
                    return Err(corrupt("须恰有与来源一致的应用事件"));
                }
                applied_seen = true;
            }
            _ => return Err(corrupt("事件只可为时辰或应用事件")),
        }
    }
    if clocks > 1 {
        return Err(corrupt("时辰至多一条"));
    }
    if !applied_seen {
        return Err(corrupt("须恰有与来源一致的应用事件"));
    }
    Ok(())
}

/// 人工来源的形状；准奏事件、绑定前缀与盘上字节由调用方另行核对。
fn validate_human_application(app: &HumanApplication) -> Result<(), RecoveryError> {
    if !is_operation_id(&app.project) {
        return Err(corrupt("项目 ID 不合法"));
    }
    if !is_block_id(&app.block) {
        return Err(corrupt("块 ID 不合法"));
    }
    if !is_request_id(&app.approval_request_id) {
        return Err(corrupt("准奏请求标识不合法"));
    }
    if !is_sha256(&app.approval_request_hash) {
        return Err(corrupt("准奏请求摘要不合法"));
    }
    validate_translation_source(&app.previous)?;
    if !is_target_format(&app.target_format) {
        return Err(corrupt("目标格式不合法"));
    }
    let expected = format!("translations/{}/{}/zh.json", app.project, app.block);
    if app.logical_path != expected {
        return Err(corrupt("目标路径不合法"));
    }
    if let Some(before) = &app.before
        && !is_sha256(before)
    {
        return Err(corrupt("准奏前目标摘要不合法"));
    }
    if !is_sha256(&app.after) {
        return Err(corrupt("准奏后目标摘要不合法"));
    }
    Ok(())
}

fn validate_translation_source(source: &TranslationSource) -> Result<(), RecoveryError> {
    match source {
        TranslationSource::None {} => Ok(()),
        TranslationSource::Model {
            task,
            changes_version,
            event,
        } => {
            if task.0 == 0 {
                return Err(corrupt("模型来源须为真实诏令"));
            }
            let digest = changes_version
                .strip_prefix("sha256:")
                .ok_or_else(|| corrupt("模型改动版本须沿用 sha256: 前缀"))?;
            if !is_sha256(digest) || !is_sha256(&event.hash) {
                return Err(corrupt("模型来源摘要不合法"));
            }
            Ok(())
        }
        TranslationSource::Human {
            operation_id,
            event,
        } => {
            if !is_operation_id(operation_id) || !is_sha256(&event.hash) {
                return Err(corrupt("人工来源摘要不合法"));
            }
            Ok(())
        }
    }
}

/// 人工批次只能是一条前置 Clock 与唯一一条准奏事件，且必须与来源字段一致；
/// 所引用的送审绑定必须落在本笔事务追加前的固定前缀里。
fn validate_human_events(
    events: &EventBatch,
    app: &HumanApplication,
    operation_id: &str,
) -> Result<(), RecoveryError> {
    let prefix_events = events
        .expected_events
        .checked_sub(events.encoded_events.len() as u64)
        .ok_or_else(|| corrupt("事件批条数超过预期"))?;
    let mut clock_seen = false;
    let mut approved_seen = false;
    for line in &events.encoded_events {
        if line.contains(['\r', '\n']) {
            return Err(corrupt("事件行不得含换行"));
        }
        let event = crate::codec::decode_event(line).map_err(|_| corrupt("事件无法解码"))?;
        match event {
            CourtEvent::Clock(_) if !clock_seen && !approved_seen => clock_seen = true,
            CourtEvent::Clock(_) => return Err(corrupt("时辰至多一条且须在前")),
            CourtEvent::HumanTranslationApproved { approval } if !approved_seen => {
                let request = &approval.request;
                let matches_source = approval.operation_id == operation_id
                    && request.project == app.project
                    && request.block == app.block
                    && request.request_id == app.approval_request_id
                    && approval.request_hash == app.approval_request_hash
                    && request.previous == app.previous
                    && request.target.format == app.target_format
                    && request.target.path == app.logical_path
                    && request.target.before == app.before
                    && request.target.after == app.after;
                if !matches_source {
                    return Err(corrupt("人工准奏事件与来源不一致"));
                }
                if request.binding.index >= prefix_events {
                    return Err(corrupt("送审绑定须位于本笔事务的前缀之内"));
                }
                approved_seen = true;
            }
            _ => return Err(corrupt("事件只可为时辰或人工准奏事件")),
        }
    }
    if !approved_seen {
        return Err(corrupt("须恰有一条人工准奏事件"));
    }
    Ok(())
}

/// 人工准奏至多一个物理目标，且必须与该块逻辑输出一致；
/// 零目标只表示同字节批准，逻辑输出的前后摘要必须相同。
fn validate_human_targets(
    app: &HumanApplication,
    targets: &[TargetState],
) -> Result<(), RecoveryError> {
    if targets.len() > 1 {
        return Err(corrupt("人工准奏至多一个目标"));
    }
    if targets.is_empty() && app.before.as_deref() != Some(app.after.as_str()) {
        return Err(corrupt("零目标只用于同字节批准：准奏前后摘要须相同"));
    }
    if let Some(target) = targets.first() {
        if target.path != app.logical_path {
            return Err(corrupt("人工目标路径与来源不符"));
        }
        let before_matches = match (&target.before, &app.before) {
            (FileState::Absent, None) => true,
            (FileState::Present(hash), Some(expected)) => hash == expected,
            _ => false,
        };
        if !before_matches {
            return Err(corrupt("人工目标前状与来源不符"));
        }
        if target.after != FileState::Present(app.after.clone()) {
            return Err(corrupt("人工目标后状与来源不符"));
        }
    }
    Ok(())
}

fn is_block_id(block: &str) -> bool {
    let Some((chapter, index)) = block
        .strip_prefix('c')
        .and_then(|rest| rest.split_once("-b"))
    else {
        return false;
    };
    let digits =
        |value: &str| (4..=9).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit());
    digits(chapter) && digits(index)
}

fn is_request_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn is_target_format(format: &str) -> bool {
    (1..=64).contains(&format.len())
        && format
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'/' | b'_'))
}
