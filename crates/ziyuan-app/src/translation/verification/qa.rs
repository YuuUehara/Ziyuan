//! 确定性单块／整书译稿 QA 检查与本地误报忽略清单（零模型调用、零朝廷事件）。

use super::super::{Result, Translations, find_block, invalid};
use crate::text_project::PromptBlock;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ziyuan_storage::JsonFile;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QaIssue {
    pub paragraph: String,
    pub code: &'static str,
    pub message: String,
}

/// 确定性 QA 检查支持的全部已知问题代码。
pub const KNOWN_QA_CODES: &[&str] = &[
    "no_translation",
    "missing_paragraph",
    "paragraph_id_mismatch",
    "extra_paragraph",
    "duplicate_paragraph",
    "empty_translation",
    "untranslated",
    "number_mismatch",
    "duplicate_text",
    "term_inconsistent",
    "source_script_leak",
    "punctuation_mismatch",
    "ellipsis_dash_style",
    "quote_nesting",
];

/// 单条确定性 QA 误报忽略记录（仅影响本项目确定性 QA 展示，不写入朝廷事件簿）。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QaIgnore {
    pub block: String,
    pub paragraph: String,
    pub code: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QaIgnoreBook {
    #[serde(default)]
    ignores: Vec<QaIgnore>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QaReport {
    pub project: String,
    pub block: String,
    pub paragraphs: usize,
    pub issues: Vec<QaIssue>,
    pub ignored_issues: usize,
}

/// 整书质检总览中的单块摘要（只读、确定性，不代表语义正确）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProjectQaBlockSummary {
    pub block: String,
    pub chapter_id: String,
    pub chapter_title: String,
    pub state: Option<String>,
    pub state_label: Option<String>,
    pub paragraphs: usize,
    pub has_translation: bool,
    pub issue_count: usize,
}

/// 整书质检总览中的单条确定性问题（含原文／译文短摘录与精确定位）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProjectQaIssue {
    pub block: String,
    pub chapter_id: String,
    pub chapter_title: String,
    pub paragraph: String,
    pub code: &'static str,
    pub message: String,
    pub source_excerpt: String,
    pub target_excerpt: String,
}

/// 整书质检总览的块级汇总统计。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ProjectQaSummary {
    pub total_blocks: usize,
    pub translated_blocks: usize,
    pub untranslated_blocks: usize,
    pub finalized_blocks: usize,
    pub checked_blocks: usize,
    pub clean_blocks: usize,
    pub blocks_with_issues: usize,
    pub total_issues: usize,
    pub ignored_issues: usize,
}

/// 整书级批量确定性 QA 报告（纯只读，零落盘，不调用模型）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProjectQaReport {
    pub project: String,
    pub founded: bool,
    pub summary: ProjectQaSummary,
    pub by_code: BTreeMap<String, usize>,
    pub blocks: Vec<ProjectQaBlockSummary>,
    pub issues: Vec<ProjectQaIssue>,
    pub ignores: Vec<QaIgnore>,
}

impl Translations {
    fn qa_ignores_file(&self, project: &str) -> Result<JsonFile<QaIgnoreBook>> {
        Ok(JsonFile::new(
            self.store_dir(project)?.join("qa-ignores.json"),
            1,
            2 * 1024 * 1024,
        ))
    }

    /// 列出项目已登记的 QA 误报忽略项（纯只读，文件不存在时不创建）。
    pub fn qa_ignores(&self, project: &str) -> Result<Vec<QaIgnore>> {
        self.project(project)?;
        let mut items = self
            .qa_ignores_file(project)?
            .load()?
            .map(|s| s.value.ignores)
            .unwrap_or_default();
        items.sort();
        items.dedup_by(|a, b| a.block == b.block && a.paragraph == b.paragraph && a.code == b.code);
        Ok(items)
    }

