use super::qa::{
    detect_ellipsis_dash_style, detect_punctuation_mismatch, detect_quote_nesting,
    detect_source_script_leak, format_number_mismatch,
};

#[test]
fn formats_number_mismatch_without_debug_quotes() {
    assert_eq!(
        format_number_mismatch("1904", ""),
        "数字不一致：原文含 1904，译文含 无。"
    );
    assert_eq!(
        format_number_mismatch("1904", "1905"),
        "数字不一致：原文含 1904，译文含 1905。"
    );
}

#[test]
fn detects_source_script_leaks_per_language_and_respects_glossary() {
    assert!(
        detect_source_script_leak("ja", "雨の夜でした。", "那是一个雨の夜。", &[])
            .unwrap()
            .contains("の")
    );
    assert!(
        detect_source_script_leak("ja", "アルカディアへ", "前往アルカディア。", &[])
            .unwrap()
            .contains("アルカディア")
    );
    assert!(
        detect_source_script_leak(
            "ja",
            "アルカディアへ",
            "前往アルカディア。",
            &["アルカディア".into()]
        )
        .is_none()
    );
    // Standalone middle dot used in Chinese transliterated names must not trigger.
    assert!(detect_source_script_leak("ja", "テスト", "亚瑟・潘德拉贡", &[]).is_none());

    assert!(
        detect_source_script_leak("ko", "안녕하세요", "你好 안녕하세요", &[])
            .unwrap()
            .contains("안녕하세요")
    );
    assert!(detect_source_script_leak("ko", "안녕하세요", "你好。", &[]).is_none());

    assert!(
        detect_source_script_leak("fr", "Un été à Paris", "巴黎的一个 été。", &[])
            .unwrap()
            .contains("été")
    );
    assert!(detect_source_script_leak("fr", "Un été à Paris", "巴黎的夏天。", &[]).is_none());
    assert!(
        detect_source_script_leak("fr", "Le café de Flore", "在 café 小坐。", &["café".into()])
            .is_none()
    );

    assert!(
        detect_source_script_leak("de", "Über die Straße", "穿过那条 Straße。", &[])
            .unwrap()
            .contains("Straße")
    );
    assert!(detect_source_script_leak("de", "Über die Straße", "穿过街道。", &[]).is_none());

    assert!(
        detect_source_script_leak("ru", "Привет, мир", "你好 Привет。", &[])
            .unwrap()
            .contains("Привет")
    );
    assert!(detect_source_script_leak("ru", "Привет, мир", "你好，世界。", &[]).is_none());

    assert!(
        detect_source_script_leak("es", "El mañana llega", "明天 mañana 到来。", &[])
            .unwrap()
            .contains("mañana")
    );
    assert!(detect_source_script_leak("es", "El mañana llega", "明天到来。", &[]).is_none());

    assert!(
        detect_source_script_leak("it", "La città antica", "古老的 città。", &[])
            .unwrap()
            .contains("città")
    );
    assert!(detect_source_script_leak("it", "La città antica", "古城。", &[]).is_none());
}

#[test]
fn detects_punctuation_mismatches_without_false_positives() {
    assert!(detect_punctuation_mismatch("「今天天气真好。」（记于长安）").is_none());
    assert!(detect_punctuation_mismatch("详见 https://example.com/a?x=1:2 与 12:30。").is_none());
    let unclosed = detect_punctuation_mismatch("「今天天气真好。").unwrap();
    assert!(unclosed.contains("「」未配对"), "{unclosed}");
    let half = detect_punctuation_mismatch("真的吗?太好了!").unwrap();
    assert!(half.contains("?") && half.contains("!"), "{half}");
    let both = detect_punctuation_mismatch("《长安记，你好,世界").unwrap();
    assert!(both.contains("《》未配对") && both.contains(","), "{both}");
}

#[test]
fn detects_chinese_ellipsis_dash_style_and_quote_nesting_cleanly() {
    assert!(detect_ellipsis_dash_style("夜色渐深……他停下脚步——远处传来钟声。").is_none());
    assert!(detect_ellipsis_dash_style("参见 https://example.com/a...b--c 即可。").is_none());
    assert!(detect_ellipsis_dash_style("可执行 --flag 开关。").is_none());
    assert!(detect_ellipsis_dash_style("... --").is_none());
    let ell = detect_ellipsis_dash_style("他低声说道...算了。").unwrap();
    assert!(ell.contains("..."), "{ell}");
    let dash = detect_ellipsis_dash_style("那个人--正是故友。").unwrap();
    assert!(dash.contains("--"), "{dash}");

    assert!(detect_quote_nesting("他说：“她说‘快走’。”").is_none());
    assert!(detect_quote_nesting("「他说『快走』。」").is_none());
    // Unbalanced quotes belong to punctuation_mismatch, not quote_nesting.
    assert!(detect_quote_nesting("「外层「内层」").is_none());
    let n1 = detect_quote_nesting("他说：“她说“快走”。”").unwrap();
    assert!(n1.contains("“”") && n1.contains("‘’"), "{n1}");
    let n2 = detect_quote_nesting("「他说「快走」。」").unwrap();
    assert!(n2.contains("「」") && n2.contains("『』"), "{n2}");
}

