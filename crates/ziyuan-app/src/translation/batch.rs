//! 翰林院译书受控批量入队预览与确认下诏（零新增事件类型与玉玺代码）。
//!
//! 预览阶段纯只读，仅按章序与块状态筛选可安全入队的空闲块，汇总原文字数与粗略 token 估算，
//! 并生成确定性确认指纹；确认下诏时须提供一致的指纹，再逐块复用既有 `issue_translation` /
//! `issue_review` 入队，绝不自动执行、自动批红、自动准奏或自动御览定稿。

use super::{BlockState, BlockStatus, Translations, sha256_hex};
use crate::{AppError, Session};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use ziyuan_governance::GovernanceError;
use ziyuan_storage::EventStore;

/// 单次受控批量入队的默认块数上限与硬上限（防误操作一次性入队数百件诏令）。
pub const DEFAULT_BATCH_LIMIT: usize = 20;
pub const MAX_BATCH_LIMIT: usize = 50;

/// 批量入队的诏令类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchKind {
    Translate,
    Review,
}

impl BatchKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::Translate => "translate",
            Self::Review => "review",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Translate => "批量初译",
            Self::Review => "批量双路审校",
        }
    }

    pub fn parse(raw: &str) -> std::result::Result<Self, GovernanceError> {
        match raw.trim() {
            "" | "translate" => Ok(Self::Translate),
            "review" => Ok(Self::Review),
            other => Err(GovernanceError::Translation(format!(
                "不支持的批量类型「{other}」：仅支持 translate 或 review"
            ))),
        }
    }
}

/// 批量推演预览／入队筛选条件。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchRequest {
    pub kind: Option<BatchKind>,
    /// 限定单章 ID（如 `c0001`）；留空表示全书按序扫描。
    #[serde(default)]
    pub chapter: Option<String>,
    /// 可选显式限定块状态码（如 `not_started`、`failed`、`cancelled`、`stale`、`applied`、`awaiting_yulan`）；
    /// 留空时取该批量类型的安全默认状态集合。
    #[serde(default)]
    pub states: Vec<String>,
    /// 最多挑选多少块（默认 20，上限 50）。
    #[serde(default)]
    pub limit: Option<usize>,
}

/// 批量预览中的单个候选块及粗略体量估算。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BatchCandidate {
    pub block: String,
    pub chapter_id: String,
    pub chapter_title: String,
    pub state: String,
    pub state_label: String,
    pub paragraphs: usize,
    pub source_chars: usize,
    pub estimated_input_tokens: u64,
    pub estimated_output_tokens: u64,
}

/// 批量推演只读预览结果（含确认指纹，绝不落盘、不发请求）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BatchPreview {
    pub project: String,
    pub kind: BatchKind,
    pub kind_label: String,
    /// 确定性指纹（SHA-256 前 16 位十六进制）；确认入队时原样回传以核验队列未漂移。
    pub fingerprint: String,
    pub limit: usize,
    pub total_matching: usize,
    pub selected_count: usize,
    pub truncated: bool,
    pub total_source_chars: usize,
    pub estimated_input_tokens: u64,
    pub estimated_output_tokens: u64,
    pub estimated_tasks: usize,
    pub candidates: Vec<BatchCandidate>,
    pub skipped_by_state: BTreeMap<String, usize>,
    pub notice: String,
}

/// 受控批量入队执行结果（每块独立下诏，一块失败不影响已入队的其余块）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BatchIssueOutcome {
    pub project: String,
    pub kind: String,
    pub kind_label: String,
    pub fingerprint: String,
    /// 成功入队：(块 ID, 新诏令 ID 列表；初译每块 1 件，审校每块 2 件)。
    pub issued: Vec<(String, Vec<u64>)>,
    /// 跳过或失败：(块 ID, 原因)。
    pub errors: Vec<(String, String)>,
}

fn state_code(state: &BlockState) -> &'static str {
    match state {
        BlockState::NotStarted => "not_started",
        BlockState::Running { .. } => "running",
        BlockState::AwaitingApproval { .. } => "awaiting_approval",
        BlockState::Applied { .. } => "applied",
        BlockState::AwaitingYulan { .. } => "awaiting_yulan",
        BlockState::Finalized { .. } => "finalized",
        BlockState::Failed { .. } => "failed",
        BlockState::Cancelled { .. } => "cancelled",
        BlockState::Stale { .. } => "stale",
        BlockState::HumanApproved { .. } => "human_approved",
        BlockState::HumanFinalized { .. } => "human_finalized",
        BlockState::HumanStale { .. } => "human_stale",
        BlockState::Uncertain { .. } => "uncertain",
    }
}