    /// 新增或更新一条确定性 QA 忽略记录（按 `(block, paragraph, code)` 去重，零朝廷事件）。
    pub fn add_qa_ignore(
        &self,
        project: &str,
        block: &str,
        paragraph: &str,
        code: &str,
        note: &str,
    ) -> Result<Vec<QaIgnore>> {
        let p = self.project(project)?;
        let (_, _, source_block) = find_block(&p, block)?;
        let paragraph = paragraph.trim();
        if !paragraph.is_empty()
            && !source_block
                .paragraphs
                .iter()
                .any(|para| para.id == paragraph)
        {
            return Err(invalid(format!("段号「{paragraph}」不属于块「{block}」")));
        }
        let code = code.trim();
        if !KNOWN_QA_CODES.contains(&code) {
            return Err(invalid(format!("未知 QA 问题码「{code}」")));
        }
        let note = note.trim();
        if note.chars().count() > 200 {
            return Err(invalid("忽略说明不能超过 200 字"));
        }
        let (_, ignores) = self.qa_ignores_file(project)?.update(|old| {
            let mut book = old.map(|s| s.value).unwrap_or_default();
            book.ignores
                .retain(|it| !(it.block == block && it.paragraph == paragraph && it.code == code));
            if book.ignores.len() >= 5000 {
                return Err(invalid("单个项目最多记录 5000 条 QA 忽略项"));
            }
            book.ignores.push(QaIgnore {
                block: block.to_owned(),
                paragraph: paragraph.to_owned(),
                code: code.to_owned(),
                note: note.to_owned(),
            });
            book.ignores.sort();
            let list = book.ignores.clone();
            Ok((book, list))
        })?;
        Ok(ignores)
    }

    /// 取消一条确定性 QA 忽略记录（不存在时幂等返回当前清单）。
    pub fn remove_qa_ignore(
        &self,
        project: &str,
        block: &str,
        paragraph: &str,
        code: &str,
    ) -> Result<Vec<QaIgnore>> {
        self.project(project)?;
        let file = self.qa_ignores_file(project)?;
        if file.load()?.is_none() {
            return Ok(Vec::new());
        }
        let paragraph = paragraph.trim();
        let code = code.trim();
        let (_, ignores) = file.update(|old| -> Result<_> {
            let mut book = old.map(|s| s.value).unwrap_or_default();
            book.ignores
                .retain(|it| !(it.block == block && it.paragraph == paragraph && it.code == code));
            book.ignores.sort();
            let list = book.ignores.clone();
            Ok((book, list))
        })?;
        Ok(ignores)
    }

