use super::*;
use crate::text_project::{NewProject, Provenance, TextProjects};
use std::io::{Cursor, Write};
use ziyuan_storage::EventStore;

fn workspace() -> (std::path::PathBuf, String) {
    let root = std::env::temp_dir().join(format!(
        "ziyuan-source-fmt-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let project = TextProjects::new(&root)
        .create(NewProject {
            title: "格式".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Provenance::default(),
        })
        .unwrap();
    (root, project.id)
}

fn zip_bytes(files: &[(&str, &str)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    let mut archive = zip::ZipWriter::new(&mut cursor);
    let options = zip::write::SimpleFileOptions::default();
    for (name, body) in files {
        archive.start_file(*name, options).unwrap();
        archive.write_all(body.as_bytes()).unwrap();
    }
    archive.finish().unwrap();
    cursor.into_inner()
}

#[test]
fn base64_round_trip_keeps_binary_bytes() {
    let bytes = [0u8, 1, 2, 250, 255];
    assert_eq!(b64_decode(&b64_encode(&bytes)).unwrap(), bytes);
}

#[test]
fn markdown_docx_and_epub_updates_keep_paragraph_identity() {
    let (root, id) = workspace();
    let texts = TextProjects::new(&root);
    let input = [crate::text_project::ImportSource::Text {
        name: "chapter.md".into(),
        text: "朝、窓を開けた。\n\n雨はもう上がっていた。\n".into(),
    }];
    let options = crate::text_project::ImportOptions::default();
    let preview = texts.preview_import(&id, &input, &options).unwrap();
    texts
        .import_prepared(&id, &input, &options, &preview.fingerprint)
        .unwrap();
    let service = Translations::new(&root);
    let block = service.project(&id).unwrap().chapters[0].blocks[0]
        .block_id
        .clone();
    std::fs::create_dir_all(service.block_dir(&id, &block)).unwrap();
    std::fs::write(service.block_dir(&id, &block).join("zh.json"), b"kept").unwrap();

    let revised = Translations::source_update_from_bytes(
        Some("c0001".into()),
        "chapter.md".into(),
        "朝、海を見た。\n\n雨はもう上がっていた。\n".as_bytes(),
    )
    .unwrap();
    let preview = service.preview_source_update(&id, &revised).unwrap();
    assert!(preview.blockers.is_empty(), "{:?}", preview.blockers);
    service
        .apply_source_update(&id, &revised, &preview.fingerprint)
        .unwrap();
    assert_eq!(
        std::fs::read(service.block_dir(&id, &block).join("zh.json")).unwrap(),
        b"kept"
    );
    assert!(
        service.project(&id).unwrap().chapters[0].paragraphs[0]
            .text
            .contains("海")
    );

    let split = Translations::source_update_from_bytes(
        Some("c0001".into()),
        "chapter.md".into(),
        "一段だけ。\n".as_bytes(),
    )
    .unwrap();
    let preview = service.preview_source_update(&id, &split).unwrap();
    assert!(
        preview
            .blockers
            .iter()
            .any(|item| item.contains("段数或分块归属"))
    );
    assert!(
        service
            .apply_source_update(&id, &split, &preview.fingerprint)
            .is_err()
    );

    let rejected = Translations::source_update_from_bytes(
        None,
        "extra.docx".into(),
        &zip_bytes(&[(
            "word/document.xml",
            r#"<w:document><w:body><w:p><w:r><w:t>追加の段。</w:t></w:r></w:p></w:body></w:document>"#,
        )]),
    )
    .unwrap();
    let error = service.preview_source_update(&id, &rejected).unwrap_err();
    assert!(error.to_string().contains("不能用 DOCX"), "{error}");

    let (plain_root, plain_id) = workspace();
    let source = plain_root.join("plain.txt");
    std::fs::write(&source, "朝だ。\n\n雨だ。\n").unwrap();
    TextProjects::new(&plain_root)
        .import(&plain_id, &[source])
        .unwrap();
    let plain = Translations::new(&plain_root);
    let docx = zip_bytes(&[(
        "word/document.xml",
        r#"<w:document><w:body><w:p><w:r><w:t>海だ。</w:t></w:r></w:p><w:p><w:r><w:t>雨だ。</w:t></w:r></w:p></w:body></w:document>"#,
    )]);
    let revise_docx =
        Translations::source_update_from_bytes(Some("c0001".into()), "book.docx".into(), &docx)
            .unwrap();
    let preview = plain
        .preview_source_update(&plain_id, &revise_docx)
        .unwrap();
    assert!(preview.blockers.is_empty(), "{:?}", preview.blockers);
    plain
        .apply_source_update(&plain_id, &revise_docx, &preview.fingerprint)
        .unwrap();
    assert!(
        plain.project(&plain_id).unwrap().chapters[0].paragraphs[0]
            .text
            .contains("海")
    );
    assert!(
        !plain_root
            .join(".ziyuan/text-projects")
            .join(&plain_id)
            .join("source-docs/source.docx")
            .is_file(),
        "纯文本项目没有归档原件，修订不得新建"
    );
    assert!(
        preview
            .warnings
            .iter()
            .any(|item| item.contains("不会新建"))
    );

    let epub = zip_bytes(&[
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#,
        ),
        (
            "content.opf",
            r#"<package><manifest><item id="c" href="chap.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/></spine></package>"#,
        ),
        (
            "chap.xhtml",
            r#"<html><body><p>EPUBの段。</p></body></html>"#,
        ),
    ]);
    let epub_update =
        Translations::source_update_from_bytes(None, "extra.epub".into(), &epub).unwrap();
    let preview = plain
        .preview_source_update(&plain_id, &epub_update)
        .unwrap();
    assert!(preview.blockers.is_empty(), "{:?}", preview.blockers);
    assert!(
        preview
            .warnings
            .iter()
            .any(|item| item.contains("归档原件"))
    );
    plain
        .apply_source_update(&plain_id, &epub_update, &preview.fingerprint)
        .unwrap();
    assert!(
        plain.project(&plain_id).unwrap().chapters[1].paragraphs[0]
            .text
            .contains("EPUB")
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(plain_root);
}

fn docx_with(paragraphs: &[&str], extra: Option<(&str, &str)>) -> Vec<u8> {
    let body: String = paragraphs
        .iter()
        .map(|text| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>"))
        .collect();
    let xml = format!("<w:document><w:body>{body}</w:body></w:document>");
    let mut files = vec![("word/document.xml".to_owned(), xml)];
    if let Some((name, text)) = extra {
        files.push((name.to_owned(), text.to_owned()));
    }
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    zip_bytes(&refs)
}

#[test]
fn swapping_paragraphs_in_one_block_is_rejected() {
    let (root, id) = workspace();
    let source = root.join("chapter.txt");
    std::fs::write(&source, "朝だ。\n\n雨だ。\n").unwrap();
    TextProjects::new(&root).import(&id, &[source]).unwrap();
    let service = Translations::new(&root);
    let block = service.project(&id).unwrap().chapters[0].blocks[0]
        .block_id
        .clone();
    let zh = service.block_dir(&id, &block).join("zh.json");
    std::fs::create_dir_all(zh.parent().unwrap()).unwrap();
    std::fs::write(&zh, b"kept-bytes").unwrap();
    let swapped = Translations::source_update_from_bytes(
        Some("c0001".into()),
        "chapter.txt".into(),
        "雨だ。\n\n朝だ。\n".as_bytes(),
    )
    .unwrap();
    let preview = service.preview_source_update(&id, &swapped).unwrap();
    assert!(
        preview
            .blockers
            .iter()
            .any(|item| item.contains("段落顺序")),
        "{:?}",
        preview.blockers
    );
    assert!(
        service
            .apply_source_update(&id, &swapped, &preview.fingerprint)
            .is_err()
    );
    assert_eq!(std::fs::read(&zh).unwrap(), b"kept-bytes");
    let project = service.project(&id).unwrap();
    assert!(project.chapters[0].paragraphs[0].text.contains("朝"));
    assert!(project.chapters[0].paragraphs[1].text.contains("雨"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn docx_and_epub_cannot_replace_each_other_and_bytes_change_the_fingerprint() {
    let (root, id) = workspace();
    let service = Translations::new(&root);
    let original = docx_with(&["朝だ。", "雨だ。"], None);
    let path = root.join("book.docx");
    std::fs::write(&path, &original).unwrap();
    service.import_docx(&id, &path).unwrap();
    let saved = root
        .join(".ziyuan/text-projects")
        .join(&id)
        .join("source-docs/source.docx");
    assert_eq!(std::fs::read(&saved).unwrap(), original);

    let epub = zip_bytes(&[
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#,
        ),
        (
            "content.opf",
            r#"<package><manifest><item id="c" href="chap.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/></spine></package>"#,
        ),
        (
            "chap.xhtml",
            "<html><body><p>海だ。</p><p>雪だ。</p></body></html>",
        ),
    ]);
    let epub_update =
        Translations::source_update_from_bytes(Some("c0001".into()), "book.epub".into(), &epub)
            .unwrap();
    let preview = service.preview_source_update(&id, &epub_update).unwrap();
    assert!(
        preview
            .blockers
            .iter()
            .any(|item| item.contains("不能改成")),
        "{:?}",
        preview.blockers
    );
    assert!(
        service
            .apply_source_update(&id, &epub_update, &preview.fingerprint)
            .is_err()
    );
    assert_eq!(std::fs::read(&saved).unwrap(), original);
    assert!(!saved.with_file_name("source.epub").is_file());

    let same_text = docx_with(
        &["朝だ。", "雨だ。"],
        Some(("extra.txt", "different-bytes")),
    );
    let same = Translations::source_update_from_bytes(
        Some("c0001".into()),
        "book.docx".into(),
        &same_text,
    )
    .unwrap();
    let again =
        Translations::source_update_from_bytes(Some("c0001".into()), "book.docx".into(), &original)
            .unwrap();
    let left = service.preview_source_update(&id, &same).unwrap();
    let right = service.preview_source_update(&id, &again).unwrap();
    assert_ne!(left.fingerprint, right.fingerprint);
    assert!(left.blockers.is_empty(), "{:?}", left.blockers);

    let revised = docx_with(&["海だ。", "雪だ。"], None);
    let update =
        Translations::source_update_from_bytes(Some("c0001".into()), "book.docx".into(), &revised)
            .unwrap();
    let preview = service.preview_source_update(&id, &update).unwrap();
    assert!(preview.blockers.is_empty(), "{:?}", preview.blockers);
    service
        .apply_source_update(&id, &update, &preview.fingerprint)
        .unwrap();
    assert_eq!(std::fs::read(&saved).unwrap(), revised);
    let archived = root
        .join(".ziyuan/text-projects")
        .join(&id)
        .join("source-history")
        .join(format!("{}.docx", sha256_hex(&original)));
    assert_eq!(std::fs::read(archived).unwrap(), original);

    let history = root
        .join(".ziyuan/text-projects")
        .join(&id)
        .join("source-history");
    let current = std::fs::read(&saved).unwrap();
    std::fs::create_dir(history.join(format!("{}.docx", sha256_hex(&current)))).unwrap();
    let blocked = docx_with(&["夜だ。", "雪だ。"], None);
    let blocked_update =
        Translations::source_update_from_bytes(Some("c0001".into()), "book.docx".into(), &blocked)
            .unwrap();
    let preview = service.preview_source_update(&id, &blocked_update).unwrap();
    assert!(
        service
            .apply_source_update(&id, &blocked_update, &preview.fingerprint)
            .is_err()
    );
    assert_eq!(std::fs::read(&saved).unwrap(), current);
    assert!(
        service.project(&id).unwrap().chapters[0].paragraphs[0]
            .text
            .contains("海")
    );
    let temps: Vec<_> = std::fs::read_dir(saved.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp"))
        .collect();
    assert!(temps.is_empty(), "{temps:?}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn existing_package_on_a_multi_chapter_project_is_kept() {
    let (root, id) = workspace();
    let service = Translations::new(&root);
    let original = docx_with(&["朝だ。", "雨だ。"], None);
    let path = root.join("book.docx");
    std::fs::write(&path, &original).unwrap();
    service.import_docx(&id, &path).unwrap();
    let saved = root
        .join(".ziyuan/text-projects")
        .join(&id)
        .join("source-docs/source.docx");
    let append = Translations::source_update_from_bytes(
        None,
        "next.docx".into(),
        &docx_with(&["次の章。"], None),
    )
    .unwrap();
    let preview = service.preview_source_update(&id, &append).unwrap();
    assert!(
        preview
            .warnings
            .iter()
            .any(|item| item == "已有原件保留，这次只改正文。"),
        "{:?}",
        preview.warnings
    );
    assert!(
        preview
            .warnings
            .iter()
            .all(|item| !item.contains("没有可替换"))
    );
    service
        .apply_source_update(&id, &append, &preview.fingerprint)
        .unwrap();
    assert_eq!(std::fs::read(&saved).unwrap(), original);
    let revise = Translations::source_update_from_bytes(
        Some("c0001".into()),
        "book.docx".into(),
        &docx_with(&["海だ。", "雪だ。"], None),
    )
    .unwrap();
    let preview = service.preview_source_update(&id, &revise).unwrap();
    assert!(
        preview
            .warnings
            .iter()
            .any(|item| item == "已有原件保留，这次只改正文。"),
        "{:?}",
        preview.warnings
    );
    service
        .apply_source_update(&id, &revise, &preview.fingerprint)
        .unwrap();
    assert_eq!(std::fs::read(&saved).unwrap(), original);
    assert!(
        service.project(&id).unwrap().chapters[0].paragraphs[0]
            .text
            .contains("海")
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn manifest_failure_after_staging_keeps_the_old_package() {
    let (root, id) = workspace();
    let service = Translations::new(&root);
    let original = docx_with(&["朝だ。", "雨だ。"], None);
    let path = root.join("book.docx");
    std::fs::write(&path, &original).unwrap();
    service.import_docx(&id, &path).unwrap();
    let saved = root
        .join(".ziyuan/text-projects")
        .join(&id)
        .join("source-docs/source.docx");
    let project_file = root
        .join(".ziyuan/text-projects")
        .join(&id)
        .join("project.json");
    let before = std::fs::read(&project_file).unwrap();
    let revise = Translations::source_update_from_bytes(
        Some("c0001".into()),
        "book.docx".into(),
        &docx_with(&["这是一段明显更长的修订，用来撑大清单。", "雪だ。"], None),
    )
    .unwrap();
    let preview = service.preview_source_update(&id, &revise).unwrap();
    assert!(preview.blockers.is_empty(), "{:?}", preview.blockers);
    ziyuan_storage::fail_next_replace_for_test();
    assert!(
        service
            .apply_source_update(&id, &revise, &preview.fingerprint)
            .is_err()
    );
    assert_eq!(std::fs::read(&saved).unwrap(), original);
    assert_eq!(std::fs::read(&project_file).unwrap(), before);
    let temps: Vec<_> = std::fs::read_dir(saved.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp"))
        .collect();
    assert!(temps.is_empty(), "{temps:?}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn pending_and_assigned_model_tasks_block_changed_blocks() {
    for assigned in [false, true] {
        let (root, id) = workspace();
        crate::Session::found(ziyuan_storage::EventLog::new(&root)).unwrap();
        let source = root.join("chapter.txt");
        std::fs::write(&source, "朝だ。\n\n雨だ。\n").unwrap();
        TextProjects::new(&root).import(&id, &[source]).unwrap();
        let mut session = crate::Session::open(ziyuan_storage::EventLog::new(&root)).unwrap();
        let edict = session
            .issue_translation(&root, &id, "c0001-b0001")
            .unwrap();
        if assigned {
            let worker = session.court().route(&edict).unwrap().worker;
            ziyuan_storage::EventLog::new(&root)
                .append(
                    session.event_count(),
                    &[ziyuan_core::CourtEvent::TaskAssigned {
                        task: edict.id,
                        worker,
                        model: None,
                    }],
                )
                .unwrap();
        }
        let service = Translations::new(&root);
        let update = Translations::source_update_from_bytes(
            Some("c0001".into()),
            "chapter.txt".into(),
            "海だ。\n\n雨だ。\n".as_bytes(),
        )
        .unwrap();
        let preview = service.preview_source_update(&id, &update).unwrap();
        assert!(
            preview
                .blockers
                .iter()
                .any(|item| item.contains("尚未完成")),
            "assigned={assigned} {:?}",
            preview.blockers
        );
        assert!(
            service
                .apply_source_update(&id, &update, &preview.fingerprint)
                .is_err()
        );
        assert!(
            service.project(&id).unwrap().chapters[0].paragraphs[0]
                .text
                .contains("朝")
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn zip_rejects_too_many_entries_and_oversized_decompression() {
    let mut files = Vec::new();
    for index in 0..4097 {
        files.push((format!("f{index}"), String::new()));
    }
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let crowded = zip_bytes(&refs);
    let error = super::packages::read_zip_text(&crowded, "f0").unwrap_err();
    assert!(error.to_string().contains("文件过多"), "{error}");
    let epub_error = super::epub::epub_plain_text(&crowded).unwrap_err();
    assert!(epub_error.to_string().contains("文件过多"), "{epub_error}");

    let mut cursor = Cursor::new(Vec::new());
    let mut archive = zip::ZipWriter::new(&mut cursor);
    archive
        .start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    let chunk = vec![b'a'; 1024 * 1024];
    for _ in 0..33 {
        archive.write_all(&chunk).unwrap();
    }
    archive.finish().unwrap();
    let error =
        super::packages::read_zip_text(&cursor.into_inner(), "word/document.xml").unwrap_err();
    assert!(error.to_string().contains("超过 32 MiB"), "{error}");
}
