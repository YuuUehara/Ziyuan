use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn full_backup_is_owner_only_and_rechecks_preview() {
    let (base, root) = start("full-backup", false).await;
    let _ = project(&root, "备份自编项目", "原文。\n");
    assert_eq!(
        call(&base, "/text/backup", Some(VIEWER), Some(json!({})))
            .await
            .0,
        403
    );
    let (code, preview) = call(&base, "/text/backup", Some(TOKEN), Some(json!({}))).await;
    assert_eq!(code, 200, "{preview}");
    assert_eq!(preview["manifest"]["projects"].as_array().unwrap().len(), 1);
    assert!(preview["scope"].as_str().unwrap().contains("全部"));
    assert_eq!(
        call(
            &base,
            "/text/backup",
            Some(TOKEN),
            Some(json!({"fingerprint":"stale"}))
        )
        .await
        .0,
        400
    );
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn continuity_updates_issues_and_readonly_delivery_share_application_contracts() {
    let (base, root) = start("continuity-workflow", false).await;
    let p = project(&root, "自编连续样本", "第一段。\n\n第二段。\n");
    let route = format!("/text/{}", p.id);
    let request = json!({"chapter":null,"name":"next.txt","text":"第三段。\n"});
    assert_eq!(
        call(
            &base,
            &format!("{route}/source-update"),
            Some(VIEWER),
            Some(request.clone())
        )
        .await
        .0,
        403
    );
    let (status, preview) = call(
        &base,
        &format!("{route}/source-update"),
        Some(TOKEN),
        Some(request.clone()),
    )
    .await;
    assert_eq!(status, 200, "{preview}");
    let mut confirmed = request;
    confirmed["fingerprint"] = preview["fingerprint"].clone();
    let (status, result) = call(
        &base,
        &format!("{route}/source-update"),
        Some(TOKEN),
        Some(confirmed),
    )
    .await;
    assert_eq!(status, 200, "{result}");
    let (status, reading) = call(&base, &format!("{route}/reading"), Some(VIEWER), None).await;
    assert_eq!(status, 200);
    assert_eq!(reading["paragraphs"].as_array().unwrap().len(), 3);
    let (_, list) = call(&base, &format!("{route}/issues"), Some(VIEWER), None).await;
    let input = json!({"input":{"paragraph":"c0001-p0001","related":["c0002-p0001"],"rule":"称谓","body":"核对前后称呼"},"fingerprint":list["fingerprint"]});
    assert_eq!(
        call(
            &base,
            &format!("{route}/issues"),
            Some(VIEWER),
            Some(input.clone())
        )
        .await
        .0,
        403
    );
    let (status, issue) = call(&base, &format!("{route}/issues"), Some(TOKEN), Some(input)).await;
    assert_eq!(status, 200, "{issue}");
    let (status, report) = call(
        &base,
        &format!("{route}/delivery?format=txt"),
        Some(VIEWER),
        None,
    )
    .await;
    assert_eq!(status, 200, "{report}");
    assert_eq!(report["export_ready"], false);
    assert_eq!(report["open_issues"], 1);
    fs::remove_dir_all(root).unwrap();
}
#[tokio::test(flavor = "multi_thread")]
async fn binary_document_import_requires_owner_and_export_requires_signoff() {
    let (base, root) = start("binary-document", false).await;
    let p = ziyuan_app::text_project::TextProjects::new(&root)
        .create(ziyuan_app::text_project::NewProject {
            title: "字幕样本".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Default::default(),
        })
        .unwrap();
    let path = format!("/text/{}/document/import?format=srt", p.id);
    let post = |token: &str| {
        let url = format!("{base}/api{path}");
        let token = token.to_owned();
        tokio::task::spawn_blocking(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();
            // Auth can reject before reading the body; negotiate 100-continue so Windows Winsock
            // observes early 403 instead of racing a closed socket (WSAECONNABORTED 10053).
            agent
                .post(&url)
                .header("Authorization", &format!("Bearer {token}"))
                .header("Expect", "100-continue")
                .send("1\n00:00:01,000 --> 00:00:02,000\n自编字幕。\n".as_bytes())
                .unwrap()
                .status()
                .as_u16()
        })
    };
    assert_eq!(post(VIEWER).await.unwrap(), 403);
    assert_eq!(post(TOKEN).await.unwrap(), 200);
    assert_eq!(post(TOKEN).await.unwrap(), 400);
    let (status, reading) = call(
        &base,
        &format!("/text/{}/reading", p.id),
        Some(VIEWER),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(reading["paragraphs"].as_array().unwrap().len(), 1);
    assert_eq!(
        call(
            &base,
            &format!("/text/{}/document/export?format=srt", p.id),
            Some(TOKEN),
            None
        )
        .await
        .0,
        400
    );
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn web_import_accepts_whole_book_txt_over_two_mib_and_rejects_above_eight_mib() {
    let (base, root) = start("whole-book-txt", false).await;
    let texts = TextProjects::new(&root);
    let p = texts
        .create(NewProject {
            title: "整本小说".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Provenance::default(),
        })
        .unwrap();
    let line = "「おはようございます。」彼は窓を開けた。\r\n";
    let book = line.repeat(50_000); // ~2.8 MiB UTF-8, > 2 MiB default Axum limit
    assert!(book.len() > 2 * 1024 * 1024 && book.len() < 8 * 1024 * 1024);
    let route = format!("/text/{}/import", p.id);
    let preview_route = format!("{route}/preview");
    let mut body = json!({
        "files": [{"name": "novel.txt", "text": book}],
        "options": {
            "parsing": {
                "ruby": false,
                "heading_level": null,
                "text_paragraphs": "lines",
                "split_long_paragraphs": true
            },
            "chapter_titles": []
        }
    });
    let (code, preview) = call(&base, &preview_route, Some(TOKEN), Some(body.clone())).await;
    assert_eq!(code, 200, "{preview}");
    assert_eq!(
        preview["chapters"][0]["paragraphs"]
            .as_array()
            .unwrap()
            .len(),
        50_000
    );
    assert!(preview["chapters"][0]["blocks"].as_array().unwrap().len() > 50);

    body["fingerprint"] = preview["fingerprint"].clone();
    let (code, imported) = call(&base, &route, Some(TOKEN), Some(body)).await;
    assert_eq!(code, 200, "{imported}");
    assert_eq!(
        imported["chapters"][0]["paragraphs"]
            .as_array()
            .unwrap()
            .len(),
        50_000
    );

    // Over 8 MiB raw text must still be rejected cleanly without corrupting projects.
    let p2 = texts
        .create(NewProject {
            title: "超大文件".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Provenance::default(),
        })
        .unwrap();
    let too_big = json!({
        "files": [{"name": "huge.txt", "text": "a".repeat(8 * 1024 * 1024 + 1)}],
        "options": {"parsing": {"text_paragraphs": "lines", "split_long_paragraphs": true}, "chapter_titles": []}
    });
    let (code, err) = call(
        &base,
        &format!("/text/{}/import/preview", p2.id),
        Some(TOKEN),
        Some(too_big),
    )
    .await;
    assert_eq!(code, 400, "{err}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn web_dialogs_and_materials_editor_use_theme_styles() {
    let html = crate::INDEX_HTML;
    let css = crate::THEME_CSS;
    assert!(css.contains("#material-wizard {"));
    assert!(css.contains("#material-wizard::backdrop {"));
    assert!(css.contains("input:not([type]), input[type=text]"));
    assert!(html.contains("type=\"text\" id=\"wizard-name\""));
    assert!(html.contains("type=\"text\" id=\"wizard-values\""));
    assert!(html.contains("type=\"text\" id=\"wizard-note\""));
    assert!(css.contains(".materials-editor [data-role=\"tab\"][aria-selected=\"true\"]"));
    assert!(css.contains(".records-list li.hint { list-style: none;"));
    assert!(css.contains(".side .row + .row, #config-current + .row { margin-top: 8px; }"));
}

#[tokio::test(flavor = "multi_thread")]
async fn project_qa_report_and_tm_suggest_are_read_only_viewer_safe_and_scoped() {
    let (base, root) = start("qa-tm-suggest", false).await;
    let texts = TextProjects::new(&root);
    let p = texts
        .create(NewProject {
            title: "整书质检与段旁记忆".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Provenance::default(),
        })
        .unwrap();
    let ch1 = root.join("ch1.txt");
    let ch2 = root.join("ch2.txt");
    fs::write(&ch1, "雨の夜だった。\n\n王都の夜はとても静かだった。").unwrap();
    fs::write(&ch2, "風の音。").unwrap();
    let project = texts.import(&p.id, &[ch1, ch2]).unwrap();
    let b1 = &project.chapters[0].blocks[0];
    let p0 = &b1.paragraphs[0].id;
    let p1 = &b1.paragraphs[1].id;

    // Write translated block 1 with source leak & punctuation mismatch; leave block 2 untranslated.
    fs::create_dir_all(root.join(block_dir_rel(&p.id, &b1.block_id))).unwrap();
    fs::write(
        root.join(output_rel(&p.id, &b1.block_id)),
        serde_json::to_vec_pretty(&json!({
            "schema_version": 1,
            "block_id": b1.block_id,
            "paragraphs": [
                { "id": p0, "text": "那是一个雨の夜?" },
                { "id": p1, "text": "王都之夜非常安静。" }
            ]
        }))
        .unwrap(),
    )
    .unwrap();

    // Seed local TM entries (one exact match, one fuzzy match, one unrelated).
    let t = ziyuan_app::translation::Translations::new(&root);
    t.tm_add(
        &p.id,
        "王都の夜はとても静かだった。",
        "王都的夜晚格外宁静。",
    )
    .unwrap();
    t.tm_add(&p.id, "王都の夜は静かだった。", "王都之夜静悄悄。")
        .unwrap();
    t.tm_add(&p.id, "Unrelated English line.", "无关英文。")
        .unwrap();

    // Unauthenticated rejected with 401.
    assert_eq!(
        call(&base, &format!("/text/{}/qa-report", p.id), None, None)
            .await
            .0,
        401
    );

    // Owner and Viewer both get 200 on qa-report even before court is founded.
    for tok in [TOKEN, VIEWER] {
        let (code, report) =
            call(&base, &format!("/text/{}/qa-report", p.id), Some(tok), None).await;
        assert_eq!(code, 200, "{report}");
        assert_eq!(report["founded"], json!(false));
        assert_eq!(report["summary"]["total_blocks"], json!(2));
        assert_eq!(report["summary"]["translated_blocks"], json!(1));
        assert_eq!(report["summary"]["untranslated_blocks"], json!(1));
        assert_eq!(report["summary"]["blocks_with_issues"], json!(1));
        assert_eq!(report["summary"]["total_issues"], json!(2));
        assert_eq!(report["by_code"]["source_script_leak"], json!(1));
        assert_eq!(report["by_code"]["punctuation_mismatch"], json!(1));
        assert_eq!(report["issues"].as_array().unwrap().len(), 2);
    }

    // tm-suggest works for both Owner & Viewer, ranks exact match first, and rejects bad params.
    let tm_route = format!("/text/{}/blocks/{}/tm-suggest", p.id, b1.block_id);
    for tok in [TOKEN, VIEWER] {
        let (code, body) = call(
            &base,
            &format!("{tm_route}?paragraph={p1}&limit=5"),
            Some(tok),
            None,
        )
        .await;
        assert_eq!(code, 200, "{body}");
        let suggestions = body["suggestions"].as_array().unwrap();
        assert_eq!(suggestions.len(), 2, "{body}");
        assert_eq!(suggestions[0]["score"], json!(100));
        assert_eq!(suggestions[0]["target"], json!("王都的夜晚格外宁静。"));
        assert_eq!(suggestions[0]["origin"], json!("tm"));
    }

    // Reject unknown query param (prevents cross-project scope expansion), missing paragraph, bad limit, unknown paragraph.
    for bad in [
        format!("{tm_route}?paragraph={p1}&projects=other"),
        format!("{tm_route}?limit=5"),
        format!("{tm_route}?paragraph={p1}&limit=0"),
        format!("{tm_route}?paragraph={p1}&limit=11"),
        format!("{tm_route}?paragraph=nonexistent-para"),
    ] {
        let (code, _) = call(&base, &bad, Some(VIEWER), None).await;
        assert_eq!(code, 400, "expected 400 for {bad}");
    }

    // Strictly read-only: no court directory created.
    assert!(!root.join(".ziyuan/court.log").exists());
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn qa_ignores_and_quick_add_material_http_roundtrip() {
    let (base, root) = start("qa-ignore-quick-mat", false).await;
    let p = project_files(&root, "校对快录", &[("ch1.txt", "雨の夜だった。\n")]);
    let b1 = &p.chapters[0].blocks[0];
    let p0 = &b1.paragraphs[0].id;
    let zh_dir = root.join(block_dir_rel(&p.id, &b1.block_id));
    fs::create_dir_all(&zh_dir).unwrap();
    fs::write(
        zh_dir.join("zh.json"),
        serde_json::to_string_pretty(&json!({
            "schema_version": 1,
            "block_id": b1.block_id,
            "paragraphs": [{ "id": p0, "text": "那是一个雨の夜?" }]
        }))
        .unwrap(),
    )
    .unwrap();

    let ig_route = format!("/text/{}/qa-ignores", p.id);
    let quick_route = format!("/text/{}/materials/quick-add", p.id);

    // 未登录 401。
    assert_eq!(call(&base, &ig_route, None, None).await.0, 401);
    // 观政可读 qa-ignores，但写 qa-ignores / quick-add 一律 403。
    let (code, empty) = call(&base, &ig_route, Some(VIEWER), None).await;
    assert_eq!(code, 200, "{empty}");
    assert_eq!(empty["ignores"], json!([]));
    assert_eq!(
        call(
            &base,
            &ig_route,
            Some(VIEWER),
            Some(json!({ "block": b1.block_id, "paragraph": p0, "code": "source_script_leak" }))
        )
        .await
        .0,
        403
    );
    assert_eq!(
        call(
            &base,
            &quick_route,
            Some(VIEWER),
            Some(json!({ "kind": "term", "source": "王都", "target": "王城" }))
        )
        .await
        .0,
        403
    );

    // 皇帝标记忽略 -> qa-report 实时过滤 -> 取消忽略恢复。
    let (code, added) = call(
        &base,
        &ig_route,
        Some(TOKEN),
        Some(json!({
            "block": b1.block_id,
            "paragraph": p0,
            "code": "source_script_leak",
            "note": "保留原文效果"
        })),
    )
    .await;
    assert_eq!(code, 200, "{added}");
    assert_eq!(added["ignores"].as_array().unwrap().len(), 1);

    let (code, report) = call(
        &base,
        &format!("/text/{}/qa-report", p.id),
        Some(VIEWER),
        None,
    )
    .await;
    assert_eq!(code, 200, "{report}");
    assert_eq!(report["summary"]["total_issues"], json!(1));
    assert_eq!(report["summary"]["ignored_issues"], json!(1));

    let (code, removed) = call(
        &base,
        &ig_route,
        Some(TOKEN),
        Some(json!({
            "block": b1.block_id,
            "paragraph": p0,
            "code": "source_script_leak",
            "remove": true
        })),
    )
    .await;
    assert_eq!(code, 200, "{removed}");
    assert_eq!(removed["ignores"], json!([]));

    // 一键收术语 + 同源词合并 + 收人物，不自动批准上下文。
    let (code, r1) = call(
        &base,
        &quick_route,
        Some(TOKEN),
        Some(json!({
            "kind": "term",
            "source": "王都",
            "target": "王城",
            "category": "place",
            "note": "首见"
        })),
    )
    .await;
    assert_eq!(code, 200, "{r1}");
    assert_eq!(r1["kind"], json!("term"));
    assert_eq!(r1["updated_existing"], json!(false));

    let (code, r2) = call(
        &base,
        &quick_route,
        Some(TOKEN),
        Some(json!({
            "kind": "term",
            "source": "王都",
            "target": "都城"
        })),
    )
    .await;
    assert_eq!(code, 200, "{r2}");
    assert_eq!(r2["updated_existing"], json!(true));
    assert_eq!(r2["id"], r1["id"]);

    let (code, r3) = call(
        &base,
        &quick_route,
        Some(TOKEN),
        Some(json!({
            "kind": "person",
            "name": "艾琳",
            "alias": "琳儿",
            "voice": "沉稳"
        })),
    )
    .await;
    assert_eq!(code, 200, "{r3}");
    assert_eq!(r3["kind"], json!("person"));

    let t = ziyuan_app::translation::Translations::new(&root);
    let draft = t.material_draft(&p.id).unwrap().unwrap();
    assert_eq!(draft.material.terms.len(), 1);
    assert_eq!(draft.material.terms[0].allowed, vec!["王城", "都城"]);
    assert_eq!(draft.material.persons.len(), 1);
    assert!(t.current_context(&p.id).unwrap().is_none());
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn usage_and_term_proposals_http_contract_and_viewer_boundaries() {
    let (base, root) = start("usage-and-proposals", false).await;
    let p = project_files(
        &root,
        "星海抄",
        &[(
            "ch1.txt",
            "アルカディアへ向かう。\n\nアルカディアの「星辰の塔」を見上げた。\n",
        )],
    );
    let b1 = &p.chapters[0].blocks[0];
    let usage_route = format!("/text/{}/usage", p.id);
    let prop_route = format!("/text/{}/blocks/{}/term-proposals", p.id, b1.block_id);

    // 1. 未鉴权 401，未知项目 400。
    assert_eq!(call(&base, &usage_route, None, None).await.0, 401);
    assert_eq!(
        call(&base, "/text/missing-project/usage", Some(VIEWER), None)
            .await
            .0,
        400
    );

    // 2. 未建朝时，皇帝与观政均可只读查阅度支账本（founded=false，四阶段齐全，不自动建朝）。
    for tok in [TOKEN, VIEWER] {
        let (code, body) = call(&base, &usage_route, Some(tok), None).await;
        assert_eq!(code, 200, "{body}");
        assert_eq!(body["founded"], json!(false));
        assert_eq!(body["project"], json!(p.id));
        assert_eq!(body["stages"].as_array().unwrap().len(), 4);
        assert_eq!(body["totals"]["tasks"], json!(0));
    }
    assert!(!root.join(".ziyuan/court.log").exists());

    // 3. 候选术语：观政可用 GET 只读预览（不写盘），POST 返回 403；皇帝 POST 写入 proposals 且不改生产上下文。
    let (code, preview) = call(&base, &prop_route, Some(VIEWER), None).await;
    assert_eq!(code, 200, "{preview}");
    assert_eq!(preview["written"], json!(false));
    let prop_rel = preview["path"].as_str().unwrap().to_owned();
    assert!(!root.join(&prop_rel).exists());
    assert!(
        preview["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["source"] == json!("アルカディア") && c["count"] == json!(2)),
        "{preview}"
    );
    assert_eq!(
        call(
            &base,
            &prop_route,
            Some(VIEWER),
            Some(json!({"write": true}))
        )
        .await
        .0,
        403
    );
    let (code, written) = call(
        &base,
        &prop_route,
        Some(TOKEN),
        Some(json!({"write": true})),
    )
    .await;
    assert_eq!(code, 200, "{written}");
    assert_eq!(written["written"], json!(true));
    assert!(root.join(&prop_rel).exists());
    assert!(
        ziyuan_app::translation::Translations::new(&root)
            .current_context(&p.id)
            .unwrap()
            .is_none()
    );

    // 4. 建朝并记入一件初译诏令与用量后，度支账本按阶段准确归集事件用量。
    let mut session = Session::found(EventLog::new(&root)).unwrap();
    let edict = session
        .issue_translation(&root, &p.id, &b1.block_id)
        .unwrap();
    let worker = session.court().route(&edict).unwrap().worker;
    EventLog::new(&root)
        .append(
            session.event_count(),
            &[
                CourtEvent::TaskAssigned {
                    task: edict.id,
                    worker,
                    model: Some("deepseek-chat".into()),
                },
                CourtEvent::ModelUsage {
                    task: edict.id,
                    usage: ziyuan_core::TokenUsage {
                        input: 600,
                        output: 240,
                        cache_read: 120,
                        cache_write: 0,
                    },
                    trace: None,
                },
            ],
        )
        .unwrap();

    for tok in [TOKEN, VIEWER] {
        let (code, ledger) = call(&base, &usage_route, Some(tok), None).await;
        assert_eq!(code, 200, "{ledger}");
        assert_eq!(ledger["founded"], json!(true));
        assert_eq!(ledger["totals"]["tasks"], json!(1));
        assert_eq!(ledger["totals"]["recorded_usage"]["input"], json!(600));
        assert_eq!(ledger["totals"]["recorded_usage"]["output"], json!(240));
        assert_eq!(ledger["totals"]["recorded_usage"]["cache_read"], json!(120));
        assert_eq!(ledger["stages"][0]["kind"], json!("translate"));
        assert_eq!(ledger["stages"][0]["totals"]["tasks"], json!(1));
        assert_eq!(ledger["tasks"].as_array().unwrap().len(), 1);
    }

    // 5. 跨卷结构化资料包：导出与预览观政可读，确认合并观政返回 403、皇帝合并写入目标草稿。
    let p2 = project(&root, "续卷", "アルカディアの続編です。\n");
    let (code, _) = call(
        &base,
        &format!("/text/{}/materials/quick-add", p.id),
        Some(TOKEN),
        Some(json!({
            "kind": "term",
            "source": "アルカディア",
            "target": "阿卡迪亚",
            "category": "place",
            "note": "卷一地名"
        })),
    )
    .await;
    assert_eq!(code, 200);

    let bundle_export_route = format!("/text/{}/materials/bundle", p.id);
    for tok in [TOKEN, VIEWER] {
        let (code, bundle_val) = call(&base, &bundle_export_route, Some(tok), None).await;
        assert_eq!(code, 200, "{bundle_val}");
        assert_eq!(bundle_val["kind"], json!("ziyuan-material-bundle"));
        assert_eq!(bundle_val["schema_version"], json!(1));
        assert_eq!(bundle_val["material"]["terms"].as_array().unwrap().len(), 1);
    }
    let (_, bundle_val) = call(&base, &bundle_export_route, Some(TOKEN), None).await;
    let preview_route = format!("/text/{}/materials/bundle/preview", p2.id);
    let (code, v_preview) = call(
        &base,
        &preview_route,
        Some(VIEWER),
        Some(bundle_val.clone()),
    )
    .await;
    assert_eq!(code, 200, "{v_preview}");
    assert_eq!(v_preview["terms_added"], json!(1));
    let fp = v_preview["fingerprint"].as_str().unwrap().to_owned();
    let import_route = format!("/text/{}/materials/bundle/import?confirm={fp}", p2.id);
    assert_eq!(
        call(&base, &import_route, Some(VIEWER), Some(bundle_val.clone()))
            .await
            .0,
        403
    );
    let (code, imported) = call(&base, &import_route, Some(TOKEN), Some(bundle_val)).await;
    assert_eq!(code, 200, "{imported}");
    assert_eq!(imported["preview"]["terms_added"], json!(1));
    let p2_draft = ziyuan_app::translation::Translations::new(&root)
        .material_draft(&p2.id)
        .unwrap()
        .unwrap();
    assert_eq!(p2_draft.material.terms.len(), 1);
    assert_eq!(p2_draft.material.terms[0].source, "アルカディア");

    fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_preview_is_viewer_readable_and_batch_issue_enforces_owner_and_fingerprint() {
    let (base, root) = start("batch-enqueue", true).await;
    let texts = TextProjects::new(&root);
    let p = texts
        .create(NewProject {
            title: "批量入队测试".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Provenance::default(),
        })
        .unwrap();
    let ch1 = root.join("ch1.txt");
    fs::write(&ch1, "春の夜。\n\n風の音。").unwrap();
    texts.import(&p.id, &[ch1]).unwrap();

    let preview_route = format!("/text/{}/batch/preview", p.id);
    let issue_route = format!("/text/{}/batch/issue", p.id);
    let req = json!({ "kind": "translate", "limit": 5 });

    // Viewer can preview read-only, never enqueue.
    let (code, preview) = call(&base, &preview_route, Some(VIEWER), Some(req.clone())).await;
    assert_eq!(code, 200, "{preview}");
    assert_eq!(preview["selected_count"], json!(1));
    let fp = preview["fingerprint"].as_str().unwrap().to_owned();

    assert_eq!(
        call(
            &base,
            &issue_route,
            Some(VIEWER),
            Some(json!({ "kind": "translate", "limit": 5, "confirm": fp })),
        )
        .await
        .0,
        403
    );

    // Owner with mismatched fingerprint is rejected cleanly.
    let (code, bad) = call(
        &base,
        &issue_route,
        Some(TOKEN),
        Some(json!({ "kind": "translate", "limit": 5, "confirm": "0000000000000000" })),
    )
    .await;
    assert_eq!(code, 400, "{bad}");

    // Owner with matching fingerprint enqueues regular translation task.
    let (code, out) = call(
        &base,
        &issue_route,
        Some(TOKEN),
        Some(json!({ "kind": "translate", "limit": 5, "confirm": fp })),
    )
    .await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["issued"].as_array().unwrap().len(), 1);

    fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn project_review_report_export_supports_md_csv_bom_and_viewer_readonly() {
    let (base, root) = start("review-report", true).await;
    let p = project(
        &root,
        "审校报告测试书",
        "春眠不觉晓，处处闻啼鸟，夜来风雨声，花落知多少。\n\n第二段原文含数字 42。\n",
    );
    let route = format!("/text/{}", p.id);

    // Write one translated block with an extreme short "=极短" paragraph to verify
    // both length_ratio detection and CSV formula neutralization over HTTP.
    let block = &p.chapters[0].blocks[0];
    let mut zh = block.clone();
    zh.paragraphs[0].text = "=极短".into();
    zh.paragraphs[1].text = "第二段漏了数字。".into();
    let out_path = root.join(output_rel(&p.id, &block.block_id));
    fs::create_dir_all(out_path.parent().unwrap()).unwrap();
    fs::write(&out_path, zh.serialized().unwrap()).unwrap();

    // Register one cross-chapter issue.
    let (_, list) = call(&base, &format!("{route}/issues"), Some(VIEWER), None).await;
    let issue_req = json!({
        "input": {
            "paragraph": "c0001-p0001",
            "related": [],
            "rule": "称谓",
            "body": "核对前后称呼一致性"
        },
        "fingerprint": list["fingerprint"]
    });
    let (code, created) = call(
        &base,
        &format!("{route}/issues"),
        Some(TOKEN),
        Some(issue_req),
    )
    .await;
    assert_eq!(code, 200, "{created}");

    // Viewer can export Markdown review report (200).
    let (status, mime, disp, body) =
        export_get(&base, &format!("{route}/review-report?format=md"), VIEWER).await;
    assert_eq!(status, 200);
    assert!(mime.starts_with("text/markdown"), "mime={mime}");
    assert!(disp.contains(".md"), "disp={disp}");
    let md = String::from_utf8(body).unwrap();
    assert!(md.contains("# 整书审校报告：审校报告测试书"), "{md}");
    assert!(md.contains("核对前后称呼一致性"), "{md}");
    assert!(md.contains("译文偏短（< 0.25x）"), "{md}");

    // Owner can export CSV with Excel UTF-8 BOM and formula neutralization.
    let (status, mime, disp, bytes) = export_get(
        &base,
        &format!("{route}/review-report?format=csv&bom=1"),
        TOKEN,
    )
    .await;
    assert_eq!(status, 200);
    assert!(mime.starts_with("text/csv"), "mime={mime}");
    assert!(disp.contains(".csv"), "disp={disp}");
    assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "expected UTF-8 BOM");
    let csv = String::from_utf8(bytes[3..].to_vec()).unwrap();
    assert!(
        csv.contains("section,block,paragraph,code_or_state,detail,source_excerpt,target_excerpt"),
        "csv={csv}"
    );
    assert!(csv.contains("cross_issue,"), "csv={csv}");
    assert!(csv.contains("length_ratio,"), "csv={csv}");
    assert!(csv.contains("'=极短"), "csv={csv}");

    // Unknown format returns 400.
    let (status, _, _, _) =
        export_get(&base, &format!("{route}/review-report?format=xml"), VIEWER).await;
    assert_eq!(status, 400);

    fs::remove_dir_all(root).unwrap();
}