    /// 复用已加载的 `Project` 与上下文执行单块确定性 QA，同时返回已通过结构校验的译稿，
    /// 避免整书批量扫描时重复读取 `project.json`、`context.json`、朱批与 `zh.json`。
    fn qa_block(
        &self,
        p: &crate::text_project::Project,
        source_block: &PromptBlock,
        context: Option<&super::super::ContextSnapshot>,
        allowed_terms: &[String],
        ignores: &BTreeSet<(&str, &str, &str)>,
    ) -> Result<(QaReport, Option<PromptBlock>)> {
        let project = p.id.as_str();
        let block = source_block.block_id.as_str();
        let bytes = self.read_translation(project, block)?;
        let structure = bytes
            .as_ref()
            .map(|b| self.texts().check_in(p, block, b))
            .transpose()?;
        let translation = if structure.as_ref().is_some_and(|s| s.valid) {
            Some(serde_json::from_slice::<PromptBlock>(
                bytes.as_deref().expect("checked bytes"),
            )?)
        } else {
            None
        };
        let mut issues = Vec::new();
        let Some(translation) = translation else {
            let ignored = ignores.contains(&(block, "", "no_translation"));
            if !ignored {
                issues.push(QaIssue {
                    paragraph: String::new(),
                    code: "no_translation",
                    message: "没有结构有效的译稿；请先完成初译或人工译稿。".into(),
                });
            }
            return Ok((
                QaReport {
                    project: project.into(),
                    block: block.into(),
                    paragraphs: source_block.paragraphs.len(),
                    issues,
                    ignored_issues: usize::from(ignored),
                },
                None,
            ));
        };
        let source_language = p.metadata.source_language.as_str();
        let source = &source_block.paragraphs;
        let target = &translation.paragraphs;
        let mut seen_ids = std::collections::HashSet::new();
        for (index, source_para) in source.iter().enumerate() {
            let Some(target_para) = target.get(index) else {
                issues.push(QaIssue {
                    paragraph: source_para.id.clone(),
                    code: "missing_paragraph",
                    message: "译稿缺少这一段。".into(),
                });
                continue;
            };
            if target_para.id != source_para.id {
                issues.push(QaIssue {
                    paragraph: source_para.id.clone(),
                    code: "paragraph_id_mismatch",
                    message: format!("译稿段号是 {}，与原文不一致。", target_para.id),
                });
            }
            if !seen_ids.insert(target_para.id.clone()) {
                issues.push(QaIssue {
                    paragraph: target_para.id.clone(),
                    code: "duplicate_paragraph",
                    message: "译稿里同一段号出现多次。".into(),
                });
            }
            if target_para.text.trim().is_empty() {
                issues.push(QaIssue {
                    paragraph: source_para.id.clone(),
                    code: "empty_translation",
                    message: "译文为空。".into(),
                });
            } else if target_para.text.trim() == source_para.text.trim() {
                issues.push(QaIssue {
                    paragraph: source_para.id.clone(),
                    code: "untranslated",
                    message: "译文与原文相同，可能未翻译。".into(),
                });
            }
            let source_digits: String = source_para
                .text
                .chars()
                .filter(|c| c.is_ascii_digit())
                .collect();
            let target_digits: String = target_para
                .text
                .chars()
                .filter(|c| c.is_ascii_digit())
                .collect();
            if source_digits != target_digits {
                issues.push(QaIssue {
                    paragraph: source_para.id.clone(),
                    code: "number_mismatch",
                    message: format_number_mismatch(&source_digits, &target_digits),
                });
            }
            if !target_para.text.trim().is_empty()
                && target_para.text.trim() != source_para.text.trim()
            {
                if let Some(message) = detect_source_script_leak(
                    source_language,
                    &source_para.text,
                    &target_para.text,
                    allowed_terms,
                ) {
                    issues.push(QaIssue {
                        paragraph: source_para.id.clone(),
                        code: "source_script_leak",
                        message,
                    });
                }
                if let Some(message) = detect_punctuation_mismatch(&target_para.text) {
                    issues.push(QaIssue {
                        paragraph: source_para.id.clone(),
                        code: "punctuation_mismatch",
                        message,
                    });
                }
                if let Some(message) = detect_ellipsis_dash_style(&target_para.text) {
                    issues.push(QaIssue {
                        paragraph: source_para.id.clone(),
                        code: "ellipsis_dash_style",
                        message,
                    });
                }
                if let Some(message) = detect_quote_nesting(&target_para.text) {
                    issues.push(QaIssue {
                        paragraph: source_para.id.clone(),
                        code: "quote_nesting",
                        message,
                    });
                }
            }
        }
        if target.len() > source.len() {
            issues.push(QaIssue {
                paragraph: String::new(),
                code: "extra_paragraph",
                message: "译稿比原文多出段落。".into(),
            });
        }
        let mut texts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for para in target {
            if !para.text.trim().is_empty() {
                *texts.entry(para.text.as_str()).or_default() += 1;
            }
        }
        for (text, count) in texts {
            if count > 1 {
                issues.push(QaIssue {
                    paragraph: String::new(),
                    code: "duplicate_text",
                    message: format!(
                        "同一段译文重复 {count} 次：{}",
                        text.chars().take(30).collect::<String>()
                    ),
                });
            }
        }
        if let Some(context) = context {
            match &context.glossary {
                crate::translation::Glossary::Legacy(entries) => {
                    for entry in entries {
                        for (source_para, target_para) in source.iter().zip(target) {
                            if source_para.text.contains(&entry.source)
                                && !entry.allowed.iter().any(|a| target_para.text.contains(a))
                            {
                                issues.push(QaIssue {
                                    paragraph: source_para.id.clone(),
                                    code: "term_inconsistent",
                                    message: format!("术语「{}」没有使用允许译法。", entry.source),
                                });
                            }
                        }
                    }
                }
                crate::translation::Glossary::Structured(_) => {
                    // QA has no explicit person/speaker associations. The shared
                    // evaluator therefore yields standalone term hints only.
                    for hint in super::hints::glossary_hints(
                        p,
                        &context.glossary,
                        source_block,
                        &translation,
                        &[],
                    )? {
                        issues.push(QaIssue {
                            paragraph: hint.paragraph,
                            code: "term_inconsistent",
                            message: format!(
                                "术语「{}」未见允许译法。{}",
                                hint.source, hint.message
                            ),
                        });
                    }
                }
            }
        }
        let before = issues.len();
        if !ignores.is_empty() {
            issues.retain(|it| !ignores.contains(&(block, it.paragraph.as_str(), it.code)));
        }
        let ignored_issues = before - issues.len();
        Ok((
            QaReport {
                project: project.into(),
                block: block.into(),
                paragraphs: source.len(),
                issues,
                ignored_issues,
            },
            Some(translation),
        ))
    }