fn allowed_states_for(
    kind: BatchKind,
    requested: &[String],
) -> std::result::Result<BTreeSet<&'static str>, GovernanceError> {
    let permissible: &[&str] = match kind {
        BatchKind::Translate => &["not_started", "failed", "cancelled", "stale"],
        BatchKind::Review => &["applied", "awaiting_yulan"],
    };
    let defaults: &[&str] = match kind {
        BatchKind::Translate => &["not_started", "failed", "cancelled"],
        BatchKind::Review => &["applied", "awaiting_yulan"],
    };
    if requested.is_empty() {
        return Ok(defaults.iter().copied().collect());
    }
    let mut set = BTreeSet::new();
    for raw in requested {
        let code = raw.trim();
        if code.is_empty() {
            continue;
        }
        let Some(&matched) = permissible.iter().find(|&&p| p == code) else {
            return Err(GovernanceError::Translation(format!(
                "批量{}不允许筛选状态「{code}」（可选：{}）",
                kind.label(),
                permissible.join("、")
            )));
        };
        set.insert(matched);
    }
    if set.is_empty() {
        return Ok(defaults.iter().copied().collect());
    }
    Ok(set)
}

/// 按原文字符数给出粗略保守的 token 估算（仅作入队前参考，非精确计费账单）。
fn estimate_block_tokens(kind: BatchKind, source_chars: usize) -> (u64, u64) {
    let base_chars = source_chars as u64;
    match kind {
        BatchKind::Translate => {
            // 常规上下文＋前后衔接＋原文估算约 1.2x 字数加固定指令基数；译文输出约 1.1x。
            let input = 900 + base_chars.saturating_mul(12) / 10;
            let output = 200 + base_chars.saturating_mul(11) / 10;
            (input, output)
        }
        BatchKind::Review => {
            // 两路只读审校（忠实度 + 文风）各读一次原文＋译稿＋上下文。
            let per_input = 1000 + base_chars.saturating_mul(22) / 10;
            let per_output = 450 + base_chars / 3;
            (per_input.saturating_mul(2), per_output.saturating_mul(2))
        }
    }
}

fn compute_batch_fingerprint(
    project: &str,
    kind: BatchKind,
    candidates: &[BatchCandidate],
) -> String {
    let mut payload = format!("ziyuan-batch-v1:{project}:{}:", kind.code());
    for c in candidates {
        payload.push_str(&c.block);
        payload.push('@');
        payload.push_str(&c.state);
        payload.push(';');
    }
    sha256_hex(payload.as_bytes())[..16].to_owned()
}

