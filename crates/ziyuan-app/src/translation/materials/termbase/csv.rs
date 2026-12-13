use std::collections::BTreeMap;

use super::super::super::{
    AddressRule, Person, PersonVoice, Result, StructuredGlossary, Term, Translations, invalid,
};
use super::super::{MaterialReceipt, MaterialSave};
use super::{
    category_text, decode_available_from, decode_category, decode_evidence, decode_examples,
    decode_scope, decode_speaker, decode_status, encode_position, encode_scope, encode_speaker,
    optional_text, split_list, status_text,
};

pub(crate) const CSV_HEADER: &[&str] = &[
    "kind",
    "id",
    "source",
    "name",
    "allowed",
    "aliases",
    "status",
    "note",
    "category",
    "scope",
    "available_from",
    "reading",
    "evidence",
    "target",
    "speaker",
    "term",
    "owner",
    "terms",
    "voice",
    "examples",
];

fn quote(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

/// 完整 CSV 读取器：支持带引号的逗号、引号与换行。记录按出现顺序返回。
fn parse_csv(text: &str) -> Result<Vec<Vec<String>>> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => record.push(std::mem::take(&mut field)),
            '\r' if !quoted => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            '\n' if !quoted => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            _ => field.push(c),
        }
    }
    if quoted {
        return Err(invalid("术语表 CSV 有未闭合的引号"));
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    Ok(records)
}

struct Columns {
    index: BTreeMap<String, usize>,
}

impl Columns {
    fn of(header: &[String]) -> Result<Self> {
        let mut index = BTreeMap::new();
        for (i, name) in header.iter().enumerate() {
            let name = name.trim().trim_start_matches('\u{feff}').to_owned();
            if name.is_empty() {
                continue;
            }
            if index.insert(name.clone(), i).is_some() {
                return Err(invalid(format!("术语表表头重复列：{name}")));
            }
        }
        if !index.contains_key("kind") || !index.contains_key("id") {
            return Err(invalid("术语表缺少 kind 或 id 列"));
        }
        Ok(Self { index })
    }

    fn get<'a>(&self, row: &'a [String], column: &str) -> &'a str {
        self.index
            .get(column)
            .and_then(|&i| row.get(i))
            .map(String::as_str)
            .unwrap_or("")
    }
}

