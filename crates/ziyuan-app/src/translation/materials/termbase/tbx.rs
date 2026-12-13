use super::super::super::{
    AddressRule, GlossaryEvidence, Person, PersonVoice, Result, StructuredGlossary, Term,
    Translations, invalid,
};
use super::super::{MaterialReceipt, MaterialSave};
use super::{
    category_text, decode_available_from, decode_category, decode_evidence, decode_examples,
    decode_scope, decode_status, encode_position, encode_scope, optional_text, split_list,
    status_text,
};

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn xml_unescape(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn tag_value(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)? + start;
    Some(xml_unescape(&block[start..end]))
}

fn descrip(block: &str, kind: &str) -> Option<String> {
    let marker = format!("<descrip type=\"{kind}\">");
    let start = block.find(&marker)? + marker.len();
    let end = block[start..].find("</descrip>")? + start;
    Some(xml_unescape(&block[start..end]))
}

fn descrip_xml(kind: &str, value: &str) -> String {
    format!(
        "<descrip type=\"{}\">{}</descrip>",
        xml_escape(kind),
        xml_escape(value)
    )
}

fn evidence_json(evidence: &[GlossaryEvidence]) -> String {
    serde_json::to_string(evidence).unwrap_or_else(|_| "[]".into())
}

impl Translations {
    pub fn export_termbase_tbx(&self, project: &str) -> Result<String> {
        let draft = self
            .material_draft(project)
            .map_err(|e| invalid(e.to_string()))?
            .ok_or_else(|| invalid("尚无本地资料草稿"))?;
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tbx><body>\n");
        for term in &draft.material.terms {
            out.push_str(&format!(
                "  <termEntry id=\"{}\">",
                xml_escape(&term.term_id)
            ));
            out.push_str(&descrip_xml("kind", "term"));
            out.push_str(&descrip_xml("category", &category_text(&term.category)));
            out.push_str(&descrip_xml("scope", &encode_scope(&term.scope)));
            out.push_str(&descrip_xml(
                "available_from",
                &term
                    .available_from
                    .as_ref()
                    .map(encode_position)
                    .unwrap_or_default(),
            ));
            out.push_str(&descrip_xml("evidence", &evidence_json(&term.evidence)));
            out.push_str(&descrip_xml("status", status_text(&term.status)));
            out.push_str(&descrip_xml("allowed", &term.allowed.join(";")));
            out.push_str(&descrip_xml("note", term.note.as_deref().unwrap_or("")));
            out.push_str(&format!(
                "<langSet><tig><term>{}</term></tig></langSet></termEntry>\n",
                xml_escape(&term.source)
            ));
        }
        for person in &draft.material.persons {
            out.push_str(&format!(
                "  <termEntry id=\"{}\">",
                xml_escape(&person.person_id)
            ));
            out.push_str(&descrip_xml("kind", "person"));
            out.push_str(&descrip_xml("status", status_text(&person.status)));
            out.push_str(&descrip_xml(
                "reading",
                person.reading.as_deref().unwrap_or(""),
            ));
            out.push_str(&descrip_xml(
                "available_from",
                &person
                    .available_from
                    .as_ref()
                    .map(encode_position)
                    .unwrap_or_default(),
            ));
            out.push_str(&descrip_xml("aliases", &person.aliases.join(";")));
            out.push_str(&descrip_xml("terms", &person.terms.join(";")));
            out.push_str(&descrip_xml("voice", &person.voice.description));
            out.push_str(&descrip_xml(
                "examples",
                &person
                    .voice
                    .examples
                    .as_ref()
                    .map(|e| serde_json::to_string(e).unwrap_or_else(|_| "[]".into()))
                    .unwrap_or_default(),
            ));
            out.push_str(&descrip_xml("evidence", &evidence_json(&person.evidence)));
            out.push_str(&descrip_xml(
                "address_rules",
                &serde_json::to_string(&person.address_rules).unwrap_or_else(|_| "[]".into()),
            ));
            out.push_str(&format!(
                "<langSet><tig><term>{}</term></tig></langSet></termEntry>\n",
                xml_escape(&person.name)
            ));
        }
        out.push_str("</body></tbx>\n");
        Ok(out)
    }

