//! 多卷长篇「结构化资料包」交换（JSON）：仅导出／预览／合并本地资料草稿（人物、术语、称谓规则）。
//!
//! 绝不包含原文、译稿、已批准上下文快照、凭据或朝廷事件簿；导入仅写入目标项目的本地资料草稿
//! （`material-draft.json`），绝不自动批准生产上下文或改写译稿。
use super::super::{
    AddressRule, GlossaryEvidence, GlossaryPosition, GlossaryScope, GlossarySpeaker, Person,
    Result, StructuredGlossary, Term, Translations, invalid, sha256_hex,
};
use super::{MaterialReceipt, MaterialSave, check_material_editable};
use crate::text_project::Project;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const MATERIAL_BUNDLE_KIND: &str = "ziyuan-material-bundle";
pub const MATERIAL_BUNDLE_SCHEMA: u32 = 1;
pub const MAX_MATERIAL_BUNDLE_BYTES: usize = 2 * 1024 * 1024;
const MAX_ALLOWED: usize = 16;

/// 纯本地结构化资料包（用于同系列多卷项目间共享人物、术语与称谓规则草稿）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialBundle {
    pub kind: String,
    pub schema_version: u32,
    pub source_title: String,
    pub source_language: String,
    pub target_language: String,
    pub material: StructuredGlossary,
}

/// 资料包导入只读预览（观政可用，不写盘、不取锁）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialBundlePreview {
    pub project: String,
    pub source_title: String,
    pub source_language: String,
    pub target_source_language: String,
    pub fingerprint: String,
    pub incoming_terms: usize,
    pub incoming_persons: usize,
    pub terms_added: usize,
    pub terms_merged: usize,
    pub terms_unchanged: usize,
    pub persons_added: usize,
    pub persons_merged: usize,
    pub persons_unchanged: usize,
    pub reset_positions: usize,
    pub warnings: Vec<String>,
}

/// 资料包确认合并导入回执（仅写入目标项目本地资料草稿，尚未批准生产上下文）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialBundleImportReceipt {
    pub project: String,
    pub receipt: MaterialReceipt,
    pub preview: MaterialBundlePreview,
}

struct PlannedMerge {
    preview: MaterialBundlePreview,
    merged: StructuredGlossary,
    expected_revision: Option<String>,
    bundle_hash: String,
}

fn parse_bundle(bytes: &[u8]) -> Result<MaterialBundle> {
    if bytes.is_empty() {
        return Err(invalid("资料包内容为空"));
    }
    if bytes.len() > MAX_MATERIAL_BUNDLE_BYTES {
        return Err(invalid(format!(
            "资料包超过 {} MiB 上限",
            MAX_MATERIAL_BUNDLE_BYTES / (1024 * 1024)
        )));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("资料包须为 UTF-8 编码的 JSON"))?;
    let trimmed = text.trim_start_matches('\u{feff}');
    let bundle: MaterialBundle =
        serde_json::from_str(trimmed).map_err(|e| invalid(format!("资料包 JSON 解析失败：{e}")))?;
    if bundle.kind != MATERIAL_BUNDLE_KIND {
        return Err(invalid(format!(
            "资料包类型不符：期望 {MATERIAL_BUNDLE_KIND}，收到 {}",
            bundle.kind
        )));
    }
    if bundle.schema_version != MATERIAL_BUNDLE_SCHEMA {
        return Err(invalid(format!(
            "资料包格式版本不受支持：{}（仅支持版本 {MATERIAL_BUNDLE_SCHEMA}）",
            bundle.schema_version
        )));
    }
    if bundle.material.format != 2 {
        return Err(invalid(format!(
            "资料包内资料格式版本须为 2，收到 {}",
            bundle.material.format
        )));
    }
    check_material_editable(&bundle.material).map_err(|e| invalid(e.to_string()))?;
    Ok(bundle)
}

fn project_chapters_and_paragraphs(project: &Project) -> (HashSet<String>, HashSet<String>) {
    let mut chapters = HashSet::new();
    let mut paragraphs = HashSet::new();
    for ch in &project.chapters {
        chapters.insert(ch.id.clone());
        for para in &ch.paragraphs {
            paragraphs.insert(para.id.clone());
        }
    }
    (chapters, paragraphs)
}