    /// Deterministic, local QA. No model call, no writes, no approval.
    pub fn qa(&self, project: &str, block: &str) -> Result<QaReport> {
        let p = self.project(project)?;
        let (_, _, source) = find_block(&p, block)?;
        let context = self.current_context(project)?;
        let allowed_terms = collect_allowed_glossary_terms(context.as_ref());
        let ignore_list = self.qa_ignores(project)?;
        let ignore_set: BTreeSet<(&str, &str, &str)> = ignore_list
            .iter()
            .map(|it| (it.block.as_str(), it.paragraph.as_str(), it.code.as_str()))
            .collect();
        let (report, _) =
            self.qa_block(&p, source, context.as_ref(), &allowed_terms, &ignore_set)?;
        Ok(report)
    }

    /// 整书级批量确定性 QA 汇总（纯只读）：单次加载项目与上下文，逐块执行确定性核对，
    /// 汇总问题分布并复用已解析译稿生成段级短摘录。
    ///
    /// 未译块仅计入 `summary.untranslated_blocks` 与 `blocks[].has_translation = false`，
    /// 不把 `no_translation` 混入已译块的问题明细，避免半译书籍被大量未译提示淹没。
    pub fn project_qa_report(
        &self,
        project: &str,
        statuses: Option<&[super::super::BlockStatus]>,
    ) -> Result<ProjectQaReport> {
        let p = self.project(project)?;
        let context = self.current_context(project)?;
        let allowed_terms = collect_allowed_glossary_terms(context.as_ref());
        let ignore_list = self.qa_ignores(project)?;
        let ignore_set: BTreeSet<(&str, &str, &str)> = ignore_list
            .iter()
            .map(|it| (it.block.as_str(), it.paragraph.as_str(), it.code.as_str()))
            .collect();
        let status_map: BTreeMap<&str, &super::super::BlockStatus> = statuses
            .into_iter()
            .flatten()
            .map(|s| (s.block.as_str(), s))
            .collect();
        let mut summary = ProjectQaSummary::default();
        let mut by_code: BTreeMap<String, usize> = BTreeMap::new();
        let mut blocks = Vec::new();
        let mut issues = Vec::new();

        for chapter in &p.chapters {
            let chapter_title = chapter
                .parsing
                .as_ref()
                .map(|parsed| parsed.title.as_str())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or(&chapter.source_name)
                .to_owned();
            for prompt in &chapter.blocks {
                summary.total_blocks += 1;
                let status = status_map.get(prompt.block_id.as_str()).copied();
                let (state, state_label) = match status {
                    Some(st) => {
                        if matches!(
                            st.state,
                            super::super::BlockState::Finalized { .. }
                                | super::super::BlockState::HumanFinalized { .. }
                        ) {
                            summary.finalized_blocks += 1;
                        }
                        (
                            Some(block_state_code(&st.state).to_owned()),
                            Some(st.state.label().to_owned()),
                        )
                    }
                    None => (None, None),
                };
                let (report, translation) =
                    self.qa_block(&p, prompt, context.as_ref(), &allowed_terms, &ignore_set)?;
                let Some(translation) = translation else {
                    summary.untranslated_blocks += 1;
                    blocks.push(ProjectQaBlockSummary {
                        block: prompt.block_id.clone(),
                        chapter_id: chapter.id.clone(),
                        chapter_title: chapter_title.clone(),
                        state,
                        state_label,
                        paragraphs: report.paragraphs,
                        has_translation: false,
                        issue_count: 0,
                    });
                    continue;
                };
                summary.translated_blocks += 1;
                summary.checked_blocks += 1;
                summary.ignored_issues += report.ignored_issues;
                if report.issues.is_empty() {
                    summary.clean_blocks += 1;
                } else {
                    summary.blocks_with_issues += 1;
                    summary.total_issues += report.issues.len();
                    let target_paras: BTreeMap<&str, &str> = translation
                        .paragraphs
                        .iter()
                        .map(|para| (para.id.as_str(), para.text.as_str()))
                        .collect();
                    let source_paras: BTreeMap<&str, &str> = prompt
                        .paragraphs
                        .iter()
                        .map(|para| (para.id.as_str(), para.text.as_str()))
                        .collect();
                    for issue in &report.issues {
                        *by_code.entry(issue.code.to_owned()).or_default() += 1;
                        let source_excerpt = if issue.paragraph.is_empty() {
                            String::new()
                        } else {
                            source_paras
                                .get(issue.paragraph.as_str())
                                .map(|t| compact_excerpt(t, 80))
                                .unwrap_or_default()
                        };
                        let target_excerpt = if issue.paragraph.is_empty() {
                            String::new()
                        } else {
                            target_paras
                                .get(issue.paragraph.as_str())
                                .map(|t| compact_excerpt(t, 80))
                                .unwrap_or_default()
                        };
                        issues.push(ProjectQaIssue {
                            block: prompt.block_id.clone(),
                            chapter_id: chapter.id.clone(),
                            chapter_title: chapter_title.clone(),
                            paragraph: issue.paragraph.clone(),
                            code: issue.code,
                            message: issue.message.clone(),
                            source_excerpt,
                            target_excerpt,
                        });
                    }
                }
                blocks.push(ProjectQaBlockSummary {
                    block: prompt.block_id.clone(),
                    chapter_id: chapter.id.clone(),
                    chapter_title: chapter_title.clone(),
                    state,
                    state_label,
                    paragraphs: report.paragraphs,
                    has_translation: true,
                    issue_count: report.issues.len(),
                });
            }
        }

        Ok(ProjectQaReport {
            project: project.into(),
            founded: statuses.is_some(),
            summary,
            by_code,
            blocks,
            issues,
            ignores: ignore_list,
        })
    }
}

