use super::*;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use ziyuan_governance::{Court, TaskStatus};
use ziyuan_storage::{EventLog, EventStore, LockScope, Workspace};

impl Translations {
    /// Read a caller-supplied file into a source update. DOCX and EPUB keep their
    /// bytes so the same import parsers can extract paragraphs; nothing is written.
    pub fn source_update_from_bytes(
        chapter: Option<String>,
        name: String,
        bytes: &[u8],
    ) -> Result<SourceUpdate> {
        Self::source_update_from_bytes_for_language(chapter, name, bytes, None)
    }
    pub fn source_update_from_bytes_for_language(
        chapter: Option<String>,
        name: String,
        bytes: &[u8],
        source_language: Option<&str>,
    ) -> Result<SourceUpdate> {
        if name.len() > 255 || name.chars().any(|c| c.is_control() || "/\\:".contains(c)) {
            return Err(invalid("原文文件名须为不含路径的普通文件名"));
        }
        let ext = name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "txt" | "md" | "markdown" => {
                if bytes.len() > 8 * 1024 * 1024 {
                    return Err(invalid("原文正文超过 8 MiB"));
                }
                let (decoded, _) =
                    crate::text_project::decode_text_bytes_for_language(bytes, source_language)
                        .map_err(|msg| invalid(format!("原文更新{msg}")))?;
                if decoded.len() > 8 * 1024 * 1024 {
                    return Err(invalid("原文正文超过 8 MiB"));
                }
                Ok(SourceUpdate {
                    chapter,
                    name,
                    text: decoded.into_owned(),
                    package_base64: None,
                })
            }
            "docx" | "epub" => {
                if bytes.len() > 16 * 1024 * 1024 {
                    return Err(invalid("原件超过 16 MiB"));
                }
                Ok(SourceUpdate {
                    chapter,
                    name,
                    text: String::new(),
                    package_base64: Some(b64_encode(bytes)),
                })
            }
            _ => Err(invalid("原文更新仅接受 TXT、Markdown、DOCX 或 EPUB")),
        }
    }
    pub fn preview_source_update(
        &self,
        id: &str,
        input: &SourceUpdate,
    ) -> Result<SourceUpdatePreview> {
        Ok(self.prepare_source_update(id, input)?.2)
    }
    fn prepare_source_update(
        &self,
        id: &str,
        input: &SourceUpdate,
    ) -> Result<(
        Project,
        Project,
        SourceUpdatePreview,
        Vec<ziyuan_core::CourtEvent>,
    )> {
        let (body, package) = canonical_source(input)?;
        let (old, candidate, mut preview) = self.texts().prepare_update(id, &body)?;
        self.note_package(id, input, &package, &mut preview)?;
        let mut bindings = Vec::new();
        let context = self.store_dir(id)?.join("context");
        if context.exists() {
            for entry in fs::read_dir(context)? {
                let path = entry?.path().join("glossary.json");
                if path.is_file() {
                    let bytes = fs::read(path)?;
                    let glossary = Glossary::parse(&bytes)?;
                    if let Err(error) = glossary.validate_project(&candidate) {
                        preview
                            .blockers
                            .push(format!("旧上下文证据无法保留：{error}"));
                    }
                    bindings.push(sha256_hex(&bytes));
                }
            }
        }
        bindings.sort();
        let history = EventLog::new(self.root())
            .load()
            .map_err(|e| invalid(e.to_string()))?;
        if !history.is_empty() {
            let court = Court::replay(&history).map_err(|e| invalid(e.to_string()))?;
            for task in court.tasks() {
                if task
                    .translation
                    .as_ref()
                    .is_some_and(|l| l.project == id && preview.changed_blocks.contains(&l.block))
                    && matches!(
                        task.status,
                        TaskStatus::Pending | TaskStatus::Assigned { .. }
                    )
                {
                    preview.blockers.push(format!(
                        "诏令 #{} 尚未完成，请先执行、准奏或撤销",
                        task.edict.id.0
                    ));
                }
            }
        }
        let package_sha = package.as_ref().map(|item| sha256_hex(&item.bytes));
        preview.fingerprint = sha256_hex(&serde_json::to_vec(&(
            &preview.fingerprint,
            bindings,
            history
                .iter()
                .map(ziyuan_storage::encode_event_line)
                .collect::<Vec<_>>(),
            package_sha,
        ))?);
        Ok((old, candidate, preview, history))
    }
    pub fn apply_source_update(
        &self,
        id: &str,
        input: &SourceUpdate,
        expected: &str,
    ) -> Result<Project> {
        let workspace = Workspace::open(self.root()).map_err(|e| invalid(e.to_string()))?;
        let _guard = workspace
            .lock(LockScope::Workspace)
            .map_err(|e| invalid(e.to_string()))?;
        workspace
            .ensure_writable()
            .map_err(|e| invalid(e.to_string()))?;
        let (body, package) = canonical_source(input)?;
        let (old, candidate, preview, history) = self.prepare_source_update(id, input)?;
        if preview.fingerprint != expected {
            return Err(invalid("预览后原文或引用材料有变，请重新预览"));
        }
        if !preview.blockers.is_empty() {
            return Err(invalid(preview.blockers.join("；")));
        }
        let mut published = None;
        // 先把新原件写到临时文件。清单发布成功后再改名盖上；清单失败则删掉临时文件，旧原件不动。
        let mut staged = None;
        EventLog::new(self.root())
            .append_if_unchanged_then(&history, &[], || {
                staged = self.stage_saved_package(
                    id,
                    input.chapter.is_some() && old.chapters.len() == 1,
                    &package,
                )?;
                published =
                    Some(
                        self.texts()
                            .publish_update(&old, candidate, &body, &preview.chapter)?,
                    );
                if let Some(swap) = staged.take() {
                    swap.commit()?;
                }
                Ok::<_, TranslationError>(())
            })
            .map_err(|e| invalid(e.to_string()))??;
        published.ok_or_else(|| invalid("原文发布未完成"))
    }
    fn note_package(
        &self,
        project: &str,
        input: &SourceUpdate,
        package: &Option<ExtractedPackage>,
        preview: &mut SourceUpdatePreview,
    ) -> Result<()> {
        let Some(package) = package else {
            return Ok(());
        };
        let saved = self.saved_package(project)?;
        let single = input.chapter.is_some() && self.project(project)?.chapters.len() == 1;
        match saved {
            Some((extension, _)) if extension != package.extension && single => {
                preview.blockers.push(format!(
                    "已有归档原件是 {}，不能改成 {}",
                    extension.to_uppercase(),
                    package.extension.to_uppercase()
                ));
            }
            Some((extension, _)) if extension == package.extension && single => {
                preview.warnings.push(format!(
                    "会换掉已有的 {} 归档原件，旧文件按内容摘要留在原文历史里。已有译稿不会自动改。",
                    extension.to_uppercase()
                ));
            }
            Some(_) => {
                preview.warnings.push("已有原件保留，这次只改正文。".into());
            }
            None => {
                preview.warnings.push(
                    "项目里没有可替换的同格式归档原件，这次只改正文，不会新建 DOCX 或 EPUB 原件。"
                        .into(),
                );
            }
        }
        Ok(())
    }
    fn saved_package(&self, project: &str) -> Result<Option<(String, Vec<u8>)>> {
        let dir = self
            .root()
            .join(".ziyuan/text-projects")
            .join(project)
            .join("source-docs");
        let docx = super::read_plain_opt(&dir.join("source.docx"))?;
        let epub = super::read_plain_opt(&dir.join("source.epub"))?;
        match (docx, epub) {
            (Some(_), Some(_)) => Err(invalid("归档原件不能同时有 DOCX 和 EPUB")),
            (Some(bytes), None) => Ok(Some(("docx".into(), bytes))),
            (None, Some(bytes)) => Ok(Some(("epub".into(), bytes))),
            (None, None) => Ok(None),
        }
    }
    fn stage_saved_package(
        &self,
        project: &str,
        revision: bool,
        package: &Option<ExtractedPackage>,
    ) -> Result<Option<StagedPackage>> {
        let Some(package) = package else {
            return Ok(None);
        };
        if !revision {
            return Ok(None);
        }
        let Some((extension, previous)) = self.saved_package(project)? else {
            return Ok(None);
        };
        if extension != package.extension {
            return Err(invalid(format!(
                "已有归档原件是 {}，不能改成 {}",
                extension.to_uppercase(),
                package.extension.to_uppercase()
            )));
        }
        let history = self.store_dir(project)?.join("source-history");
        fs::create_dir_all(&history)?;
        let archived = history.join(format!("{}.{extension}", sha256_hex(&previous)));
        if !archived.is_file() {
            super::write_plain(&archived, &previous)?;
        }
        let package_dir = self.store_dir(project)?.join("source-docs");
        let destination = package_dir.join(format!("source.{extension}"));
        let temporary =
            write_new_temp(&package_dir, &format!("source.{extension}"), &package.bytes)?;
        Ok(Some(StagedPackage {
            temporary,
            destination,
            committed: false,
        }))
    }
}

