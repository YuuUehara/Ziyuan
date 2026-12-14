//! 整书审校报告导出（Markdown / CSV，纯只读，零模型调用、零朝廷事件）。
//!
//! 汇总全书定稿进度、确定性 QA 检查结果、跨章待查清单与译/原字数比例异常软提示，
//! 供译者与校对离线核对或归档交接；绝不作为自动定稿或质量担保依据。

use super::super::{BlockStatus, IssueState, Result, Translations, read_approved_target};
use super::qa::ProjectQaReport;
use serde::Serialize;

/// 单段译/原字数比例异常软提示（仅用于审校报告参考，不构成定稿阻断）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LengthRatioAnomaly {
    pub block: String,
    pub chapter_id: String,
    pub chapter_title: String,
    pub paragraph: String,
    pub source_chars: usize,
    pub target_chars: usize,
    pub direction: &'static str,
    pub source_excerpt: String,
    pub target_excerpt: String,
}

/// 跨章待查在审校报告中的精简条目。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReviewReportIssue {
    pub issue_id: u64,
    pub paragraph: String,
    pub state: &'static str,
    pub current: bool,
    pub rule: String,
    pub body: String,
}

/// 整书审校报告（纯只读聚合视图）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProjectReviewReport {
    pub project: String,
    pub title: String,
    pub source_language: String,
    pub target_language: String,
    pub qa: ProjectQaReport,
    pub cross_chapter_issues: Vec<ReviewReportIssue>,
    pub length_anomalies: Vec<LengthRatioAnomaly>,
}

const MIN_RATIO_SOURCE_CHARS: usize = 15;
const MAX_LENGTH_ANOMALIES: usize = 100;

fn clip_excerpt(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    let mut out: String = trimmed.chars().take(max_chars).collect();
    if trimmed.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn issue_state_label(state: &IssueState) -> &'static str {
    match state {
        IssueState::Pending => "待核查",
        IssueState::Confirmed => "已确认",
        IssueState::Intentional => "刻意保留",
        IssueState::Resolved => "已解决",
    }
}

fn md_cell(text: &str) -> String {
    text.replace('\r', "")
        .replace('\n', " ")
        .replace('|', "\\|")
}

/// RFC-4180 CSV 转义 + 防电子表格公式注入（以 `=`、`+`、`-`、`@`、`\t`、`\r` 开头时前加 `'`）。
fn csv_cell(text: &str) -> String {
    let neutralized = match text.as_bytes().first() {
        Some(b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r') => format!("'{text}"),
        _ => text.to_owned(),
    };
    if neutralized.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", neutralized.replace('"', "\"\""))
    } else {
        neutralized
    }
}

impl Translations {
    /// 生成整书审校报告结构（纯只读、零落盘、不调用模型）。
    pub fn project_review_report(
        &self,
        project: &str,
        statuses: Option<&[BlockStatus]>,
    ) -> Result<ProjectReviewReport> {
        let proj = self.project(project)?;
        let qa = self.project_qa_report(project, statuses)?;
        let cross_chapter_issues = match self.issues(project) {
            Ok(list) => list
                .issues
                .into_iter()
                .map(|view| ReviewReportIssue {
                    issue_id: view.record.issue_id,
                    paragraph: view.record.input.paragraph,
                    state: issue_state_label(&view.record.state),
                    current: view.current,
                    rule: view.record.input.rule,
                    body: view.record.input.body,
                })
                .collect(),
            Err(_) => Vec::new(),
        };

        let mut length_anomalies = Vec::new();
        'chapters: for chapter in &proj.chapters {
            for block in &chapter.blocks {
                let Ok(Some(bytes)) = self.read_translation(project, &block.block_id) else {
                    continue;
                };
                let Ok(target) = read_approved_target(&bytes, &block.block_id) else {
                    continue;
                };
                let target_texts: Vec<&str> = match &target {
                    super::super::ApprovedTarget::Plain(b) => {
                        b.paragraphs.iter().map(|p| p.text.as_str()).collect()
                    }
                    super::super::ApprovedTarget::Marked(c) => {
                        c.paragraphs.iter().map(|p| p.text.as_str()).collect()
                    }
                };
                if target_texts.len() != block.paragraphs.len() {
                    continue;
                }
                let ch_title = chapter
                    .parsing
                    .as_ref()
                    .map(|p| p.title.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| chapter.source_name.clone());
                for (src, tgt_text) in block.paragraphs.iter().zip(&target_texts) {
                    let src_chars = src.text.chars().filter(|c| !c.is_whitespace()).count();
                    let tgt_chars = tgt_text.chars().filter(|c| !c.is_whitespace()).count();
                    if src_chars < MIN_RATIO_SOURCE_CHARS || tgt_chars == 0 {
                        continue;
                    }
                    let direction = if tgt_chars * 4 < src_chars {
                        Some("译文偏短（< 0.25x）")
                    } else if tgt_chars > src_chars * 4 {
                        Some("译文偏长（> 4.0x）")
                    } else {
                        None
                    };
                    if let Some(direction) = direction {
                        length_anomalies.push(LengthRatioAnomaly {
                            block: block.block_id.clone(),
                            chapter_id: chapter.id.clone(),
                            chapter_title: ch_title.clone(),
                            paragraph: src.id.clone(),
                            source_chars: src_chars,
                            target_chars: tgt_chars,
                            direction,
                            source_excerpt: clip_excerpt(&src.text, 48),
                            target_excerpt: clip_excerpt(tgt_text, 48),
                        });
                        if length_anomalies.len() >= MAX_LENGTH_ANOMALIES {
                            break 'chapters;
                        }
                    }
                }
            }
        }

