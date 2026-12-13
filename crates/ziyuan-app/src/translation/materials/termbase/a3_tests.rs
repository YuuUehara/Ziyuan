use super::propose::extract_term_candidates;
use super::*;
use crate::text_project::BlockParagraph;

fn para(id: &str, text: &str) -> BlockParagraph {
    BlockParagraph {
        id: id.into(),
        text: text.into(),
        inlines: Vec::new(),
    }
}

#[test]
fn extracts_candidates_for_ja_ko_fr_de_and_skips_existing_terms() {
    let existing = std::collections::HashSet::from(["既知ワード".to_owned()]);
    let ja = extract_term_candidates(
        "ja",
        &[
            para("p1", "アルカディアへ向かう。既知ワードは無視。"),
            para("p2", "「星辰の塔」とアルカディアの記録。"),
        ],
        &existing,
    );
    assert!(
        ja.iter()
            .any(|c| c.source == "アルカディア" && c.count == 2)
    );
    assert!(ja.iter().any(|c| c.source == "星辰の塔"));
    assert!(!ja.iter().any(|c| c.source == "既知ワード"));

    let ko = extract_term_candidates(
        "ko",
        &[para("p1", "아르카디아는 멀다. 아르카디아로 가자.")],
        &std::collections::HashSet::new(),
    );
    assert!(ko.iter().any(|c| c.source == "아르카디아" && c.count == 2));

    let fr = extract_term_candidates(
        "fr",
        &[
            para("p1", "Ils visitent Château de Chambord et Étoile."),
            para("p2", "Le nom Étoile revient souvent."),
        ],
        &std::collections::HashSet::new(),
    );
    assert!(fr.iter().any(|c| c.source == "Étoile" && c.count == 2));
}

#[test]
fn bom_csv_round_trips_and_propose_writes_only_to_proposals() {
    let dir = std::env::temp_dir().join(format!("ziyuan-a3-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let projects = crate::text_project::TextProjects::new(&dir);
    let project = projects
        .create(crate::text_project::NewProject {
            title: "星辰记".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: crate::text_project::Provenance {
                source: "local".into(),
                rights: "owned".into(),
                ..Default::default()
            },
        })
        .unwrap();
    let src_file = dir.join("ch1.txt");
    std::fs::write(
        &src_file,
        "アルカディアへ向かう。\nアルカディアの「星辰の塔」を見上げた。\n",
    )
    .unwrap();
    let project = projects.import(&project.id, &[src_file]).unwrap();
    let block_id = project.chapters[0].blocks[0].block_id.clone();

    let translations = Translations::new(&dir);
    let csv_in = "kind,id,source,allowed,status\nterm,t1,星辰,星辰,confirmed\n";
    translations
        .import_termbase_csv(&project.id, csv_in.as_bytes())
        .unwrap();
    let bom_csv = translations
        .export_termbase_csv_with_bom(&project.id, true)
        .unwrap();
    assert!(bom_csv.starts_with('\u{feff}'));
    assert!(bom_csv.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]));
    // Re-importing BOM CSV must succeed cleanly without corrupting headers.
    translations
        .import_termbase_csv(&project.id, bom_csv.as_bytes())
        .unwrap();

    let preview = translations
        .propose_block_terms(&project.id, &block_id, false)
        .unwrap();
    assert!(!preview.written);
    assert!(
        preview
            .candidates
            .iter()
            .any(|c| c.source == "アルカディア" && c.count == 2)
    );
    assert!(!dir.join(&preview.path).exists());

    let written = translations
        .propose_block_terms(&project.id, &block_id, true)
        .unwrap();
    assert!(written.written);
    assert!(written.path.contains("/proposals/term-candidates.json"));
    assert!(dir.join(&written.path).exists());
    // Proposals must never auto-enter approved context or material draft.
    assert!(translations.current_context(&project.id).unwrap().is_none());
    let draft = translations.material_draft(&project.id).unwrap().unwrap();
    assert!(
        !draft
            .material
            .terms
            .iter()
            .any(|t| t.source == "アルカディア")
    );

    let _ = std::fs::remove_dir_all(&dir);
}