fn position_valid(
    pos: &GlossaryPosition,
    chapters: &HashSet<String>,
    paragraphs: &HashSet<String>,
) -> bool {
    if !chapters.contains(&pos.chapter) {
        return false;
    }
    match &pos.paragraph {
        Some(p) => paragraphs.contains(p),
        None => true,
    }
}

fn normalize_scope(
    scope: &GlossaryScope,
    chapters: &HashSet<String>,
    paragraphs: &HashSet<String>,
    reset_positions: &mut usize,
) -> GlossaryScope {
    match scope {
        GlossaryScope::Project => GlossaryScope::Project,
        GlossaryScope::Range { from, to } => {
            if position_valid(from, chapters, paragraphs)
                && position_valid(to, chapters, paragraphs)
            {
                GlossaryScope::Range {
                    from: from.clone(),
                    to: to.clone(),
                }
            } else {
                *reset_positions += 1;
                GlossaryScope::Project
            }
        }
    }
}

fn normalize_available_from(
    pos: &Option<GlossaryPosition>,
    chapters: &HashSet<String>,
    paragraphs: &HashSet<String>,
    reset_positions: &mut usize,
) -> Option<GlossaryPosition> {
    match pos {
        Some(p) if position_valid(p, chapters, paragraphs) => Some(p.clone()),
        Some(_) => {
            *reset_positions += 1;
            None
        }
        None => None,
    }
}

fn normalize_evidence(
    evidence: &[GlossaryEvidence],
    paragraphs: &HashSet<String>,
    reset_positions: &mut usize,
) -> Vec<GlossaryEvidence> {
    let mut kept = Vec::new();
    for item in evidence {
        if paragraphs.contains(&item.paragraph) {
            kept.push(item.clone());
        } else {
            *reset_positions += 1;
        }
    }
    kept
}