impl<S: EventStore> Session<S> {
    /// 只读预览受控批量译书入队清单与粗略 token 估算，绝不写入事件簿或磁盘。
    pub fn preview_translation_batch(
        &self,
        root: &Path,
        project: &str,
        req: &BatchRequest,
    ) -> std::result::Result<BatchPreview, AppError> {
        let kind = req.kind.unwrap_or(BatchKind::Translate);
        let limit = match req.limit {
            Some(0) => {
                return Err(GovernanceError::Translation("批量上限至少为 1".into()).into());
            }
            Some(n) if n > MAX_BATCH_LIMIT => {
                return Err(GovernanceError::Translation(format!(
                    "单次批量入队上限不可超过 {MAX_BATCH_LIMIT} 块（当前请求 {n}）"
                ))
                .into());
            }
            Some(n) => n,
            None => DEFAULT_BATCH_LIMIT,
        };
        let allowed = allowed_states_for(kind, &req.states)?;
        let chapter_filter = req
            .chapter
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let t = Translations::new(root);
        let p = t.project(project)?;
        if let Some(ch_id) = chapter_filter
            && !p.chapters.iter().any(|c| c.id == ch_id)
        {
            return Err(GovernanceError::Translation(format!("项目中不存在章「{ch_id}」")).into());
        }
        let statuses = self.translation_status_for(root, &p)?;
        let status_map: BTreeMap<&str, &BlockStatus> =
            statuses.iter().map(|s| (s.block.as_str(), s)).collect();

        let mut matching = Vec::new();
        let mut skipped_by_state: BTreeMap<String, usize> = BTreeMap::new();
        for chapter in &p.chapters {
            if chapter_filter.is_some_and(|want| chapter.id != want) {
                continue;
            }
            let chapter_title = chapter
                .parsing
                .as_ref()
                .map(|parsed| parsed.title.as_str())
                .filter(|title| !title.trim().is_empty())
                .unwrap_or(&chapter.source_name)
                .to_owned();
            for block in &chapter.blocks {
                let Some(st) = status_map.get(block.block_id.as_str()).copied() else {
                    continue;
                };
                let code = state_code(&st.state);
                if !allowed.contains(code) {
                    *skipped_by_state.entry(code.to_owned()).or_default() += 1;
                    continue;
                }
                let source_chars: usize = block
                    .paragraphs
                    .iter()
                    .map(|para| para.text.chars().count())
                    .sum();
                let (est_in, est_out) = estimate_block_tokens(kind, source_chars);
                matching.push(BatchCandidate {
                    block: block.block_id.clone(),
                    chapter_id: chapter.id.clone(),
                    chapter_title: chapter_title.clone(),
                    state: code.to_owned(),
                    state_label: st.state.label().to_owned(),
                    paragraphs: block.paragraphs.len(),
                    source_chars,
                    estimated_input_tokens: est_in,
                    estimated_output_tokens: est_out,
                });
            }
        }

        let total_matching = matching.len();
        let truncated = total_matching > limit;
        let candidates: Vec<BatchCandidate> = matching.into_iter().take(limit).collect();
        let selected_count = candidates.len();
        let total_source_chars = candidates.iter().map(|c| c.source_chars).sum();
        let estimated_input_tokens = candidates.iter().map(|c| c.estimated_input_tokens).sum();
        let estimated_output_tokens = candidates.iter().map(|c| c.estimated_output_tokens).sum();
        let tasks_per_block = match kind {
            BatchKind::Translate => 1,
            BatchKind::Review => 2,
        };
        let estimated_tasks = selected_count * tasks_per_block;
        let fingerprint = compute_batch_fingerprint(&p.id, kind, &candidates);

        Ok(BatchPreview {
            project: p.id,
            kind,
            kind_label: kind.label().to_owned(),
            fingerprint,
            limit,
            total_matching,
            selected_count,
            truncated,
            total_source_chars,
            estimated_input_tokens,
            estimated_output_tokens,
            estimated_tasks,
            candidates,
            skipped_by_state,
            notice: "以上为只读推演预览与粗略 token 估算（非账单）。确认后仅将常规译书诏令入队，仍须按朝廷制度批红、执行、人工审阅准奏与御览定稿。".into(),
        })
    }