impl Translations {
    /// 导出本地资料草稿：术语、人物与称谓规则各占一行，其余字段原样保存。
    pub fn export_termbase_csv(&self, project: &str) -> Result<String> {
        let draft = self
            .material_draft(project)
            .map_err(|e| invalid(e.to_string()))?
            .ok_or_else(|| invalid("尚无本地资料草稿"))?;
        let mut rows = Vec::new();
        for term in &draft.material.terms {
            let mut row = vec![String::new(); CSV_HEADER.len()];
            let mut put = |column: &str, value: String| {
                if let Some(i) = CSV_HEADER.iter().position(|c| *c == column) {
                    row[i] = value;
                }
            };
            put("kind", "term".into());
            put("id", quote(&term.term_id));
            put("source", quote(&term.source));
            put("allowed", quote(&term.allowed.join(";")));
            put("status", status_text(&term.status).into());
            put("note", quote(term.note.as_deref().unwrap_or("")));
            put("category", category_text(&term.category));
            put("scope", quote(&encode_scope(&term.scope)));
            put(
                "available_from",
                quote(
                    &term
                        .available_from
                        .as_ref()
                        .map(encode_position)
                        .unwrap_or_default(),
                ),
            );
            put(
                "evidence",
                quote(&serde_json::to_string(&term.evidence).unwrap_or_else(|_| "[]".into())),
            );
            rows.push(row);
        }
        for person in &draft.material.persons {
            let mut row = vec![String::new(); CSV_HEADER.len()];
            let mut put = |column: &str, value: String| {
                if let Some(i) = CSV_HEADER.iter().position(|c| *c == column) {
                    row[i] = value;
                }
            };
            put("kind", "person".into());
            put("id", quote(&person.person_id));
            put("name", quote(&person.name));
            put("aliases", quote(&person.aliases.join(";")));
            put("status", status_text(&person.status).into());
            put("reading", quote(person.reading.as_deref().unwrap_or("")));
            put(
                "available_from",
                quote(
                    &person
                        .available_from
                        .as_ref()
                        .map(encode_position)
                        .unwrap_or_default(),
                ),
            );
            put("terms", quote(&person.terms.join(";")));
            put("voice", quote(&person.voice.description));
            put(
                "examples",
                quote(
                    &person
                        .voice
                        .examples
                        .as_ref()
                        .map(|e| serde_json::to_string(e).unwrap_or_else(|_| "[]".into()))
                        .unwrap_or_default(),
                ),
            );
            put(
                "evidence",
                quote(&serde_json::to_string(&person.evidence).unwrap_or_else(|_| "[]".into())),
            );
            rows.push(row);
        }
        for person in &draft.material.persons {
            for rule in &person.address_rules {
                let mut row = vec![String::new(); CSV_HEADER.len()];
                let mut put = |column: &str, value: String| {
                    if let Some(i) = CSV_HEADER.iter().position(|c| *c == column) {
                        row[i] = value;
                    }
                };
                put("kind", "rule".into());
                put("owner", quote(&person.person_id));
                put("target", quote(&rule.target));
                put("speaker", quote(&encode_speaker(&rule.speaker)));
                put("term", quote(&rule.term));
                put("scope", quote(&encode_scope(&rule.scope)));
                put("note", quote(rule.note.as_deref().unwrap_or("")));
                put(
                    "evidence",
                    quote(&serde_json::to_string(&rule.evidence).unwrap_or_else(|_| "[]".into())),
                );
                rows.push(row);
            }
        }
        let mut lines = vec![CSV_HEADER.join(",")];
        lines.extend(rows.into_iter().map(|row| row.join(",")));
        Ok(lines.join("\n") + "\n")
    }

    /// 导出本地资料草稿 CSV；`bom = true` 时在文件头写入 UTF-8 BOM（Excel 双击不乱码）。
    pub fn export_termbase_csv_with_bom(&self, project: &str, bom: bool) -> Result<String> {
        let csv = self.export_termbase_csv(project)?;
        if bom {
            Ok(format!("\u{feff}{csv}"))
        } else {
            Ok(csv)
        }
    }

