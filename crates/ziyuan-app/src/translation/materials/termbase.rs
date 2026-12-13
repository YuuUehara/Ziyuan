//! 术语表交换：CSV 与 TBX 都保存类别、范围、可用起点、读音、证据与称谓规则。
//!
//! 两个方向都只合并进本地资料草稿（未批准、不外发、不调用模型）。CSV 以表头取列，
//! 旧八列表格仍可读；无法解析的行整批拒绝，不静默丢字段或改写成「通用」类别。
use super::super::{
    GlossaryEvidence, GlossaryPosition, GlossaryScope, GlossarySpeaker, GlossaryStatus, Person,
    PersonVoice, Result, StructuredGlossary, Term, TermCategory, Translations, invalid,
};
use super::MaterialSave;

mod csv;
mod propose;
mod tbx;

pub use propose::{TermCandidate, TermProposalReport};

fn split_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn encode_position(position: &GlossaryPosition) -> String {
    match &position.paragraph {
        Some(paragraph) => format!("{}:{paragraph}", position.chapter),
        None => position.chapter.clone(),
    }
}

fn decode_position(value: &str, row: usize, field: &str) -> Result<GlossaryPosition> {
    let value = value.trim();
    if value.is_empty() {
        return Err(invalid(format!("第 {row} 行 {field} 不得为空")));
    }
    let (chapter, paragraph) = match value.split_once(':') {
        Some((chapter, paragraph)) => {
            if paragraph.is_empty() {
                return Err(invalid(format!("第 {row} 行 {field} 段落为空")));
            }
            (chapter, Some(paragraph.to_owned()))
        }
        None => (value, None),
    };
    if chapter.is_empty() {
        return Err(invalid(format!("第 {row} 行 {field} 缺少章 ID")));
    }
    Ok(GlossaryPosition {
        chapter: chapter.to_owned(),
        paragraph,
    })
}

fn encode_scope(scope: &GlossaryScope) -> String {
    match scope {
        GlossaryScope::Project => "project".into(),
        GlossaryScope::Range { from, to } => {
            format!("range:{}..{}", encode_position(from), encode_position(to))
        }
    }
}

fn decode_scope(value: &str, row: usize) -> Result<GlossaryScope> {
    let value = value.trim();
    match value {
        "" | "project" => Ok(GlossaryScope::Project),
        _ => {
            let range = value.strip_prefix("range:").ok_or_else(|| {
                invalid(format!("第 {row} 行范围只接受 project 或 range:<起>..<止>"))
            })?;
            let (from, to) = range
                .split_once("..")
                .ok_or_else(|| invalid(format!("第 {row} 行范围缺少 .. 分隔的起止位置")))?;
            Ok(GlossaryScope::Range {
                from: decode_position(from, row, "范围起点")?,
                to: decode_position(to, row, "范围终点")?,
            })
        }
    }
}

fn decode_available_from(value: &str, row: usize) -> Result<Option<GlossaryPosition>> {
    let value = value.trim();
    if value.is_empty() {
        Ok(None)
    } else {
        Ok(Some(decode_position(value, row, "可用起点")?))
    }
}

fn decode_evidence(value: &str, row: usize) -> Result<Vec<GlossaryEvidence>> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(value).map_err(|e| invalid(format!("第 {row} 行证据不是有效 JSON：{e}")))
}

fn decode_examples(value: &str, row: usize) -> Result<Option<Vec<String>>> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.starts_with('[') {
        let examples: Vec<String> = serde_json::from_str(value)
            .map_err(|e| invalid(format!("第 {row} 行声线范例不是有效 JSON：{e}")))?;
        Ok((!examples.is_empty()).then_some(examples))
    } else {
        let examples = split_list(value);
        Ok((!examples.is_empty()).then_some(examples))
    }
}

fn decode_status(value: &str) -> GlossaryStatus {
    if value.trim() == "confirmed" {
        GlossaryStatus::Confirmed
    } else {
        GlossaryStatus::Tentative
    }
}

fn decode_category(value: &str, row: usize) -> Result<TermCategory> {
    Ok(match value.trim() {
        "" | "common" => TermCategory::Common,
        "person_name" => TermCategory::PersonName,
        "place" => TermCategory::Place,
        "organization" => TermCategory::Organization,
        "title" => TermCategory::Title,
        "culture" => TermCategory::Culture,
        other => {
            return Err(invalid(format!(
                "第 {row} 行类别未知：{other}（可用 person_name／place／organization／title／culture／common）"
            )));
        }
    })
}

fn decode_speaker(value: &str, row: usize) -> Result<GlossarySpeaker> {
    let value = value.trim();
    Ok(match value {
        "" | "unknown" => GlossarySpeaker::Unknown,
        "narration" => GlossarySpeaker::Narration,
        _ => {
            let id = value.strip_prefix("person:").ok_or_else(|| {
                invalid(format!(
                    "第 {row} 行说话人只接受 person:<人物ID>、narration 或 unknown"
                ))
            })?;
            if id.is_empty() {
                return Err(invalid(format!("第 {row} 行说话人缺少人物 ID")));
            }
            GlossarySpeaker::Person {
                person_id: id.to_owned(),
            }
        }
    })
}

fn encode_speaker(speaker: &GlossarySpeaker) -> String {
    match speaker {
        GlossarySpeaker::Person { person_id } => format!("person:{person_id}"),
        GlossarySpeaker::Narration => "narration".into(),
        GlossarySpeaker::Unknown => "unknown".into(),
    }
}

