//! 事件簿 v1 文本编码：每行一个事件，字段以 Tab 分隔，自由文本以 hex 编码。
mod decode;
mod encode;

pub(crate) use decode::decode_event;
pub(crate) use encode::encode_event;

use ziyuan_core::{Capability, CourtEvent, Office, Seal};

fn to_hex(value: &str) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(value.len() * 2);
    for b in value.bytes() {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 15) as usize] as char);
    }
    out
}
/// 十六进制字符的值；非法字符为 0xFF。
const NIBBLES: [u8; 256] = {
    let mut table = [0xFF; 256];
    let mut i = 0;
    while i < 10 {
        table[b'0' as usize + i] = i as u8;
        i += 1;
    }
    let mut i = 0;
    while i < 6 {
        table[b'a' as usize + i] = 10 + i as u8;
        table[b'A' as usize + i] = 10 + i as u8;
        i += 1;
    }
    table
};

/// 人工事件整行（含类型与 hex 字段）的字节上限，与写入方的容量检查同一口径。
const HUMAN_EVENT_LINE_BYTES: usize = 8 * 1024 * 1024;

/// 先按整行实际字节核对上限，再解 hex 与 JSON：不让超限行在解码中放大内存。
fn human_json<T: serde::de::DeserializeOwned>(line: &str, hex: &str) -> Result<T, String> {
    if line.len() > HUMAN_EVENT_LINE_BYTES {
        return Err(format!("人工事件行超过 {HUMAN_EVENT_LINE_BYTES} 字节上限"));
    }
    serde_json::from_str(&from_hex(hex)?).map_err(|e| e.to_string())
}

fn from_hex(s: &str) -> Result<String, String> {
    if !s.len().is_multiple_of(2) {
        return Err("hex 长度不合法".into());
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let mut invalid = 0;
    for [a, b] in s.as_bytes().as_chunks::<2>().0 {
        let (hi, lo) = (NIBBLES[*a as usize], NIBBLES[*b as usize]);
        invalid |= hi | lo;
        out.push(hi << 4 | lo);
    }
    // 合法值都小于 16，任一非法字符都会让高位置 1。
    if invalid > 0x0F {
        return Err("hex 含非法字符".into());
    }
    String::from_utf8(out).map_err(|e| e.to_string())
}

/// 解码失败的原因。
#[derive(Debug)]
pub(crate) enum DecodeError {
    /// 更新版本的紫垣写入的内容（更高的格式版本或未知的事件类型）：须升级才能读取。
    Newer(String),
    Malformed(String),
}
impl From<String> for DecodeError {
    fn from(reason: String) -> Self {
        Self::Malformed(reason)
    }
}
impl From<&str> for DecodeError {
    fn from(reason: &str) -> Self {
        Self::Malformed(reason.into())
    }
}

/// 事件在编码中的类型字段，不必编码整条事件（回奏全文的 hex 编码很费时）。
/// 测试保证与 [`encode_event`] 一致。
pub(crate) fn kind_of(event: &CourtEvent) -> &'static str {
    use CourtEvent::*;
    match event {
        Founded(_) => "FOUNDED",
        Clock(_) => "CLOCK",
        AgentRegistered(_) => "REGISTERED",
        OfficialAppointed { .. } => "APPOINTED",
        OfficialDismissed { .. } => "DISMISSED",
        AgentRenamed { .. } => "RENAMED",
        OfficialPurged { .. } => "PURGED",
        InstitutionReformed(_) => "REFORMED",
        EmperorRetreat(_) => "RETREAT",
        OfficeModelSet { .. } => "MODEL",
        OfficeCeilingSet { .. } => "CEILING",
        BudgetSet { .. } => "BUDGET",
        EdictIssued(_) => "EDICT",
        EdictDrafted { .. } => "DRAFTED",
        EdictSplit { .. } => "SPLIT",
        EdictDag { .. } => "DAG",
        DagSubtaskAdded { .. } => "DAGADD",
        DagDependenciesUpdated { .. } => "DAGDEPS",
        CourtDebated { .. } => "DEBATED",
        EdictApproved { .. } => "APPROVED",
        TaskAssigned { .. } => "ASSIGNED",
        ToolInvoked { .. } => "TOOL",
        TaskCompleted { .. } => "COMPLETED",
        TaskFailed { .. } => "FAILED",
        TaskCancelled { .. } => "CANCELLED",
        ChangesProposed { .. } => "CHANGES",
        ChangesApplied { .. } => "APPLIED",
        ChangesDiscarded { .. } => "DISCARDED",
        CensorReported { .. } => "CENSURED",
        SuspicionRaised { .. } => "SUSPECT",
        SuspicionReviewed { .. } => "RECHECKED",
        SuspicionAcquitted { .. } => "ACQUITTED",
        ExamTaken { .. } => "EXAM",
        PalaceExamHeld { .. } => "PALACE",
        ZhuangyuanNamed { .. } => "ZHUANGYUAN",
        CourierDelivered { .. } => "COURIER",
        CourierDispatched { .. } => "DISPATCHED",
        CourierReplied { .. } => "REPLIED",
        EdictExpedited { .. } => "URGENT",
        CourtNominated { .. } => "NOMINATED",
        OfficialCaned { .. } => "CANED",
        OfficialPardoned { .. } => "PARDONED",
        TemplateSaved { .. } => "TEMPLATE",
        TemplateRemoved { .. } => "UNTEMPLATE",
        TemplateApplied { .. } => "TEMPLATED",
        ModelUsage { .. } => "USAGE",
        TaskReviewed { .. } => "REVIEWED",
        TranslationLinked { .. } => "TRANSLINK",
        TranslationReferencesBound { .. } => "TRANSREFS",
        HumanSubmissionBound { .. } => "HUMANBOUND",
        HumanTranslationApproved { .. } => "HUMANAPPROVED",
        HumanTranslationFinalized { .. } => "HUMANFINAL",
        TranslationFinalized { .. } => "TRANSFINAL",
        TranslationReopened { .. } => "TRANSREOPEN",
    }
}

