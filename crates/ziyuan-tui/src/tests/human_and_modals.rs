use super::*;

#[test]
fn human_tab_edits_a_draft_and_confirms_before_submit_or_approval() {
    let (mut app, _messages, root) = temp_app("human-draft");
    let texts = ziyuan_app::text_project::TextProjects::new(&root);
    let project = texts
        .create(ziyuan_app::text_project::NewProject {
            title: "终端译稿".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: ziyuan_app::text_project::Provenance::default(),
        })
        .unwrap();
    let source = root.join("chapter.txt");
    std::fs::write(&source, "朝だ。\n").unwrap();
    texts
        .import(&project.id, std::slice::from_ref(&source))
        .unwrap();
    press(&mut app, "4");
    let shown = screen_at(&app, 120, 40);
    assert!(shown.contains(&project.id), "{shown}");
    assert!(shown.contains("朝だ"), "{shown}");
    assert!(shown.contains("尚无草稿"), "{shown}");
    press(&mut app, "\n清晨。\n");
    press(&mut app, "s");
    assert!(screen(&app).contains("已保存人工草稿"), "{}", screen(&app));
    let translation = root
        .join("translations")
        .join(&project.id)
        .join("c0001-b0001/zh.json");
    assert!(!translation.exists(), "保存草稿不能写入正式译稿");
    press(&mut app, "u");
    assert!(
        screen(&app).contains("不会写入正式译稿"),
        "{}",
        screen(&app)
    );
    press(&mut app, "n");
    assert!(app.modal.is_none());
    assert!(!screen(&app).contains("已送审"), "{}", screen(&app));
    press(&mut app, "uy");
    assert!(screen(&app).contains("已送审"), "{}", screen(&app));
    press(&mut app, "a");
    assert!(screen(&app).contains("准奏并落盘"), "{}", screen(&app));
    press(&mut app, "n");
    assert!(!translation.exists(), "未确认不能准奏落盘");
    press(&mut app, "ay");
    assert!(translation.is_file(), "确认后才写入正式译稿");
    assert!(screen(&app).contains("已准奏并落盘"), "{}", screen(&app));
    press(&mut app, "p");
    assert!(screen(&app).contains("只作核对"), "{}", screen(&app));
    press(&mut app, "fy");
    assert!(screen(&app).contains("已定稿"), "{}", screen(&app));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn human_save_uses_a_fresh_id_after_the_panel_reopens() {
    let (mut app, _messages, root) = temp_app("human-restart");
    let texts = ziyuan_app::text_project::TextProjects::new(&root);
    let project = texts
        .create(ziyuan_app::text_project::NewProject {
            title: "再开".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: ziyuan_app::text_project::Provenance::default(),
        })
        .unwrap();
    let source = root.join("chapter.txt");
    std::fs::write(&source, "朝だ。\n").unwrap();
    texts
        .import(&project.id, std::slice::from_ref(&source))
        .unwrap();
    press(&mut app, "4");
    press(&mut app, "\n清晨。\n");
    press(&mut app, "s");
    assert!(screen(&app).contains("已保存人工草稿"), "{}", screen(&app));
    drop(app);
    let (mut app, _messages) = App::new(Config {
        root: root.clone(),
        backend: Arc::new(DemoBackend),
        limits: Limits {
            max_concurrent: 2,
            timeout: Duration::from_secs(10),
        },
    })
    .unwrap();
    press(&mut app, "4");
    press(&mut app, "\n傍晚。\n");
    press(&mut app, "s");
    let shown = screen(&app);
    assert!(shown.contains("已保存人工草稿"), "{shown}");
    assert!(
        !shown.contains("人工草稿请求身份已被不同内容使用"),
        "{shown}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn book_overview_b_includes_deterministic_qa_summary() {
    let (mut app, _rx, root) = temp_app("book_overview_qa_tui");
    let tp = ziyuan_app::text_project::TextProjects::new(&root);
    let meta = tp
        .create(ziyuan_app::text_project::NewProject {
            title: "雨夜录".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: ziyuan_app::text_project::Provenance {
                source: "local".into(),
                rights: "owned".into(),
                author: String::new(),
                version: String::new(),
                date: String::new(),
                scope: String::new(),
            },
        })
        .unwrap();
    let ch1 = root.join("ch1.txt");
    std::fs::write(&ch1, "雨の夜だった。").unwrap();
    let project = tp.import(&meta.id, &[ch1]).unwrap();
    let b1 = &project.chapters[0].blocks[0];
    let out_rel = ziyuan_app::translation::output_rel(&meta.id, &b1.block_id);
    let out_path = root.join(out_rel);
    std::fs::create_dir_all(out_path.parent().unwrap()).unwrap();
    let zh = format!(
        r#"{{"schema_version":{},"block_id":"{}","paragraphs":[{{"id":"{}","text":"那是一个雨の夜。"}}]}}"#,
        b1.schema_version, b1.block_id, b1.paragraphs[0].id
    );
    std::fs::write(&out_path, zh).unwrap();

    press(&mut app, "B");
    let overview = screen_at(&app, 120, 30);
    assert!(overview.contains("雨夜录"), "{overview}");
    assert!(overview.contains("发现 1 处问题"), "{overview}");
    assert!(overview.contains("源语残留 1"), "{overview}");
    press(&mut app, "⎋");

    // 记入一条 QA 忽略与一条初译用量后，B 键概览同步展示忽略计数与四阶段度支小计。
    ziyuan_app::translation::Translations::new(&root)
        .add_qa_ignore(
            &meta.id,
            &b1.block_id,
            &b1.paragraphs[0].id,
            "source_script_leak",
            "保留原作拟声",
        )
        .unwrap();
    let edict = app
        .session
        .issue_translation(&root, &meta.id, &b1.block_id)
        .unwrap();
    let worker = app.court().route(&edict).unwrap().worker;
    EventLog::new(&root)
        .append(
            app.session.event_count(),
            &[
                CourtEvent::TaskAssigned {
                    task: edict.id,
                    worker,
                    model: Some("demo-model".into()),
                },
                CourtEvent::ModelUsage {
                    task: edict.id,
                    usage: TokenUsage {
                        input: 420,
                        output: 180,
                        cache_read: 0,
                        cache_write: 0,
                    },
                    trace: None,
                },
            ],
        )
        .unwrap();
    app.reload();

    press(&mut app, "B");
    let overview2 = screen_at(&app, 120, 30);
    assert!(overview2.contains("已忽略 1 处"), "{overview2}");
    assert!(overview2.contains("1 件关联诏令"), "{overview2}");
    assert!(overview2.contains("输入 420 / 输出 180"), "{overview2}");
    assert!(overview2.contains("初译 1件"), "{overview2}");

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn doctor_modal_m_opens_refreshes_and_closes_cleanly() {
    let (mut app, _rx, root) = temp_app("doctor_modal_tui");
    press(&mut app, "M");
    assert!(matches!(app.modal, Some(Modal::Doctor(_))));
    let scr = screen_at(&app, 120, 36);
    assert!(scr.contains("脉案自检"), "{scr}");
    assert!(scr.contains("严格只读"), "{scr}");

    press(&mut app, "r");
    assert!(matches!(app.modal, Some(Modal::Doctor(_))));
    let refreshed = screen_at(&app, 120, 36);
    assert!(refreshed.contains("脉案自检已刷新"), "{refreshed}");

    press(&mut app, "⎋");
    assert!(app.modal.is_none());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn human_tab_glossary_lookup_g_and_book_qa_jump_q_work_end_to_end() {
    let (mut app, _rx, root) = temp_app("human_glossary_qa_jump");
    let tp = ziyuan_app::text_project::TextProjects::new(&root);
    let meta = tp
        .create(ziyuan_app::text_project::NewProject {
            title: "译稿速查与跳转".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: ziyuan_app::text_project::Provenance {
                source: "local".into(),
                rights: "owned".into(),
                ..Default::default()
            },
        })
        .unwrap();
    let ch1 = root.join("ch1.txt");
    let ch2 = root.join("ch2.txt");
    std::fs::write(&ch1, "アルカディアの夜。\n\n静かな風。").unwrap();
    std::fs::write(&ch2, "二日目の朝。\n\n旅人...出発。").unwrap();
    let proj = tp.import(&meta.id, &[ch1, ch2]).unwrap();
    let b1 = &proj.chapters[0].blocks[0];
    let b2 = &proj.chapters[1].blocks[0];

    let translations = ziyuan_app::translation::Translations::new(&root);
    translations
        .quick_add_material(
            &meta.id,
            &ziyuan_app::translation::QuickMaterialInput::Term {
                source: "アルカディア".into(),
                target: "阿卡迪亚".into(),
                category: Some("place".into()),
                note: Some("古王国名".into()),
            },
        )
        .unwrap();

    // Write valid zh.json for b1 (clean) and b2 (with ASCII ellipsis QA issue on 2nd paragraph).
    let b1_dir = root.join("translations").join(&meta.id).join(&b1.block_id);
    let b2_dir = root.join("translations").join(&meta.id).join(&b2.block_id);
    std::fs::create_dir_all(&b1_dir).unwrap();
    std::fs::create_dir_all(&b2_dir).unwrap();
    let zh1 = ziyuan_app::text_project::PromptBlock {
        schema_version: b1.schema_version,
        block_id: b1.block_id.clone(),
        paragraphs: vec![
            ziyuan_app::text_project::BlockParagraph {
                id: b1.paragraphs[0].id.clone(),
                text: "阿卡迪亚之夜。".into(),
                inlines: Vec::new(),
            },
            ziyuan_app::text_project::BlockParagraph {
                id: b1.paragraphs[1].id.clone(),
                text: "轻柔的风。".into(),
                inlines: Vec::new(),
            },
        ],
    };
    let zh2 = ziyuan_app::text_project::PromptBlock {
        schema_version: b2.schema_version,
        block_id: b2.block_id.clone(),
        paragraphs: vec![
            ziyuan_app::text_project::BlockParagraph {
                id: b2.paragraphs[0].id.clone(),
                text: "第二天的清晨。".into(),
                inlines: Vec::new(),
            },
            ziyuan_app::text_project::BlockParagraph {
                id: b2.paragraphs[1].id.clone(),
                text: "旅人说道...出发。".into(),
                inlines: Vec::new(),
            },
        ],
    };
    std::fs::write(b1_dir.join("zh.json"), zh1.serialized().unwrap()).unwrap();
    std::fs::write(b2_dir.join("zh.json"), zh2.serialized().unwrap()).unwrap();

    // Switch to 4 人工译稿 and trigger `g` glossary lookup on b1/p1.
    press(&mut app, "4g");
    let gloss_scr = screen_at(&app, 120, 32);
    assert!(gloss_scr.contains("原文术语速查"), "{gloss_scr}");
    assert!(gloss_scr.contains("アルカディア"), "{gloss_scr}");
    assert!(gloss_scr.contains("阿卡迪亚"), "{gloss_scr}");
    press(&mut app, "⎋");
    assert!(app.modal.is_none());

    // Trigger `Q` book-wide QA jump modal and press Enter to jump to b2 / p2.
    press(&mut app, "Q");
    assert!(matches!(app.modal, Some(Modal::QaJump { .. })));
    let qa_scr = screen_at(&app, 120, 32);
    assert!(qa_scr.contains("ellipsis_dash_style"), "{qa_scr}");
    press(&mut app, "\n");
    assert!(app.modal.is_none());
    assert_eq!(
        app.current_human_block().as_deref(),
        Some(b2.block_id.as_str())
    );
    assert_eq!(app.human.selected, 1);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn human_tab_batch_enqueue_preview_toggle_limit_and_confirm() {
    let (mut app, _rx, root) = temp_app("batch-enqueue");
    let tp = ziyuan_app::text_project::TextProjects::new(&root);
    let meta = tp
        .create(ziyuan_app::text_project::NewProject {
            title: "终端批量推演测试".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: ziyuan_app::text_project::Provenance {
                source: "local".into(),
                rights: "owned".into(),
                ..Default::default()
            },
        })
        .unwrap();
    let ch1 = root.join("ch1.txt");
    let ch2 = root.join("ch2.txt");
    std::fs::write(&ch1, "第一章。").unwrap();
    std::fs::write(&ch2, "第二章。").unwrap();
    let _proj = tp.import(&meta.id, &[ch1, ch2]).unwrap();

    // 切到 4 人工译稿，按 b 打开受控批量推演只读预览（默认批量初译、上限 20）。
    press(&mut app, "4b");
    assert!(matches!(
        app.modal,
        Some(Modal::BatchEnqueue {
            kind: ziyuan_app::translation::BatchKind::Translate,
            limit: 20,
            ..
        })
    ));
    let before_tasks = app.court().tasks().count();
    let scr = screen_at(&app, 120, 32);
    assert!(scr.contains("受控批量译书推演"), "{scr}");
    assert!(scr.contains("批量初译"), "{scr}");
    assert!(scr.contains("拟入队 2 块"), "{scr}");

    // 按 - 调整上限：20 -> 15 -> 10 -> 5 -> 1，此时应仅选中 1 块且截断。
    press(&mut app, "----");
    assert!(matches!(
        app.modal,
        Some(Modal::BatchEnqueue { limit: 1, .. })
    ));
    let limited_scr = screen_at(&app, 120, 32);
    assert!(limited_scr.contains("拟入队 1 块"), "{limited_scr}");

    // 按 t 切换为批量双路审校（无已准奏块，候选为空，按 y 绝不入队）。
    press(&mut app, "t");
    assert!(matches!(
        app.modal,
        Some(Modal::BatchEnqueue {
            kind: ziyuan_app::translation::BatchKind::Review,
            ..
        })
    ));
    press(&mut app, "y");
    assert_eq!(app.court().tasks().count(), before_tasks);
    assert!(matches!(app.modal, Some(Modal::BatchEnqueue { .. })));

    // 切回批量初译并按 y 凭预览指纹确认入队 1 块（仅入队，不执行不准奏）。
    press(&mut app, "ty");
    assert!(app.modal.is_none());
    assert_eq!(app.court().tasks().count(), before_tasks + 1);
    let status_text = app.status.as_ref().map(|(s, _)| s.as_str()).unwrap_or("");
    assert!(status_text.contains("已入队：1 块"), "{status_text}");

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn help_modal_opens_on_any_tab_scrolls_and_closes() {
    let (mut app, _rx, root) = temp_app("help-modal");

    // 1 诏令页按 ? 打开快捷键速查，置顶展示「1 诏令」分组。
    press(&mut app, "?");
    assert!(matches!(app.modal, Some(Modal::Help { scroll: 0 })));
    let scr = screen_at(&app, 120, 32);
    assert!(scr.contains("快捷键速查"), "{scr}");
    assert!(scr.contains("当前页签"), "{scr}");
    assert!(scr.contains("1 诏令"), "{scr}");

    // 支持 j/k/PgDn 滚动，? 或 Esc 关闭。
    press(&mut app, "jj");
    assert!(matches!(app.modal, Some(Modal::Help { scroll: 2 })));
    press(&mut app, "k");
    assert!(matches!(app.modal, Some(Modal::Help { scroll: 1 })));
    press(&mut app, "?");
    assert!(app.modal.is_none());

    // 切到 4 人工译稿页同样可用 ?，且置顶展示「4 人工译稿」分组。
    press(&mut app, "4?");
    assert!(matches!(app.modal, Some(Modal::Help { scroll: 0 })));
    let human_scr = screen_at(&app, 120, 32);
    assert!(human_scr.contains("4 人工译稿"), "{human_scr}");
    assert!(human_scr.contains("受控批量推演"), "{human_scr}");
    app.handle(Message::Input(Event::Key(KeyEvent::new(
        KeyCode::Esc,
        ratatui::crossterm::event::KeyModifiers::NONE,
    ))));
    assert!(app.modal.is_none());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn human_tab_version_diff_and_cross_chapter_issues_modals() {
    let (mut app, _rx, root) = temp_app("human-versions-issues");
    let tp = ziyuan_app::text_project::TextProjects::new(&root);
    let meta = tp
        .create(ziyuan_app::text_project::NewProject {
            title: "版本与待查".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: ziyuan_app::text_project::Provenance {
                source: "local".into(),
                rights: "owned".into(),
                ..Default::default()
            },
        })
        .unwrap();
    let ch1 = root.join("ch1.txt");
    std::fs::write(&ch1, "第一段原文。\n\n第二段原文。\n").unwrap();
    let _proj = tp.import(&meta.id, &[ch1]).unwrap();

    // 切到 4 人工译稿，改当前段并保存两次产生草稿快照。
    press(&mut app, "4");
    app.set_human_paragraph("第一版译文。".into());
    app.save_human();
    app.set_human_paragraph("第二版修改译文。".into());
    app.save_human();

    // 按 v 打开版本快照对比弹窗，切换到较旧快照后可见增删差异。
    press(&mut app, "v");
    assert!(matches!(app.modal, Some(Modal::BlockVersions { .. })));
    press(&mut app, "j");
    let ver_scr = screen_at(&app, 120, 32);
    assert!(ver_scr.contains("译稿版本对比"), "{ver_scr}");
    assert!(
        ver_scr.contains("第一版译文") || ver_scr.contains("第二版修改译文"),
        "{ver_scr}"
    );
    press(&mut app, "q");
    assert!(app.modal.is_none());

    // 按 i 打开跨章待查，按 a 登记一条待查并按 x 标为已解决。
    press(&mut app, "i");
    assert!(matches!(app.modal, Some(Modal::CrossIssues { .. })));
    press(&mut app, "a");
    assert!(matches!(
        app.modal,
        Some(Modal::Input {
            kind: InputKind::HumanIssueAdd,
            ..
        })
    ));
    if let Some(Modal::Input { text, .. }) = &mut app.modal {
        *text = "核对第一段称呼".into();
    }
    app.submit_input();
    assert!(matches!(app.modal, Some(Modal::CrossIssues { .. })));
    let issue_scr = screen_at(&app, 120, 32);
    assert!(issue_scr.contains("核对第一段称呼"), "{issue_scr}");
    assert!(issue_scr.contains("待核查"), "{issue_scr}");

    press(&mut app, "x");
    let resolved_scr = screen_at(&app, 120, 32);
    assert!(resolved_scr.contains("已解决"), "{resolved_scr}");
    press(&mut app, "q");
    assert!(app.modal.is_none());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn human_tab_review_report_export_modal_validates_paths_and_writes_md_and_csv() {
    use ziyuan_app::text_project::{NewProject, Provenance, TextProjects};
    use ziyuan_app::translation::output_rel;

    let (mut app, _rx, root) = temp_app("human-review-export");
    let tp = TextProjects::new(&root);
    let proj = tp
        .create(NewProject {
            title: "审校导出终端测".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Provenance {
                source: "local".into(),
                rights: "owned".into(),
                ..Default::default()
            },
        })
        .unwrap();
    let ch1 = root.join("ch1.txt");
    std::fs::write(
        &ch1,
        "これは非常に長い日本語の文章であり、訳文が極端に短いと異常比率として検出される。\n\n第二段原文含数字 42。\n",
    )
    .unwrap();
    let proj = tp.import(&proj.id, &[ch1]).unwrap();
    let block = &proj.chapters[0].blocks[0];
    let mut zh = block.clone();
    zh.paragraphs[0].text = "=极短".into();
    zh.paragraphs[1].text = "第二段漏了数字。".into();
    let out_path = root.join(output_rel(&proj.id, &block.block_id));
    std::fs::create_dir_all(out_path.parent().unwrap()).unwrap();
    std::fs::write(&out_path, zh.serialized().unwrap()).unwrap();

    press(&mut app, "4");
    assert!(matches!(app.tab, Tab::Human));

    // 按 E 打开审校报告导出弹窗，核对统计预览与默认 .md 路径。
    press(&mut app, "E");
    assert!(matches!(app.modal, Some(Modal::ReviewReportExport { .. })));
    let scr = screen_at(&app, 120, 30);
    assert!(scr.contains("导出整书审校报告"), "{scr}");
    assert!(scr.contains("Markdown (.md)"), "{scr}");
    assert!(scr.contains("字数比例异常段 1 条"), "{scr}");

    // 直接 Enter 导出默认 Markdown 文件。
    let expected_md_rel = format!("review-report-{}.md", &proj.id[..8]);
    press(&mut app, "\n");
    assert!(app.modal.is_none());
    let md_path = root.join(&expected_md_rel);
    assert!(md_path.exists(), "应写出 Markdown 审校报告");
    let md = std::fs::read_to_string(&md_path).unwrap();
    assert!(md.contains("# 整书审校报告：审校导出终端测"), "{md}");
    assert!(md.contains("number_mismatch"), "{md}");

    // 再次按 E，按两次 Tab 切到 CSV + Excel UTF-8 BOM 并导出，核验 BOM 与公式中和。
    press(&mut app, "E");
    press(&mut app, "\t\t");
    let csv_scr = screen_at(&app, 120, 30);
    assert!(
        csv_scr.contains("CSV + Excel UTF-8 BOM (.csv)"),
        "{csv_scr}"
    );
    assert!(
        csv_scr.contains(&format!("review-report-{}.csv", &proj.id[..8])),
        "{csv_scr}"
    );
    press(&mut app, "\n");
    let csv_path = root.join(format!("review-report-{}.csv", &proj.id[..8]));
    assert!(csv_path.exists(), "应写出 CSV 审校报告");
    let raw_csv = std::fs::read(&csv_path).unwrap();
    assert!(raw_csv.starts_with(&[0xEF, 0xBB, 0xBF]), "应带 UTF-8 BOM");
    let csv = String::from_utf8(raw_csv[3..].to_vec()).unwrap();
    assert!(csv.contains("'=极短"), "CSV 必须中和前导 '='：{csv}");

    // 拒绝写入控制目录 .ziyuan、路径穿越 .. 以及已存在文件覆盖。
    app.export_human_review_report(&proj.id, ReviewExportMode::Markdown, ".ziyuan/bad.md");
    assert!(!root.join(".ziyuan/bad.md").exists());
    assert!(app.status.as_ref().unwrap().1);
    app.export_human_review_report(&proj.id, ReviewExportMode::Markdown, "../escape.md");
    assert!(app.status.as_ref().unwrap().1);
    app.export_human_review_report(&proj.id, ReviewExportMode::Markdown, &expected_md_rel);
    assert!(app.status.as_ref().unwrap().1);

    let _ = std::fs::remove_dir_all(root);
}