impl Translations {
    /// 从译稿编辑器一键收录单条术语或人物到本项目本地资料草稿（不自动批准上下文，不覆盖译稿）。
    pub fn quick_add_material(
        &self,
        project: &str,
        input: &QuickMaterialInput,
    ) -> Result<QuickMaterialReceipt> {
        self.project(project)?;
        let existing = self
            .material_draft(project)
            .map_err(|e| invalid(e.to_string()))?;
        let mut material =
            existing
                .as_ref()
                .map(|d| d.material.clone())
                .unwrap_or(StructuredGlossary {
                    format: 2,
                    terms: Vec::new(),
                    persons: Vec::new(),
                });
        material.format = 2;

        let (kind, entry_id, updated_existing) = match input {
            QuickMaterialInput::Term {
                source,
                target,
                category,
                note,
            } => {
                let source = source.trim();
                let target = target.trim();
                if source.is_empty() || target.is_empty() {
                    return Err(invalid("收录术语须同时填写原文与译法"));
                }
                let cat = match category.as_deref().map(str::trim).unwrap_or("") {
                    "" | "common" | "通用" | "other" | "其他" => TermCategory::Common,
                    "person_name" | "人名" => TermCategory::PersonName,
                    "place" | "地名" => TermCategory::Place,
                    "organization" | "org" | "组织" => TermCategory::Organization,
                    "title" | "官职" | "头衔" => TermCategory::Title,
                    "culture" | "文化" => TermCategory::Culture,
                    other => {
                        return Err(invalid(format!(
                            "不支持的术语分类：{other}（可用 person_name／place／organization／title／culture／common）"
                        )));
                    }
                };
                if let Some(found) = material.terms.iter_mut().find(|t| t.source == source) {
                    if !found.allowed.iter().any(|a| a == target) {
                        found.allowed.push(target.to_owned());
                    }
                    if let Some(n) = note.as_deref().filter(|s| !s.trim().is_empty()) {
                        found.note = Some(n.trim().to_owned());
                    }
                    ("term", found.term_id.clone(), true)
                } else {
                    let mut seq = material.terms.len() + 1;
                    let mut id = format!("term-quick-{seq:03}");
                    while material.terms.iter().any(|t| t.term_id == id) {
                        seq += 1;
                        id = format!("term-quick-{seq:03}");
                    }
                    material.terms.push(Term {
                        term_id: id.clone(),
                        source: source.to_owned(),
                        category: cat,
                        allowed: vec![target.to_owned()],
                        note: note
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                        scope: GlossaryScope::Project,
                        available_from: None,
                        evidence: Vec::new(),
                        status: GlossaryStatus::Tentative,
                    });
                    ("term", id, false)
                }
            }
            QuickMaterialInput::Person { name, alias, voice } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(invalid("收录人物须填写姓名"));
                }
                let alias_clean = alias
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let voice_clean = voice
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("译稿快速收录");
                if let Some(found) = material.persons.iter_mut().find(|p| p.name == name) {
                    if let Some(al) = alias_clean
                        && !found.aliases.iter().any(|a| a == &al)
                    {
                        found.aliases.push(al);
                    }
                    ("person", found.person_id.clone(), true)
                } else {
                    let mut seq = material.persons.len() + 1;
                    let mut id = format!("person-quick-{seq:03}");
                    while material.persons.iter().any(|p| p.person_id == id) {
                        seq += 1;
                        id = format!("person-quick-{seq:03}");
                    }
                    material.persons.push(Person {
                        person_id: id.clone(),
                        available_from: None,
                        name: name.to_owned(),
                        reading: None,
                        aliases: alias_clean.into_iter().collect(),
                        terms: Vec::new(),
                        address_rules: Vec::new(),
                        voice: PersonVoice {
                            description: voice_clean.to_owned(),
                            examples: None,
                        },
                        evidence: Vec::new(),
                        status: GlossaryStatus::Tentative,
                    });
                    ("person", id, false)
                }
            }
        };

        let material_bytes = serde_json::to_vec(&material)?;
        let receipt = self
            .save_material_draft(
                project,
                &MaterialSave {
                    request_id: format!(
                        "quick-material-{}",
                        &super::super::sha256_hex(&material_bytes)[..16]
                    ),
                    expected_revision: existing.as_ref().map(|d| d.revision.clone()),
                    material,
                },
            )
            .map_err(|e| invalid(e.to_string()))?;

        Ok(QuickMaterialReceipt {
            kind,
            id: entry_id,
            updated_existing,
            revision: receipt.revision,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum QuickMaterialInput {
    Term {
        source: String,
        target: String,
        #[serde(default)]
        category: Option<String>,
        #[serde(default)]
        note: Option<String>,
    },
    Person {
        name: String,
        #[serde(default)]
        alias: Option<String>,
        #[serde(default)]
        voice: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct QuickMaterialReceipt {
    pub kind: &'static str,
    pub id: String,
    pub updated_existing: bool,
    pub revision: String,
}

fn status_text(status: &GlossaryStatus) -> &'static str {
    match *status {
        GlossaryStatus::Confirmed => "confirmed",
        GlossaryStatus::Tentative => "tentative",
    }
}

fn optional_text(value: &str) -> Option<String> {
    // 备注等字段可能含有意保留的尾随制表符或换行：只在全空白时视为空。
    (!value.trim().is_empty()).then(|| value.to_owned())
}

fn category_text(category: &TermCategory) -> String {
    serde_json::to_value(category)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "common".into())
}

#[cfg(test)]
mod a3_tests;