/// 能读这一行的最早发布版本在 [`crate::RELEASES`] 中的序号（从 1 起，0.x.0 即 x）。逐一用 v0.1–v0.5 发布时的解码器试读得出，
/// 样本见 `compat.tsv`。此后每新增事件类型、字段或代码，都要在这里与样本中记上新版本；
/// 这里不用通配，新增事件类型时编译器会提醒。
pub(crate) fn readable_since(line: &str) -> Result<u32, DecodeError> {
    use CourtEvent::*;
    let event = decode_event(line)?;
    // 外藩授权（`mcp:`）自 v0.5 可读，写权限与跑测试自 v0.3。
    let seal = |seal: &Seal, base: u32| {
        let write = seal
            .capabilities
            .iter()
            .any(|c| matches!(c, Capability::WriteFile | Capability::RunTests));
        if !seal.mcp.is_empty() {
            5
        } else if write {
            base.max(3)
        } else {
            base
        }
    };
    Ok(match &event {
        Founded(_)
        | AgentRegistered(_)
        | OfficialDismissed { .. }
        | InstitutionReformed(_)
        | TaskCompleted { .. } => 1,
        OfficialAppointed { office, .. } => match office {
            Office::ViceChancellor | Office::SecondGrandSecretary | Office::ViceMinister(_) => 2,
            Office::Censor => 3,
            _ => 1,
        },
        // 不带玉玺字段的旧式诏令 v0.1 即可读；带玉玺的自 v0.2。
        EdictIssued(e) => seal(&e.seal, if line.split('\t').count() == 5 { 1 } else { 2 }),
        ModelUsage { usage, .. } if usage.cache_read > 0 || usage.cache_write > 0 => 70,
        ModelUsage { trace: Some(_), .. } => 5,
        CourierReplied { op: Some(_), .. } | CourierDispatched { .. } => 11,
        EdictDag { .. } => 12,
        ChangesApplied { skipped, .. } if !skipped.is_empty() => 4,
        OfficeCeilingSet {
            ceiling: Some(s), ..
        } => seal(s, 3),
        TemplateSaved { template, .. } => seal(&template.seal, 4),
        EdictApproved { .. }
        | TaskAssigned { model: None, .. }
        | ToolInvoked { .. }
        | TaskFailed { .. }
        | TaskCancelled { .. }
        | OfficialPurged { .. }
        | TaskReviewed { .. }
        | ModelUsage { .. } => 2,
        ChangesProposed { changes, .. } if changes.iter().any(|c| c.deleted) => 57,
        TaskAssigned { .. }
        | OfficeModelSet { .. }
        | OfficeCeilingSet { .. }
        | EmperorRetreat(_)
        | EdictDrafted { .. }
        | EdictSplit { .. }
        | CourtDebated { .. }
        | ChangesProposed { .. }
        | ChangesApplied { .. }
        | ChangesDiscarded { .. }
        | CensorReported { .. } => 3,
        BudgetSet { .. }
        | SuspicionRaised { .. }
        | ExamTaken { .. }
        | PalaceExamHeld { .. }
        | ZhuangyuanNamed { .. }
        | CourierDelivered { .. }
        | EdictExpedited { .. }
        | CourtNominated { .. }
        | OfficialCaned { .. }
        | OfficialPardoned { .. }
        | TemplateRemoved { .. }
        | TemplateApplied { .. } => 4,
        Clock(_) | SuspicionReviewed { .. } | SuspicionAcquitted { .. } | CourierReplied { .. } => {
            5
        }
        AgentRenamed { .. } => 7,
        TranslationLinked { .. } | TranslationFinalized { .. } | TranslationReopened { .. } => 17,
        TranslationReferencesBound { .. } => 22,
        HumanSubmissionBound { .. } => 24,
        HumanTranslationApproved { .. } => 25,
        HumanTranslationFinalized { .. } => 26,
        DagSubtaskAdded { .. } | DagDependenciesUpdated { .. } => 55,
    })
}

#[cfg(test)]
mod tests;