/// 新原件先落在临时文件上。清单发布成功后才改名覆盖；未提交时丢弃临时文件。
struct StagedPackage {
    temporary: PathBuf,
    destination: PathBuf,
    committed: bool,
}

impl StagedPackage {
    fn commit(mut self) -> Result<()> {
        fs::rename(&self.temporary, &self.destination)
            .map_err(|error| invalid(error.to_string()))?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for StagedPackage {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.temporary);
        }
    }
}

fn write_new_temp(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let path = dir.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| invalid(error.to_string()))?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = written {
        let _ = fs::remove_file(&path);
        return Err(error.into());
    }
    Ok(path)
}

struct ExtractedPackage {
    extension: String,
    bytes: Vec<u8>,
}

fn canonical_source(input: &SourceUpdate) -> Result<(SourceUpdate, Option<ExtractedPackage>)> {
    let ext = input
        .name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "txt" | "md" | "markdown" => {
            if input.package_base64.is_some() {
                return Err(invalid("TXT／Markdown 不接受原件字节"));
            }
            Ok((
                SourceUpdate {
                    package_base64: None,
                    ..input.clone()
                },
                None,
            ))
        }
        "docx" | "epub" => {
            if !input.text.is_empty() {
                return Err(invalid("DOCX／EPUB 只接受原件字节，不接受已解码文本"));
            }
            let encoded = input
                .package_base64
                .as_deref()
                .ok_or_else(|| invalid("请提供 DOCX 或 EPUB 原件"))?;
            let bytes = b64_decode(encoded)?;
            if bytes.len() > 16 * 1024 * 1024 {
                return Err(invalid("原件超过 16 MiB"));
            }
            let text = if ext == "docx" {
                super::docx::docx_text(&bytes)?
            } else {
                super::epub::epub_plain_text(&bytes)?.0
            };
            if text.len() > 8 * 1024 * 1024 {
                return Err(invalid("抽出的正文超过 8 MiB"));
            }
            Ok((
                SourceUpdate {
                    chapter: input.chapter.clone(),
                    name: input.name.clone(),
                    text,
                    package_base64: None,
                },
                Some(ExtractedPackage {
                    extension: ext,
                    bytes,
                }),
            ))
        }
        _ => Err(invalid("原文更新仅接受 TXT、Markdown、DOCX 或 EPUB")),
    }
}