fn block_state_code(state: &super::super::BlockState) -> &'static str {
    match state {
        super::super::BlockState::NotStarted => "not_started",
        super::super::BlockState::Running { .. } => "running",
        super::super::BlockState::AwaitingApproval { .. } => "awaiting_approval",
        super::super::BlockState::Applied { .. } => "applied",
        super::super::BlockState::AwaitingYulan { .. } => "awaiting_yulan",
        super::super::BlockState::Finalized { .. } => "finalized",
        super::super::BlockState::Failed { .. } => "failed",
        super::super::BlockState::Cancelled { .. } => "cancelled",
        super::super::BlockState::Stale { .. } => "stale",
        super::super::BlockState::HumanApproved { .. } => "human_approved",
        super::super::BlockState::HumanFinalized { .. } => "human_finalized",
        super::super::BlockState::HumanStale { .. } => "human_stale",
        super::super::BlockState::Uncertain { .. } => "uncertain",
    }
}

fn compact_excerpt(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut prev_ws = false;
    let mut count = 0usize;
    let mut truncated = false;
    for ch in text.trim().chars() {
        let mapped = if ch.is_whitespace() { ' ' } else { ch };
        if mapped == ' ' && prev_ws {
            continue;
        }
        prev_ws = mapped == ' ';
        if count >= max_chars {
            truncated = true;
            break;
        }
        out.push(mapped);
        count += 1;
    }
    if truncated {
        out.push('…');
    }
    out
}

pub(super) fn format_number_mismatch(source_digits: &str, target_digits: &str) -> String {
    fn show(d: &str) -> &str {
        if d.is_empty() { "无" } else { d }
    }
    format!(
        "数字不一致：原文含 {}，译文含 {}。",
        show(source_digits),
        show(target_digits)
    )
}

fn collect_allowed_glossary_terms(context: Option<&super::super::ContextSnapshot>) -> Vec<String> {
    let mut allowed = Vec::new();
    if let Some(context) = context {
        match &context.glossary {
            crate::translation::Glossary::Legacy(entries) => {
                for entry in entries {
                    allowed.extend(
                        entry
                            .allowed
                            .iter()
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                    );
                }
            }
            crate::translation::Glossary::Structured(glossary) => {
                for term in &glossary.terms {
                    allowed.extend(
                        term.allowed
                            .iter()
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                    );
                }
                for person in &glossary.persons {
                    let name = person.name.trim();
                    if !name.is_empty() {
                        allowed.push(name.to_owned());
                    }
                    allowed.extend(
                        person
                            .aliases
                            .iter()
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                    );
                }
            }
        }
    }
    allowed.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    allowed.dedup();
    allowed
}