        Ok(ProjectReviewReport {
            project: proj.id,
            title: proj.metadata.title,
            source_language: proj.metadata.source_language,
            target_language: proj.metadata.target_language,
            qa,
            cross_chapter_issues,
            length_anomalies,
        })
    }

    /// 渲染 Markdown 格式整书审校报告（纯只读）。
    pub fn render_review_report_markdown(
        &self,
        project: &str,
        statuses: Option<&[BlockStatus]>,
    ) -> Result<String> {
        let r = self.project_review_report(project, statuses)?;
        let s = &r.qa.summary;
        let mut out = String::new();
        out.push_str(&format!("# 整书审校报告：{}\n\n", r.title));
        out.push_str(&format!(
            "- **项目 ID**：`{}`\n- **语种方向**：`{}` → `{}`\n- **声明**：本报告仅汇总确定性机械检查、人工登记跨章待查与字数比例异常提示，供离线校对与交接核查，不构成文学或出版质量保证。\n\n",
            r.project, r.source_language, r.target_language
        ));
        out.push_str("## 一、全书进度与质检概览\n\n");
        out.push_str("| 指标 | 数量 |\n| --- | ---: |\n");
        out.push_str(&format!("| 总块数 | {} |\n", s.total_blocks));
        out.push_str(&format!("| 已译块 | {} |\n", s.translated_blocks));
        out.push_str(&format!("| 未译块 | {} |\n", s.untranslated_blocks));
        out.push_str(&format!("| 已定稿块 | {} |\n", s.finalized_blocks));
        out.push_str(&format!("| 无问题块 | {} |\n", s.clean_blocks));
        out.push_str(&format!("| 有问题块 | {} |\n", s.blocks_with_issues));
        out.push_str(&format!("| 确定性 QA 问题数 | {} |\n", s.total_issues));
        out.push_str(&format!("| 白名单已忽略数 | {} |\n", s.ignored_issues));
        out.push_str(&format!(
            "| 跨章待查条目数 | {} |\n",
            r.cross_chapter_issues.len()
        ));
        out.push_str(&format!(
            "| 译/原长度比异常提示数 | {} |\n\n",
            r.length_anomalies.len()
        ));

        if !r.qa.by_code.is_empty() {
            out.push_str("### 按确定性 QA 问题码分布\n\n");
            out.push_str("| 问题码 | 条数 |\n| --- | ---: |\n");
            for (code, count) in &r.qa.by_code {
                out.push_str(&format!("| `{}` | {} |\n", md_cell(code), count));
            }
            out.push('\n');
        }

        out.push_str("## 二、确定性 QA 问题明细\n\n");
        if r.qa.issues.is_empty() {
            out.push_str("无未忽略的确定性 QA 问题。\n\n");
        } else {
            out.push_str("| 块 | 段落 | 问题码 | 说明 | 原文摘录 | 译文摘录 |\n| --- | --- | --- | --- | --- | --- |\n");
            for it in &r.qa.issues {
                out.push_str(&format!(
                    "| `{}` | `{}` | `{}` | {} | {} | {} |\n",
                    md_cell(&it.block),
                    md_cell(&it.paragraph),
                    md_cell(it.code),
                    md_cell(&it.message),
                    md_cell(&it.source_excerpt),
                    md_cell(&it.target_excerpt),
                ));
            }
            out.push('\n');
        }

        out.push_str("## 三、跨章待查清单\n\n");
        if r.cross_chapter_issues.is_empty() {
            out.push_str("暂无跨章待查记录。\n\n");
        } else {
            out.push_str("| 编号 | 锚定段落 | 状态 | 有效性 | 规则 | 说明 |\n| ---: | --- | --- | --- | --- | --- |\n");
            for it in &r.cross_chapter_issues {
                out.push_str(&format!(
                    "| #{} | `{}` | {} | {} | {} | {} |\n",
                    it.issue_id,
                    md_cell(&it.paragraph),
                    it.state,
                    if it.current {
                        "当前有效"
                    } else {
                        "材料已变/过期"
                    },
                    md_cell(&it.rule),
                    md_cell(&it.body),
                ));
            }
            out.push('\n');
        }

        out.push_str("## 四、译/原字数比例异常提示（仅参考）\n\n");
        if r.length_anomalies.is_empty() {
            out.push_str("未发现译/原字数比例超过 4 倍或低于 0.25 倍的长段。\n");
        } else {
            out.push_str("| 块 | 段落 | 方向 | 原文字数 | 译文字数 | 原文摘录 | 译文摘录 |\n| --- | --- | --- | ---: | ---: | --- | --- |\n");
            for a in &r.length_anomalies {
                out.push_str(&format!(
                    "| `{}` | `{}` | {} | {} | {} | {} | {} |\n",
                    md_cell(&a.block),
                    md_cell(&a.paragraph),
                    a.direction,
                    a.source_chars,
                    a.target_chars,
                    md_cell(&a.source_excerpt),
                    md_cell(&a.target_excerpt),
                ));
            }
        }
        Ok(out)
    }

    /// 渲染 CSV 格式整书审校报告（RFC-4180 + 防公式注入，可选 Excel UTF-8 BOM）。
    pub fn render_review_report_csv(
        &self,
        project: &str,
        statuses: Option<&[BlockStatus]>,
        bom: bool,
    ) -> Result<String> {
        let r = self.project_review_report(project, statuses)?;
        let mut out = String::new();
        if bom {
            out.push('\u{feff}');
        }
        out.push_str(
            "section,block,paragraph,code_or_state,detail,source_excerpt,target_excerpt\n",
        );
        for it in &r.qa.issues {
            out.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                csv_cell("qa"),
                csv_cell(&it.block),
                csv_cell(&it.paragraph),
                csv_cell(it.code),
                csv_cell(&it.message),
                csv_cell(&it.source_excerpt),
                csv_cell(&it.target_excerpt),
            ));
        }
        for it in &r.cross_chapter_issues {
            let state = if it.current {
                it.state.to_owned()
            } else {
                format!("{}（材料已变）", it.state)
            };
            let detail = format!("#{} [{}] {}", it.issue_id, it.rule, it.body);
            out.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                csv_cell("cross_issue"),
                csv_cell(""),
                csv_cell(&it.paragraph),
                csv_cell(&state),
                csv_cell(&detail),
                csv_cell(""),
                csv_cell(""),
            ));
        }
        for a in &r.length_anomalies {
            let detail = format!(
                "{}（原文 {} 字 / 译文 {} 字）",
                a.direction, a.source_chars, a.target_chars
            );
            out.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                csv_cell("length_ratio"),
                csv_cell(&a.block),
                csv_cell(&a.paragraph),
                csv_cell(a.direction),
                csv_cell(&detail),
                csv_cell(&a.source_excerpt),
                csv_cell(&a.target_excerpt),
            ));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_project::{NewProject, Provenance, TextProjects};
    use std::fs;

    #[test]
    fn review_report_aggregates_qa_cross_issues_and_length_ratio_with_csv_safety() {
        let dir =
            std::env::temp_dir().join(format!("ziyuan-review-report-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let tp = TextProjects::new(&dir);
        let proj = tp
            .create(NewProject {
                title: "审校|测试".into(),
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
        fs::write(
            &ch1,
            "これは非常に長い日本語の文章であり、訳文が極端に短いと異常比率として検出される。\n\n第二段落の原文には数字 42 がある。\n",
        )
        .unwrap();
        let proj = tp.import(&proj.id, &[ch1]).unwrap();
        let block = &proj.chapters[0].blocks[0];
        let t = Translations::new(&dir);

        // 写入带极短译文和公式前缀 + 漏数字的译稿。
        let mut zh = block.clone();
        zh.paragraphs[0].text = "=极短".into();
        zh.paragraphs[1].text = "第二段漏了数字。".into();
        let out_path = dir.join(crate::translation::output_rel(&proj.id, &block.block_id));
        fs::create_dir_all(out_path.parent().unwrap()).unwrap();
        fs::write(&out_path, zh.serialized().unwrap()).unwrap();

        // 登记一条跨章待查。
        let issues_list = t.issues(&proj.id).unwrap();
        t.add_issue(
            &proj.id,
            &crate::translation::IssueInput {
                paragraph: block.paragraphs[0].id.clone(),
                related: Vec::new(),
                rule: "人称核对".into(),
                body: "=SUM(1,2) 待确认语气".into(),
            },
            &issues_list.fingerprint,
        )
        .unwrap();

        let md = t.render_review_report_markdown(&proj.id, None).unwrap();
        assert!(md.contains("# 整书审校报告：审校|测试"), "{md}");
        assert!(md.contains("number_mismatch"), "{md}");
        assert!(md.contains("人称核对"), "{md}");
        assert!(md.contains("译文偏短（< 0.25x）"), "{md}");

        let csv = t.render_review_report_csv(&proj.id, None, true).unwrap();
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("qa,"), "{csv}");
        assert!(csv.contains("cross_issue,"), "{csv}");
        assert!(csv.contains("length_ratio,"), "{csv}");
        assert!(
            csv.contains("'=极短"),
            "CSV 必须中和前导 `=` 防止公式注入：{csv}"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