fn allocate_id(preferred: &str, prefix: &str, used: &mut HashSet<String>) -> String {
    let base = preferred.trim();
    if !base.is_empty() && used.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut n = 1usize;
    loop {
        let candidate = if base.is_empty() {
            format!("{prefix}-{n}")
        } else {
            format!("{base}-v{n}")
        };
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

fn merge_unique_strings(dst: &mut Vec<String>, incoming: &[String], max_len: usize) -> bool {
    let mut changed = false;
    for item in incoming {
        let trimmed = item.trim();
        if trimmed.is_empty() || dst.len() >= max_len {
            continue;
        }
        if !dst.iter().any(|existing| existing.trim() == trimmed) {
            dst.push(trimmed.to_owned());
            changed = true;
        }
    }
    changed
}

fn plan_merge(translations: &Translations, project_id: &str, bytes: &[u8]) -> Result<PlannedMerge> {
    let project = translations.project(project_id)?;
    let bundle = parse_bundle(bytes)?;
    let existing = translations
        .material_draft(project_id)
        .map_err(|e| invalid(e.to_string()))?;
    let expected_revision = existing.as_ref().map(|d| d.revision.clone());
    let mut merged = existing
        .as_ref()
        .map(|d| d.material.clone())
        .unwrap_or(StructuredGlossary {
            format: 2,
            terms: Vec::new(),
            persons: Vec::new(),
        });
    merged.format = 2;

    let (chapters, paragraphs) = project_chapters_and_paragraphs(&project);
    let mut reset_positions = 0usize;
    let mut warnings = Vec::new();

    if !bundle.source_language.is_empty()
        && bundle.source_language != project.metadata.source_language
    {
        warnings.push(format!(
            "资料包来源语种为 {}，与目标项目语种 {} 不同；请确认是否需要合并。",
            bundle.source_language, project.metadata.source_language
        ));
    }

    // 1) 术语合并与 ID 映射
    let mut used_term_ids: HashSet<String> =
        merged.terms.iter().map(|t| t.term_id.clone()).collect();
    let mut term_id_map: BTreeMap<String, String> = BTreeMap::new();
    let mut terms_added = 0usize;
    let mut terms_merged = 0usize;
    let mut terms_unchanged = 0usize;

    for incoming in &bundle.material.terms {
        let src_key = incoming.source.trim();
        let existing_idx = if !src_key.is_empty() {
            merged.terms.iter().position(|t| t.source.trim() == src_key)
        } else {
            merged
                .terms
                .iter()
                .position(|t| t.term_id == incoming.term_id)
        };
        if let Some(idx) = existing_idx {
            let target = &mut merged.terms[idx];
            term_id_map.insert(incoming.term_id.clone(), target.term_id.clone());
            let mut changed =
                merge_unique_strings(&mut target.allowed, &incoming.allowed, MAX_ALLOWED);
            if target.note.as_deref().is_none_or(|n| n.trim().is_empty())
                && incoming
                    .note
                    .as_deref()
                    .is_some_and(|n| !n.trim().is_empty())
            {
                target.note = incoming.note.clone();
                changed = true;
            }
            if changed {
                terms_merged += 1;
            } else {
                terms_unchanged += 1;
            }
        } else {
            let new_id = allocate_id(&incoming.term_id, "term-bundle", &mut used_term_ids);
            term_id_map.insert(incoming.term_id.clone(), new_id.clone());
            let term = Term {
                term_id: new_id,
                source: incoming.source.clone(),
                category: incoming.category.clone(),
                allowed: incoming.allowed.clone(),
                note: incoming.note.clone(),
                scope: normalize_scope(
                    &incoming.scope,
                    &chapters,
                    &paragraphs,
                    &mut reset_positions,
                ),
                available_from: normalize_available_from(
                    &incoming.available_from,
                    &chapters,
                    &paragraphs,
                    &mut reset_positions,
                ),
                evidence: normalize_evidence(&incoming.evidence, &paragraphs, &mut reset_positions),
                status: incoming.status.clone(),
            };
            merged.terms.push(term);
            terms_added += 1;
        }
    }

    // 2) 人物先建立 ID 映射，保证称谓规则中的 target / speaker person_id 互相引用一致
    let mut used_person_ids: HashSet<String> =
        merged.persons.iter().map(|p| p.person_id.clone()).collect();
    let mut person_id_map: BTreeMap<String, String> = BTreeMap::new();
    let mut person_match: Vec<Option<usize>> = Vec::with_capacity(bundle.material.persons.len());

    for incoming in &bundle.material.persons {
        let name_key = incoming.name.trim();
        let existing_idx = if !name_key.is_empty() {
            merged
                .persons
                .iter()
                .position(|p| p.name.trim() == name_key)
        } else {
            merged
                .persons
                .iter()
                .position(|p| p.person_id == incoming.person_id)
        };
        if let Some(idx) = existing_idx {
            person_id_map.insert(
                incoming.person_id.clone(),
                merged.persons[idx].person_id.clone(),
            );
            person_match.push(Some(idx));
        } else {
            let new_id = allocate_id(&incoming.person_id, "person-bundle", &mut used_person_ids);
            person_id_map.insert(incoming.person_id.clone(), new_id);
            person_match.push(None);
        }
    }

    let remap_person = |id: &str| {
        person_id_map
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.to_owned())
    };
    let remap_term = |id: &str| {
        term_id_map
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.to_owned())
    };
    let remap_rule = |rule: &AddressRule, reset_positions: &mut usize| AddressRule {
        target: remap_person(&rule.target),
        speaker: match &rule.speaker {
            GlossarySpeaker::Person { person_id } => GlossarySpeaker::Person {
                person_id: remap_person(person_id),
            },
            GlossarySpeaker::Narration => GlossarySpeaker::Narration,
            GlossarySpeaker::Unknown => GlossarySpeaker::Unknown,
        },
        scope: normalize_scope(&rule.scope, &chapters, &paragraphs, reset_positions),
        term: rule.term.clone(),
        note: rule.note.clone(),
        evidence: normalize_evidence(&rule.evidence, &paragraphs, reset_positions),
    };

    let mut persons_added = 0usize;
    let mut persons_merged = 0usize;
    let mut persons_unchanged = 0usize;

    for (incoming, matched) in bundle.material.persons.iter().zip(person_match) {
        let remapped_terms: Vec<String> = incoming.terms.iter().map(|t| remap_term(t)).collect();
        let remapped_rules: Vec<AddressRule> = incoming
            .address_rules
            .iter()
            .map(|r| remap_rule(r, &mut reset_positions))
            .collect();

        if let Some(idx) = matched {
            let target = &mut merged.persons[idx];
            let mut changed = merge_unique_strings(&mut target.aliases, &incoming.aliases, 64);
            changed |= merge_unique_strings(&mut target.terms, &remapped_terms, 64);
            if target
                .reading
                .as_deref()
                .is_none_or(|r| r.trim().is_empty())
                && incoming
                    .reading
                    .as_deref()
                    .is_some_and(|r| !r.trim().is_empty())
            {
                target.reading = incoming.reading.clone();
                changed = true;
            }
            if target.voice.description.trim().is_empty()
                && !incoming.voice.description.trim().is_empty()
            {
                target.voice.description = incoming.voice.description.clone();
                changed = true;
            }
            if target.voice.examples.is_none() && incoming.voice.examples.is_some() {
                target.voice.examples = incoming.voice.examples.clone();
                changed = true;
            }
            for rule in remapped_rules {
                let duplicate = target.address_rules.iter().any(|r| {
                    r.target == rule.target && r.speaker == rule.speaker && r.term == rule.term
                });
                if !duplicate && target.address_rules.len() < 64 {
                    target.address_rules.push(rule);
                    changed = true;
                }
            }
            if changed {
                persons_merged += 1;
            } else {
                persons_unchanged += 1;
            }
        } else {
            let new_id = person_id_map
                .get(&incoming.person_id)
                .cloned()
                .unwrap_or_else(|| incoming.person_id.clone());
            let person = Person {
                person_id: new_id,
                available_from: normalize_available_from(
                    &incoming.available_from,
                    &chapters,
                    &paragraphs,
                    &mut reset_positions,
                ),
                name: incoming.name.clone(),
                reading: incoming.reading.clone(),
                aliases: incoming.aliases.clone(),
                terms: remapped_terms,
                address_rules: remapped_rules,
                voice: incoming.voice.clone(),
                evidence: normalize_evidence(&incoming.evidence, &paragraphs, &mut reset_positions),
                status: incoming.status.clone(),
            };
            merged.persons.push(person);
            persons_added += 1;
        }
    }

    check_material_editable(&merged).map_err(|e| invalid(e.to_string()))?;

    if reset_positions > 0 {
        warnings.push(format!(
            "有 {reset_positions} 处来自他卷的章段范围、可用起点或原段词证在目标项目中不存在，导入时将自动重置为全书范围或略去原段词证。"
        ));
    }
    if bundle.material.terms.is_empty() && bundle.material.persons.is_empty() {
        warnings.push("资料包不含任何术语或人物条目。".into());
    }

    let bundle_hash = sha256_hex(bytes);
    let fingerprint = sha256_hex(
        format!(
            "{project_id}\n{}\n{bundle_hash}",
            expected_revision.as_deref().unwrap_or("")
        )
        .as_bytes(),
    );

    let preview = MaterialBundlePreview {
        project: project_id.to_owned(),
        source_title: bundle.source_title,
        source_language: bundle.source_language,
        target_source_language: project.metadata.source_language,
        fingerprint,
        incoming_terms: bundle.material.terms.len(),
        incoming_persons: bundle.material.persons.len(),
        terms_added,
        terms_merged,
        terms_unchanged,
        persons_added,
        persons_merged,
        persons_unchanged,
        reset_positions,
        warnings,
    };

    Ok(PlannedMerge {
        preview,
        merged,
        expected_revision,
        bundle_hash,
    })
}