fn mask_allowed_terms(text: &str, allowed: &[String]) -> String {
    let mut masked = text.to_owned();
    for term in allowed {
        if masked.contains(term.as_str()) {
            masked = masked.replace(term.as_str(), " ");
        }
    }
    masked
}

fn is_japanese_kana(ch: char) -> bool {
    matches!(ch, '\u{3040}'..='\u{309F}')
        || (matches!(ch, '\u{30A1}'..='\u{30FF}') && !matches!(ch, '・' | 'ー'))
}

fn is_hangul(ch: char) -> bool {
    matches!(
        ch,
        '\u{AC00}'..='\u{D7A3}' | '\u{1100}'..='\u{11FF}' | '\u{3131}'..='\u{318E}'
    )
}

fn is_cyrillic(ch: char) -> bool {
    matches!(ch, '\u{0400}'..='\u{04FF}')
}

fn first_script_run(
    text: &str,
    predicate: impl Fn(char) -> bool,
    extend: impl Fn(char) -> bool,
) -> Option<String> {
    let mut run = String::new();
    for ch in text.chars() {
        if run.is_empty() {
            if predicate(ch) {
                run.push(ch);
            }
        } else if predicate(ch) || extend(ch) {
            if run.chars().count() < 16 {
                run.push(ch);
            }
        } else {
            break;
        }
    }
    (!run.is_empty()).then_some(run)
}

fn extract_western_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_alphabetic() || ((ch == '-' || ch == '\'') && !current.is_empty()) {
            current.push(ch);
        } else if !current.is_empty() {
            let trimmed = current.trim_matches(['-', '\'']);
            if !trimmed.is_empty() {
                words.push(trimmed.to_owned());
            }
            current.clear();
        }
    }
    let trimmed = current.trim_matches(['-', '\'']);
    if !trimmed.is_empty() {
        words.push(trimmed.to_owned());
    }
    words
}

pub(super) fn detect_source_script_leak(
    source_language: &str,
    source: &str,
    target: &str,
    allowed: &[String],
) -> Option<String> {
    let masked = mask_allowed_terms(target, allowed);
    match source_language {
        "ja" => first_script_run(&masked, is_japanese_kana, |ch| ch == 'ー')
            .map(|sample| format!("译文残留日语假名「{sample}」，请确认是否漏译。")),
        "ko" => first_script_run(&masked, is_hangul, |_| false)
            .map(|sample| format!("译文残留韩文字符「{sample}」，请确认是否漏译。")),
        "ru" => first_script_run(&masked, is_cyrillic, |_| false)
            .map(|sample| format!("译文残留俄语西里尔字符「{sample}」，请确认是否漏译。")),
        "fr" | "de" | "es" | "it" => {
            const FR_DIACRITICS: &str = "éèêëàâçîïôùûüÿœæÉÈÊËÀÂÇÎÏÔÙÛÜŸŒÆ";
            const DE_DIACRITICS: &str = "äöüßÄÖÜ";
            const ES_DIACRITICS: &str = "áéíóúüñÁÉÍÓÚÜÑ";
            const IT_DIACRITICS: &str = "àèéìíîòóùúÀÈÉÌÍÎÒÓÙÚ";
            let diacritics = match source_language {
                "fr" => FR_DIACRITICS,
                "de" => DE_DIACRITICS,
                "es" => ES_DIACRITICS,
                _ => IT_DIACRITICS,
            };
            let source_words: std::collections::HashSet<String> = extract_western_words(source)
                .into_iter()
                .map(|w| w.to_lowercase())
                .collect();
            for word in extract_western_words(&masked) {
                if word.chars().count() >= 2
                    && word.chars().any(|c| diacritics.contains(c))
                    && source_words.contains(&word.to_lowercase())
                {
                    return Some(format!("译文残留源语词「{word}」，请确认是否漏译。"));
                }
            }
            None
        }
        _ => None,
    }
}

fn strip_urls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("http://").or_else(|| rest.find("https://")) {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let end = tail
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '）' | '」' | '』' | '》' | '】' | ')' | ']')
            })
            .unwrap_or(tail.len());
        out.push(' ');
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

fn is_cjk_ideograph(ch: char) -> bool {
    matches!(ch, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}')
}