    /// 合并 TBX 到本地草稿；与 CSV 共用同一套字段校验与合并规则。
    pub fn import_termbase_tbx(&self, project: &str, bytes: &[u8]) -> Result<MaterialReceipt> {
        let source_language = self
            .project(project)
            .ok()
            .map(|p| p.metadata.source_language);
        let (text, _) =
            crate::text_project::decode_text_bytes_for_language(bytes, source_language.as_deref())
                .map_err(|msg| invalid(format!("TBX {msg}")))?;
        let mut terms = Vec::new();
        let mut persons = Vec::new();
        let mut imported = 0usize;
        for block in text.split("<termEntry").skip(1) {
            let id_start = block
                .find("id=\"")
                .ok_or_else(|| invalid("TBX 的 termEntry 缺少 id"))?
                + 4;
            let id_end = block[id_start..]
                .find('"')
                .ok_or_else(|| invalid("TBX 的 termEntry id 未闭合"))?;
            let id = block[id_start..id_start + id_end].to_owned();
            let kind = descrip(block, "kind").unwrap_or_else(|| "term".into());
            let term = tag_value(block, "term").unwrap_or_default();
            let status = decode_status(&descrip(block, "status").unwrap_or_default());
            let row = imported + 1;
            match kind.as_str() {
                "person" => {
                    if term.trim().is_empty() {
                        return Err(invalid(format!("TBX 第 {row} 个人物缺少姓名")));
                    }
                    let examples =
                        decode_examples(&descrip(block, "examples").unwrap_or_default(), row)?;
                    let rules: Vec<AddressRule> = {
                        let value = descrip(block, "address_rules").unwrap_or_default();
                        if value.trim().is_empty() {
                            Vec::new()
                        } else {
                            serde_json::from_str(&value).map_err(|e| {
                                invalid(format!("TBX 第 {row} 份称谓规则不是有效 JSON：{e}"))
                            })?
                        }
                    };
                    persons.push(Person {
                        person_id: id,
                        available_from: decode_available_from(
                            &descrip(block, "available_from").unwrap_or_default(),
                            row,
                        )?,
                        name: term,
                        reading: optional_text(&descrip(block, "reading").unwrap_or_default()),
                        aliases: split_list(&descrip(block, "aliases").unwrap_or_default()),
                        terms: split_list(&descrip(block, "terms").unwrap_or_default()),
                        address_rules: rules,
                        voice: PersonVoice {
                            description: {
                                let voice = descrip(block, "voice").unwrap_or_default();
                                if voice.trim().is_empty() {
                                    "导入".into()
                                } else {
                                    voice
                                }
                            },
                            examples,
                        },
                        evidence: decode_evidence(
                            &descrip(block, "evidence").unwrap_or_default(),
                            row,
                        )?,
                        status,
                    });
                }
                "term" => {
                    let allowed = split_list(&descrip(block, "allowed").unwrap_or_default());
                    if term.trim().is_empty() || allowed.is_empty() {
                        return Err(invalid(format!("TBX 第 {row} 条术语缺原文或允许译法")));
                    }
                    terms.push(Term {
                        term_id: id,
                        source: term,
                        category: decode_category(
                            &descrip(block, "category").unwrap_or_default(),
                            row,
                        )?,
                        allowed,
                        note: optional_text(&descrip(block, "note").unwrap_or_default()),
                        scope: decode_scope(&descrip(block, "scope").unwrap_or_default(), row)?,
                        available_from: decode_available_from(
                            &descrip(block, "available_from").unwrap_or_default(),
                            row,
                        )?,
                        evidence: decode_evidence(
                            &descrip(block, "evidence").unwrap_or_default(),
                            row,
                        )?,
                        status,
                    });
                }
                other => return Err(invalid(format!("TBX 第 {row} 条类型未知：{other}"))),
            }
            imported += 1;
        }
        if imported == 0 {
            return Err(invalid("TBX 没有可导入的 termEntry"));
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
        for term in terms {
            material.terms.retain(|t| t.term_id != term.term_id);
            material.terms.push(term);
        }
        for person in persons {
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