    /// 合并 CSV 到当前草稿。旧八列表头仍可读，缺的字段取安全默认值。
    pub fn import_termbase_csv(&self, project: &str, bytes: &[u8]) -> Result<MaterialReceipt> {
        let source_language = self
            .project(project)
            .ok()
            .map(|p| p.metadata.source_language);
        let (text, _) =
            crate::text_project::decode_text_bytes_for_language(bytes, source_language.as_deref())
                .map_err(|msg| invalid(format!("术语表{msg}")))?;
        let records = parse_csv(&text)?;
        let mut rows = records
            .into_iter()
            .filter(|row| row.iter().any(|cell| !cell.trim().is_empty()));
        let header = rows.next().ok_or_else(|| invalid("术语表没有表头"))?;
        if header
            .first()
            .is_none_or(|c| c.trim().trim_start_matches('\u{feff}') != "kind")
        {
            return Err(invalid("术语表缺少 kind 表头"));
        }
        let columns = Columns::of(&header)?;
        let mut terms: BTreeMap<String, Term> = BTreeMap::new();
        let mut persons: BTreeMap<String, Person> = BTreeMap::new();
        let mut rules: Vec<(String, AddressRule)> = Vec::new();
        let mut imported = 0usize;
        for (offset, row) in rows.enumerate() {
            let number = offset + 2;
            let kind = columns.get(&row, "kind").trim();
            if kind.is_empty() {
                return Err(invalid(format!("第 {number} 行缺少 kind")));
            }
            let id = columns.get(&row, "id").trim();
            if kind != "rule" && id.is_empty() {
                return Err(invalid(format!("第 {number} 行缺少 ID")));
            }
            match kind {
                "term" => {
                    let source = columns.get(&row, "source").trim();
                    let allowed = split_list(columns.get(&row, "allowed"));
                    if source.is_empty() || allowed.is_empty() {
                        return Err(invalid(format!("第 {number} 行术语缺原文或允许译法")));
                    }
                    terms.insert(
                        id.to_owned(),
                        Term {
                            term_id: id.to_owned(),
                            source: source.to_owned(),
                            category: decode_category(columns.get(&row, "category"), number)?,
                            allowed,
                            note: optional_text(columns.get(&row, "note")),
                            scope: decode_scope(columns.get(&row, "scope"), number)?,
                            available_from: decode_available_from(
                                columns.get(&row, "available_from"),
                                number,
                            )?,
                            evidence: decode_evidence(columns.get(&row, "evidence"), number)?,
                            status: decode_status(columns.get(&row, "status")),
                        },
                    );
                }
                "person" => {
                    let name = columns.get(&row, "name").trim();
                    if name.is_empty() {
                        return Err(invalid(format!("第 {number} 行人物缺少姓名")));
                    }
                    persons.insert(
                        id.to_owned(),
                        Person {
                            person_id: id.to_owned(),
                            available_from: decode_available_from(
                                columns.get(&row, "available_from"),
                                number,
                            )?,
                            name: name.to_owned(),
                            reading: optional_text(columns.get(&row, "reading")),
                            aliases: split_list(columns.get(&row, "aliases")),
                            terms: split_list(columns.get(&row, "terms")),
                            address_rules: Vec::new(),
                            voice: PersonVoice {
                                description: {
                                    let voice = columns.get(&row, "voice").trim();
                                    if voice.is_empty() {
                                        "导入".into()
                                    } else {
                                        voice.to_owned()
                                    }
                                },
                                examples: decode_examples(columns.get(&row, "examples"), number)?,
                            },
                            evidence: decode_evidence(columns.get(&row, "evidence"), number)?,
                            status: decode_status(columns.get(&row, "status")),
                        },
                    );
                }
                "rule" => {
                    let owner = columns.get(&row, "owner").trim();
                    if owner.is_empty() {
                        return Err(invalid(format!(
                            "第 {number} 行称谓规则缺少 owner（人物 ID）"
                        )));
                    }
                    for (field, value) in [
                        ("target", columns.get(&row, "target")),
                        ("term", columns.get(&row, "term")),
                    ] {
                        if value.trim().is_empty() {
                            return Err(invalid(format!("第 {number} 行称谓规则缺少 {field}")));
                        }
                    }
                    rules.push((
                        owner.to_owned(),
                        AddressRule {
                            target: columns.get(&row, "target").trim().to_owned(),
                            speaker: decode_speaker(columns.get(&row, "speaker"), number)?,
                            scope: decode_scope(columns.get(&row, "scope"), number)?,
                            term: columns.get(&row, "term").trim().to_owned(),
                            note: optional_text(columns.get(&row, "note")),
                            evidence: decode_evidence(columns.get(&row, "evidence"), number)?,
                        },
                    ));
                }
                other => return Err(invalid(format!("第 {number} 行类型未知：{other}"))),
            }
            imported += 1;
        }
        if imported == 0 && terms.is_empty() && persons.is_empty() {
            return Err(invalid("术语表没有可导入的行"));
        }
        for (owner, rule) in rules {
            let person = persons
                .get_mut(&owner)
                .ok_or_else(|| invalid(format!("称谓规则所属人物 {owner} 不在同一份术语表里")))?;
            person.address_rules.push(rule);
        }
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
        for term in terms.into_values() {
            material.terms.retain(|t| t.term_id != term.term_id);
            material.terms.push(term);
        }
        for person in persons.into_values() {
            material.persons.retain(|p| p.person_id != person.person_id);
            material.persons.push(person);
        }
        self.save_material_draft(
            project,
            &MaterialSave {
                request_id: format!(
                    "termbase-import-{}",
                    &super::super::super::sha256_hex(bytes)[..16]
                ),
                expected_revision: existing.as_ref().map(|d| d.revision.clone()),
                material,
            },
        )
        .map_err(|e| invalid(e.to_string()))
    }
}