pub(super) fn detect_punctuation_mismatch(target: &str) -> Option<String> {
    let cleaned = strip_urls(target);
    const PAIRS: &[(char, char, &str)] = &[
        ('「', '」', "「」"),
        ('『', '』', "『』"),
        ('“', '”', "“”"),
        ('《', '》', "《》"),
        ('（', '）', "（）"),
        ('【', '】', "【】"),
    ];
    let mut bad_pairs = Vec::new();
    for &(open, close, label) in PAIRS {
        let mut depth: i32 = 0;
        let mut broken = false;
        for ch in cleaned.chars() {
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth < 0 {
                    broken = true;
                    depth = 0;
                }
            }
        }
        if broken || depth != 0 {
            bad_pairs.push(label);
        }
    }
    let mut halfwidth = Vec::new();
    let mut prev: Option<char> = None;
    for ch in cleaned.chars() {
        if matches!(ch, ',' | '?' | '!' | ';' | ':')
            && prev.is_some_and(is_cjk_ideograph)
            && !halfwidth.contains(&ch)
        {
            halfwidth.push(ch);
        }
        prev = Some(ch);
    }
    let mut parts = Vec::new();
    if !bad_pairs.is_empty() {
        parts.push(format!("{}未配对", bad_pairs.join("、")));
    }
    if !halfwidth.is_empty() {
        let joined: Vec<String> = halfwidth.into_iter().map(|c| c.to_string()).collect();
        parts.push(format!("含贴近汉字的半角标点（{}）", joined.join("、")));
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("标点异常：{}。", parts.join("；")))
    }
}

/// 检出中文正文里混用的 ASCII 省略号（`...`）或双连字符破折号（`--`），建议规范为 `……`／`——`。
/// 仅在含至少 2 个汉字的段落生效，并先剥离 URL 以免误报链接或 CLI 参数。
pub(super) fn detect_ellipsis_dash_style(target: &str) -> Option<String> {
    let cleaned = strip_urls(target);
    let cjk_count = cleaned.chars().filter(|&c| is_cjk_ideograph(c)).count();
    if cjk_count < 2 {
        return None;
    }
    let has_ascii_ellipsis = cleaned.contains("...");
    // 跳过紧贴 ASCII 字母/数字的 `--flag` 或数字范围，仅捕获中文语境下的破折号混用。
    let chars: Vec<char> = cleaned.chars().collect();
    let mut has_ascii_dash = false;
    let mut i = 0;
    while i + 1 < chars.len() {
        if chars[i] == '-' && chars[i + 1] == '-' {
            let mut end = i + 2;
            while end < chars.len() && chars[end] == '-' {
                end += 1;
            }
            let next_is_cli_flag = end < chars.len()
                && chars[end].is_ascii_alphabetic()
                && (i == 0 || chars[i - 1].is_whitespace());
            if !next_is_cli_flag {
                has_ascii_dash = true;
                break;
            }
            i = end;
            continue;
        }
        i += 1;
    }
    let mut parts = Vec::new();
    if has_ascii_ellipsis {
        parts.push("含 ASCII 省略号「...」（宜改为「……」）");
    }
    if has_ascii_dash {
        parts.push("含 ASCII 连字符破折号「--」（宜改为「——」）");
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("中文标点体例：{}。", parts.join("；")))
    }
}

/// 检出已配对但同级重复嵌套的中文引号（如 `“……“……”……”` 或 `「……「……」……」`），
/// 提示内层改用单引号 `‘’` 或双直角引号 `『』`；未配对情况由 `punctuation_mismatch` 负责，不重复报错。
pub(super) fn detect_quote_nesting(target: &str) -> Option<String> {
    let cleaned = strip_urls(target);
    const QUOTES: &[(char, char, &str, &str)] =
        &[('“', '”', "“”", "‘’"), ('「', '」', "「」", "『』")];
    let mut nested = Vec::new();
    for &(open, close, label, inner_hint) in QUOTES {
        let mut depth: i32 = 0;
        let mut max_depth: i32 = 0;
        let mut broken = false;
        for ch in cleaned.chars() {
            if ch == open {
                depth += 1;
                if depth > max_depth {
                    max_depth = depth;
                }
            } else if ch == close {
                depth -= 1;
                if depth < 0 {
                    broken = true;
                    break;
                }
            }
        }
        if !broken && depth == 0 && max_depth >= 2 {
            nested.push(format!("同级嵌套 {label}（内层宜用 {inner_hint}）"));
        }
    }
    if nested.is_empty() {
        None
    } else {
        Some(format!("引号层级异常：{}。", nested.join("；")))
    }
}