    /// 核对确认指纹后，将预览清单中的块逐一入队（复用既有 `issue_translation` / `issue_review`）。
    pub fn issue_translation_batch(
        &mut self,
        root: &Path,
        project: &str,
        req: &BatchRequest,
        confirm_fingerprint: &str,
    ) -> std::result::Result<BatchIssueOutcome, AppError> {
        self.reload()?;
        let confirm = confirm_fingerprint.trim();
        if confirm.is_empty() {
            return Err(GovernanceError::Translation(
                "批量入队必须提供预览指纹（--confirm <指纹>）".into(),
            )
            .into());
        }
        let preview = self.preview_translation_batch(root, project, req)?;
        if preview.candidates.is_empty() {
            return Err(
                GovernanceError::Translation("当前筛选条件下没有可入队的空闲块".into()).into(),
            );
        }
        if preview.fingerprint != confirm {
            return Err(GovernanceError::Translation(format!(
                "批量预览指纹不匹配（收到 {confirm}，当前为 {}）：块状态或筛选范围已变化，请重新预览确认",
                preview.fingerprint
            ))
            .into());
        }
        let mut outcome = BatchIssueOutcome {
            project: preview.project.clone(),
            kind: preview.kind.code().to_owned(),
            kind_label: preview.kind_label.clone(),
            fingerprint: preview.fingerprint.clone(),
            issued: Vec::new(),
            errors: Vec::new(),
        };
        for cand in &preview.candidates {
            match preview.kind {
                BatchKind::Translate => match self.issue_translation(root, project, &cand.block) {
                    Ok(edict) => outcome.issued.push((cand.block.clone(), vec![edict.id.0])),
                    Err(e) => outcome.errors.push((cand.block.clone(), e.to_string())),
                },
                BatchKind::Review => match self.issue_review(root, project, &cand.block) {
                    Ok(edicts) => outcome.issued.push((
                        cand.block.clone(),
                        edicts.into_iter().map(|e| e.id.0).collect(),
                    )),
                    Err(e) => outcome.errors.push((cand.block.clone(), e.to_string())),
                },
            }
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_project::{NewProject, Provenance, TextProjects};
    use ziyuan_storage::EventLog;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ziyuan-batch-{name}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn batch_preview_respects_chapter_limit_and_confirm_fingerprint() {
        let dir = temp_dir("preview-issue");
        let mut session = Session::found(EventLog::new(&dir)).unwrap();
        let tp = TextProjects::new(&dir);
        let meta = tp
            .create(NewProject {
                title: "批量试演".into(),
                source_language: "ja".into(),
                target_language: "zh-CN".into(),
                provenance: Provenance {
                    source: "local".into(),
                    rights: "owned".into(),
                    ..Default::default()
                },
            })
            .unwrap();
        let ch1 = dir.join("ch1.txt");
        let ch2 = dir.join("ch2.txt");
        std::fs::write(&ch1, "春の夜はとても静かだった。\n\n風が吹く。").unwrap();
        std::fs::write(&ch2, "朝日が昇る。\n\n旅が始まる。").unwrap();
        let proj = tp.import(&meta.id, &[ch1, ch2]).unwrap();
        let first_chapter = proj.chapters[0].id.clone();

        let req = BatchRequest {
            kind: Some(BatchKind::Translate),
            chapter: None,
            states: Vec::new(),
            limit: Some(1),
        };
        let preview = session
            .preview_translation_batch(&dir, &meta.id, &req)
            .unwrap();
        assert_eq!(preview.total_matching, 2);
        assert_eq!(preview.selected_count, 1);
        assert!(preview.truncated);
        assert_eq!(preview.estimated_tasks, 1);
        assert!(preview.estimated_input_tokens > 900);

        // Wrong fingerprint must fail closed without creating any task.
        let err = session
            .issue_translation_batch(&dir, &meta.id, &req, "deadbeef00000000")
            .unwrap_err();
        assert!(err.to_string().contains("指纹不匹配"));
        assert_eq!(session.court().tasks().count(), 0);

        // Matching fingerprint enqueues exactly 1 regular translation task.
        let out = session
            .issue_translation_batch(&dir, &meta.id, &req, &preview.fingerprint)
            .unwrap();
        assert_eq!(out.issued.len(), 1);
        assert!(out.errors.is_empty());
        assert_eq!(session.court().tasks().count(), 1);

        // Re-running preview now skips the already-running block in chapter 1.
        let ch1_req = BatchRequest {
            kind: Some(BatchKind::Translate),
            chapter: Some(first_chapter),
            states: Vec::new(),
            limit: None,
        };
        let p2 = session
            .preview_translation_batch(&dir, &meta.id, &ch1_req)
            .unwrap();
        assert_eq!(p2.selected_count, 0);
        assert_eq!(p2.skipped_by_state.get("running"), Some(&1));

        // Review preview on untranslated blocks yields 0 eligible candidates.
        let rev_req = BatchRequest {
            kind: Some(BatchKind::Review),
            chapter: None,
            states: Vec::new(),
            limit: None,
        };
        let rev_preview = session
            .preview_translation_batch(&dir, &meta.id, &rev_req)
            .unwrap();
        assert_eq!(rev_preview.selected_count, 0);

        // Exceeding MAX_BATCH_LIMIT is rejected cleanly.
        let bad_limit = BatchRequest {
            limit: Some(MAX_BATCH_LIMIT + 1),
            ..Default::default()
        };
        assert!(
            session
                .preview_translation_batch(&dir, &meta.id, &bad_limit)
                .is_err()
        );

        std::fs::remove_dir_all(dir).unwrap();
    }
}