fn b64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let value = ((bytes[index] as u32) << 16)
            | ((bytes[index + 1] as u32) << 8)
            | bytes[index + 2] as u32;
        for shift in [18, 12, 6, 0] {
            out.push(TABLE[((value >> shift) & 63) as usize] as char);
        }
        index += 3;
    }
    match bytes.len() - index {
        1 => {
            let value = (bytes[index] as u32) << 16;
            out.push(TABLE[((value >> 18) & 63) as usize] as char);
            out.push(TABLE[((value >> 12) & 63) as usize] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let value = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8);
            out.push(TABLE[((value >> 18) & 63) as usize] as char);
            out.push(TABLE[((value >> 12) & 63) as usize] as char);
            out.push(TABLE[((value >> 6) & 63) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

fn b64_decode(text: &str) -> Result<Vec<u8>> {
    fn value(byte: u8) -> Result<u8> {
        Ok(match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(invalid("原件编码无效")),
        })
    }
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err(invalid("原件编码无效"));
    }
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        let pad = chunk.iter().rev().take_while(|b| **b == b'=').count();
        if pad > 2 {
            return Err(invalid("原件编码无效"));
        }
        let mut accum = 0u32;
        for (index, byte) in chunk.iter().enumerate() {
            let piece = if *byte == b'=' {
                if index < 4 - pad {
                    return Err(invalid("原件编码无效"));
                }
                0
            } else if index >= 4 - pad {
                return Err(invalid("原件编码无效"));
            } else {
                value(*byte)? as u32
            };
            accum = (accum << 6) | piece;
        }
        out.push((accum >> 16) as u8);
        if pad < 2 {
            out.push((accum >> 8) as u8);
        }
        if pad < 1 {
            out.push(accum as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