impl Translations {
    /// 只读导出当前项目的本地结构化资料草稿为跨卷资料包（不含译稿与事件簿）。
    pub fn export_material_bundle(&self, project: &str) -> Result<MaterialBundle> {
        let info = self.project(project)?;
        let draft = self
            .material_draft(project)
            .map_err(|e| invalid(e.to_string()))?;
        let material = draft.map(|d| d.material).unwrap_or(StructuredGlossary {
            format: 2,
            terms: Vec::new(),
            persons: Vec::new(),
        });
        Ok(MaterialBundle {
            kind: MATERIAL_BUNDLE_KIND.into(),
            schema_version: MATERIAL_BUNDLE_SCHEMA,
            source_title: info.metadata.title,
            source_language: info.metadata.source_language,
            target_language: info.metadata.target_language,
            material,
        })
    }

    /// 只读预览跨卷资料包合并到目标项目本地草稿后的变化与确认指纹（不写盘）。
    pub fn preview_material_bundle(
        &self,
        project: &str,
        bytes: &[u8],
    ) -> Result<MaterialBundlePreview> {
        Ok(plan_merge(self, project, bytes)?.preview)
    }

    /// 核对确认指纹后将跨卷资料包合并写入目标项目本地资料草稿（不自动批准生产上下文）。
    pub fn import_material_bundle(
        &self,
        project: &str,
        bytes: &[u8],
        confirm_fingerprint: &str,
    ) -> Result<MaterialBundleImportReceipt> {
        let planned = plan_merge(self, project, bytes)?;
        let confirm = confirm_fingerprint.trim();
        if confirm.is_empty() || confirm != planned.preview.fingerprint {
            return Err(invalid(
                "资料包确认指纹不匹配或本地草稿已变动，请重新预览后再确认导入",
            ));
        }
        let receipt = self
            .save_material_draft(
                project,
                &MaterialSave {
                    request_id: format!("material-bundle-{}", &planned.bundle_hash[..16]),
                    expected_revision: planned.expected_revision,
                    material: planned.merged,
                },
            )
            .map_err(|e| invalid(e.to_string()))?;
        Ok(MaterialBundleImportReceipt {
            project: project.to_owned(),
            receipt,
            preview: planned.preview,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_project::{NewProject, Provenance, TextProjects};
    use crate::translation::{GlossaryStance, GlossaryStatus, PersonVoice, TermCategory};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_root(tag: &str) -> PathBuf {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("ziyuan-bundle-{tag}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn init_project(root: &PathBuf, title: &str, lang: &str, body: &str) -> String {
        let texts = TextProjects::new(root);
        let project = texts
            .create(NewProject {
                title: title.into(),
                source_language: lang.into(),
                target_language: "zh-CN".into(),
                provenance: Provenance {
                    source: "自测底本".into(),
                    rights: "仅测试".into(),
                    ..Provenance::default()
                },
            })
            .unwrap();
        let src = root.join(format!("{title}.txt"));
        fs::write(&src, body).unwrap();
        texts.import(&project.id, &[src]).unwrap();
        project.id
    }

    #[test]
    fn cross_volume_bundle_remaps_ids_merges_and_resets_foreign_positions() {
        let root = temp_root("cross-vol");
        let vol1 = init_project(&root, "vol1", "ja", "第一段\n\n第二段\n\n第三段\n");
        let vol2 = init_project(&root, "vol2", "ja", "新卷首段\n");
        let tr = Translations::new(&root);

        let v1_material = StructuredGlossary {
            format: 2,
            terms: vec![
                Term {
                    term_id: "t-hero".into(),
                    source: "勇者".into(),
                    category: TermCategory::Title,
                    allowed: vec!["勇者".into(), "英雄".into()],
                    note: Some("第一卷主称号".into()),
                    scope: GlossaryScope::Range {
                        from: GlossaryPosition {
                            chapter: "c0001".into(),
                            paragraph: Some("c0001-p0002".into()),
                        },
                        to: GlossaryPosition {
                            chapter: "c0001".into(),
                            paragraph: Some("c0001-p0003".into()),
                        },
                    },
                    available_from: Some(GlossaryPosition {
                        chapter: "c0001".into(),
                        paragraph: Some("c0001-p0002".into()),
                    }),
                    evidence: vec![GlossaryEvidence {
                        paragraph: "c0001-p0003".into(),
                        quote: "第三段".into(),
                        explanation: "卷一出处".into(),
                        stance: GlossaryStance::ProjectFact,
                        status: GlossaryStatus::Confirmed,
                    }],
                    status: GlossaryStatus::Confirmed,
                },
                Term {
                    term_id: "t-guild".into(),
                    source: "ギルド".into(),
                    category: TermCategory::Organization,
                    allowed: vec!["公会".into()],
                    note: None,
                    scope: GlossaryScope::Project,
                    available_from: None,
                    evidence: vec![],
                    status: GlossaryStatus::Confirmed,
                },
            ],
            persons: vec![
                Person {
                    person_id: "p-alice".into(),
                    available_from: None,
                    name: "爱丽丝".into(),
                    reading: Some("アリス".into()),
                    aliases: vec!["小爱".into()],
                    terms: vec!["t-hero".into()],
                    address_rules: vec![AddressRule {
                        target: "p-bob".into(),
                        speaker: GlossarySpeaker::Person {
                            person_id: "p-alice".into(),
                        },
                        scope: GlossaryScope::Project,
                        term: "鲍勃阁下".into(),
                        note: None,
                        evidence: vec![],
                    }],
                    voice: PersonVoice {
                        description: "礼貌沉稳".into(),
                        examples: None,
                    },
                    evidence: vec![],
                    status: GlossaryStatus::Confirmed,
                },
                Person {
                    person_id: "p-bob".into(),
                    available_from: None,
                    name: "鲍勃".into(),
                    reading: None,
                    aliases: vec![],
                    terms: vec![],
                    address_rules: vec![],
                    voice: PersonVoice {
                        description: "豪爽".into(),
                        examples: None,
                    },
                    evidence: vec![],
                    status: GlossaryStatus::Tentative,
                },
            ],
        };
        tr.save_material_draft(
            &vol1,
            &MaterialSave {
                request_id: "seed-v1".into(),
                expected_revision: None,
                material: v1_material,
            },
        )
        .unwrap();

        // 目标卷二已有同名术语「勇者」但不同 ID 与译法，用于检验同源合并与引用重映射。
        tr.save_material_draft(
            &vol2,
            &MaterialSave {
                request_id: "seed-v2".into(),
                expected_revision: None,
                material: StructuredGlossary {
                    format: 2,
                    terms: vec![Term {
                        term_id: "t-existing-hero".into(),
                        source: "勇者".into(),
                        category: TermCategory::Title,
                        allowed: vec!["勇者".into()],
                        note: None,
                        scope: GlossaryScope::Project,
                        available_from: None,
                        evidence: vec![],
                        status: GlossaryStatus::Tentative,
                    }],
                    persons: vec![],
                },
            },
        )
        .unwrap();

        let bundle = tr.export_material_bundle(&vol1).unwrap();
        assert_eq!(bundle.kind, MATERIAL_BUNDLE_KIND);
        assert_eq!(bundle.schema_version, MATERIAL_BUNDLE_SCHEMA);
        let bytes = serde_json::to_vec_pretty(&bundle).unwrap();

        let preview = tr.preview_material_bundle(&vol2, &bytes).unwrap();
        assert_eq!(preview.terms_added, 1);
        assert_eq!(preview.terms_merged, 1);
        assert_eq!(preview.persons_added, 2);
        // vol2 只有 c0001-p0001，不会触发 t-hero（因已同源合并），但若新增含外卷位置也会重置。
        // 核对错误指纹必拒且不改草稿。
        assert!(
            tr.import_material_bundle(&vol2, &bytes, "wrong-fingerprint")
                .is_err()
        );

        let imported = tr
            .import_material_bundle(&vol2, &bytes, &preview.fingerprint)
            .unwrap();
        assert_eq!(imported.preview.terms_added, 1);
        assert_eq!(imported.preview.terms_merged, 1);
        assert_eq!(imported.preview.persons_added, 2);

        let saved = tr.material_draft(&vol2).unwrap().unwrap().material;
        let hero = saved.terms.iter().find(|t| t.source == "勇者").unwrap();
        assert_eq!(hero.term_id, "t-existing-hero");
        assert_eq!(hero.allowed, vec!["勇者", "英雄"]);
        assert_eq!(hero.note.as_deref(), Some("第一卷主称号"));
        let alice = saved.persons.iter().find(|p| p.name == "爱丽丝").unwrap();
        assert_eq!(alice.terms, vec!["t-existing-hero"]);
        assert_eq!(alice.address_rules[0].target, "p-bob");

        // 校验生产上下文未被自动批准或写入。
        assert!(
            !root
                .join("translations")
                .join(&vol2)
                .join("context/glossary.json")
                .exists()
        );

        // 再把含越界位置的卷一包导入全新空卷三，验证自动重置为全书范围与告警。
        let vol3 = init_project(&root, "vol3", "en", "Only one paragraph.\n");
        let p3 = tr.preview_material_bundle(&vol3, &bytes).unwrap();
        assert_eq!(p3.reset_positions, 3);
        assert!(p3.warnings.iter().any(|w| w.contains("语种")));
        assert!(p3.warnings.iter().any(|w| w.contains("重置为全书范围")));
        let r3 = tr
            .import_material_bundle(&vol3, &bytes, &p3.fingerprint)
            .unwrap();
        assert_eq!(r3.preview.terms_added, 2);
        let saved3 = tr.material_draft(&vol3).unwrap().unwrap().material;
        let hero3 = saved3.terms.iter().find(|t| t.source == "勇者").unwrap();
        assert_eq!(hero3.scope, GlossaryScope::Project);
        assert!(hero3.available_from.is_none());
        assert!(hero3.evidence.is_empty());

        let _ = fs::remove_dir_all(root);
    }
}