#[test]
fn project_qa_report_summarizes_translated_untranslated_and_issues() {
    let dir = std::env::temp_dir().join(format!(
        "ziyuan-project-qa-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let tp = crate::text_project::TextProjects::new(&dir);
    let meta = tp
        .create(crate::text_project::NewProject {
            title: "整书质检示例".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: crate::text_project::Provenance {
                source: "local".into(),
                rights: "owned".into(),
                author: String::new(),
                version: String::new(),
                date: String::new(),
                scope: String::new(),
            },
        })
        .unwrap();
    let ch1 = dir.join("ch1.txt");
    let ch2 = dir.join("ch2.txt");
    let ch3 = dir.join("ch3.txt");
    std::fs::write(
        &ch1,
        "雨の夜だった。

静かな朝。",
    )
    .unwrap();
    std::fs::write(&ch2, "風の音。").unwrap();
    std::fs::write(&ch3, "月の光。").unwrap();
    let project = tp.import(&meta.id, &[ch1, ch2, ch3]).unwrap();
    let b1 = &project.chapters[0].blocks[0];
    let b2 = &project.chapters[1].blocks[0];
    let b3 = &project.chapters[2].blocks[0];

    // b1: translated with source script leak + punctuation mismatch
    let b1_dir = dir.join(super::super::block_dir_rel(&meta.id, &b1.block_id));
    std::fs::create_dir_all(&b1_dir).unwrap();
    let zh1 = serde_json::json!({
        "schema_version": b1.schema_version,
        "block_id": b1.block_id,
        "paragraphs": [
            { "id": b1.paragraphs[0].id, "text": "那是一个雨の夜?" },
            { "id": b1.paragraphs[1].id, "text": "宁静的清晨。" }
        ]
    });
    std::fs::write(
        dir.join(super::super::output_rel(&meta.id, &b1.block_id)),
        serde_json::to_vec_pretty(&zh1).unwrap(),
    )
    .unwrap();

    // b2: clean translation
    let b2_dir = dir.join(super::super::block_dir_rel(&meta.id, &b2.block_id));
    std::fs::create_dir_all(&b2_dir).unwrap();
    let zh2 = serde_json::json!({
        "schema_version": b2.schema_version,
        "block_id": b2.block_id,
        "paragraphs": [
            { "id": b2.paragraphs[0].id, "text": "风声。" }
        ]
    });
    std::fs::write(
        dir.join(super::super::output_rel(&meta.id, &b2.block_id)),
        serde_json::to_vec_pretty(&zh2).unwrap(),
    )
    .unwrap();

    let _ = b3;
    let t = super::Translations::new(&dir);
    let report = t.project_qa_report(&meta.id, None).unwrap();
    assert!(!report.founded);
    assert_eq!(report.summary.total_blocks, 3);
    assert_eq!(report.summary.translated_blocks, 2);
    assert_eq!(report.summary.untranslated_blocks, 1);
    assert_eq!(report.summary.checked_blocks, 2);
    assert_eq!(report.summary.clean_blocks, 1);
    assert_eq!(report.summary.blocks_with_issues, 1);
    assert_eq!(report.summary.total_issues, 2);
    assert_eq!(report.by_code.get("source_script_leak"), Some(&1));
    assert_eq!(report.by_code.get("punctuation_mismatch"), Some(&1));
    assert!(!report.by_code.contains_key("no_translation"));
    assert_eq!(report.issues.len(), 2);
    assert_eq!(report.issues[0].block, b1.block_id);
    assert_eq!(report.issues[0].paragraph, b1.paragraphs[0].id);
    assert_eq!(report.issues[0].source_excerpt, "雨の夜だった。");
    assert_eq!(report.issues[0].target_excerpt, "那是一个雨の夜?");
    assert!(!report.blocks[2].has_translation);

    // Verify O(N) project_qa_report matches single-block qa() identically.
    let single_b1 = t.qa(&meta.id, &b1.block_id).unwrap();
    assert_eq!(single_b1.issues.len(), report.issues.len());
    for (single, batch) in single_b1.issues.iter().zip(&report.issues) {
        assert_eq!(single.paragraph, batch.paragraph);
        assert_eq!(single.code, batch.code);
        assert_eq!(single.message, batch.message);
    }
    assert!(t.qa(&meta.id, &b2.block_id).unwrap().issues.is_empty());
    assert_eq!(
        t.qa(&meta.id, &b3.block_id).unwrap().issues[0].code,
        "no_translation"
    );

    std::fs::remove_dir_all(&dir).unwrap();
}
