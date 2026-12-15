use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn translation_status_pending_finalize_reopen_and_issue() {
    let (base, root) = start("workflow", true).await;
    let project = project(&root, "作品丁", "第一段。\n\n第二段。\n");
    let block = project.chapters[0].blocks[0].block_id.clone();
    let candidate = candidate(&project, &block);
    let mut court = Court::replay(&founding_events(7)).unwrap();
    let (events, task) = translate_events(&mut court, &project, &block, &candidate);
    append(&root, &events);
    fs::create_dir_all(root.join(block_dir_rel(&project.id, &block))).unwrap();
    fs::write(root.join(output_rel(&project.id, &block)), &candidate).unwrap();
    let t = Some(TOKEN);

    // 待准奏：状态、待准修订的最终译稿都对得上。
    let (status, block_json) = call(
        &base,
        &format!("/text/{}/blocks/{block}", project.id),
        t,
        None,
    )
    .await;
    assert_eq!(status, 200, "{block_json}");
    assert_eq!(block_json["founded"], json!(true));
    assert_eq!(
        block_json["status"]["state"]["state"],
        json!("awaiting_approval")
    );
    assert_eq!(block_json["status"]["label"], json!("待准奏"));
    assert_eq!(block_json["pending"]["task"], json!(task.0));
    assert_eq!(block_json["pending"]["kind"], json!("translate"));
    assert_eq!(
        block_json["pending"]["output"]["paragraphs"][1]["text"],
        json!("译：第二段。")
    );
    assert_eq!(block_json["check"]["valid"], json!(true));
    assert_eq!(block_json["translation"]["block_id"], json!(block));
    // 节与诏令的 JSON 都带上译书关联。
    let (_, state) = call(&base, "/state", t, None).await;
    let entry = state["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == json!(task.0))
        .unwrap();
    assert_eq!(entry["translation"]["project"], json!(project.id));
    assert_eq!(entry["translation"]["block"], json!(block));
    assert_eq!(entry["translation"]["kind"], json!("translate"));
    assert_eq!(entry["translation"]["context_version"], json!(0));
    assert_eq!(
        entry["translation"]["output_path"],
        json!(output_rel(&project.id, &block))
    );
    assert!(entry["translation"]["source_hash"].as_str().unwrap().len() == 64);
    // 尚有未结的诏令时不下新诏、不准定稿。
    assert_eq!(
        call(
            &base,
            &format!("/text/{}/blocks/{block}/issue", project.id),
            t,
            Some(json!({ "kind": "translate" }))
        )
        .await
        .0,
        400
    );
    assert_eq!(
        call(
            &base,
            &format!("/text/{}/blocks/{block}/finalize", project.id),
            t,
            Some(json!({}))
        )
        .await
        .0,
        400
    );

    // 准奏后：已准奏（待审校）。
    append(
        &root,
        &[CourtEvent::ChangesApplied {
            task,
            skipped: vec![],
        }],
    );
    let (_, block_json) = call(
        &base,
        &format!("/text/{}/blocks/{block}", project.id),
        t,
        None,
    )
    .await;
    assert_eq!(
        block_json["status"]["state"],
        json!({ "state": "applied", "task": task.0, "next": "review" })
    );
    assert_eq!(block_json["pending"], Value::Null);

    // 御览定稿。
    let (status, finalized) = call(
        &base,
        &format!("/text/{}/blocks/{block}/finalize", project.id),
        t,
        Some(json!({})),
    )
    .await;
    assert_eq!(status, 200, "{finalized}");
    assert_eq!(
        finalized["translation_hash"],
        json!(sha256_hex(candidate.as_bytes()))
    );
    for options in ["format=txt&layout=chapters", "format=markdown&layout=book"] {
        let route = format!("/text/{}/export?{options}", project.id);
        let (code, preview) =
            call(&base, &format!("{route}&preview=true"), Some(VIEWER), None).await;
        assert_eq!(code, 200, "{preview}");
        let snapshot = preview["manifest"]["snapshot_sha256"].as_str().unwrap();
        let (code, wrong) = call(
            &base,
            &format!("{route}&snapshot=wrong"),
            Some(VIEWER),
            None,
        )
        .await;
        assert_eq!(code, 400, "{wrong}");
        assert!(wrong["error"].as_str().unwrap().contains("重新预览"));
        let (code, mime, disposition, bytes) =
            export_get(&base, &format!("{route}&snapshot={snapshot}"), VIEWER).await;
        assert_eq!(code, 200, "{}", String::from_utf8_lossy(&bytes));
        assert_eq!(mime, "application/x-tar");
        assert!(disposition.starts_with("attachment; filename=\"ziyuan-"));
        assert!(bytes.windows(13).any(|w| w == b"manifest.json"));
        assert!(!String::from_utf8_lossy(&bytes).contains(root.to_str().unwrap()));
    }
    let (_, block_json) = call(
        &base,
        &format!("/text/{}/blocks/{block}", project.id),
        t,
        None,
    )
    .await;
    assert_eq!(block_json["status"]["label"], json!("已定稿"));

    // 退回重修：须有理由。
    let reopen = format!("/text/{}/blocks/{block}/reopen", project.id);
    assert_eq!(
        call(&base, &reopen, t, Some(json!({ "reason": "  " })))
            .await
            .0,
        400
    );
    assert_eq!(
        call(
            &base,
            &reopen,
            Some(VIEWER),
            Some(json!({ "reason": "不对" }))
        )
        .await
        .0,
        403
    );
    assert_eq!(
        call(&base, &reopen, t, Some(json!({ "reason": "改第二段" })))
            .await
            .0,
        200
    );
    // A previously successful preview cannot authorize a later download after reopening.
    let (code, mime, disposition, _) =
        export_get(&base, &format!("/text/{}/export", project.id), VIEWER).await;
    assert_eq!(code, 400);
    assert_ne!(mime, "application/x-tar");
    assert!(disposition.is_empty());
    let (_, block_json) = call(
        &base,
        &format!("/text/{}/blocks/{block}", project.id),
        t,
        None,
    )
    .await;
    assert_eq!(block_json["status"]["state"]["state"], json!("applied"));
    assert_eq!(block_json["status"]["state"]["next"], json!("revise"));
    assert!(
        block_json["status"]["note"]
            .as_str()
            .unwrap()
            .contains("改第二段"),
        "{block_json}"
    );

    // 下修订诏令：只入队，块随即「执行中」。
    let (status, issued) = call(
        &base,
        &format!("/text/{}/blocks/{block}/issue", project.id),
        t,
        Some(json!({ "kind": "revise" })),
    )
    .await;
    assert_eq!(status, 200, "{issued}");
    let ids = issued["tasks"].as_array().unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(
        call(
            &base,
            &format!("/text/{}/blocks/{block}/issue", project.id),
            t,
            Some(json!({ "kind": "review" }))
        )
        .await
        .0,
        400
    );
    let (_, block_json) = call(
        &base,
        &format!("/text/{}/blocks/{block}", project.id),
        t,
        None,
    )
    .await;
    assert_eq!(block_json["status"]["label"], json!("执行中"));

    // 批准上下文：旧译稿随即「版本失效」。
    let (status, approved) = call(
        &base,
        &format!("/text/{}/context/approve", project.id),
        t,
        Some(json!({})),
    )
    .await;
    assert_eq!(status, 200, "{approved}");
    assert_eq!(approved["version"], json!(1));
    let (_, detail) = call(&base, &format!("/text/{}", project.id), t, None).await;
    assert_eq!(detail["context"]["version"], json!(1));
    assert_eq!(detail["context"]["versions"], json!([1]));
    let _ = fs::remove_dir_all(&root);
}

/// 页面契约：卡片、三栏、逐段朱批、札记与 #wuying/text/<项目>/<块> 都得在；
/// 写操作只经 POST（观政令牌的 GET 不会被拿来改材料）。
#[test]
fn text_frontend_contract() {
    for expected in [
        "id=\"text-memory\"",
        "id=\"memory-build\"",
        "id=\"memory-query\" type=\"text\" data-view",
        "id=\"memory-search\" type=\"submit\" data-view",
        "id=\"memory-status\"",
        "id=\"memory-result\"",
        "id=\"memory-hits\"",
        "id=\"text-project-usage\"",
        "id=\"project-usage-run\" type=\"button\" data-view",
        "id=\"materials-proposals\"",
        "参考不是指令，朱批与术语优先",
        "text memory authorize",
        "duplicate_text\">重复译文",
        "id=\"text-card\"",
        "id=\"text-project\"",
        "id=\"text-outline\"",
        "id=\"text-source\"",
        "id=\"text-zh\"",
        "id=\"text-pending\"",
        "id=\"text-materials\"",
        "id=\"text-actions\"",
        "id=\"note-list\"",
        "id=\"note-form\"",
        "id=\"note-search\"",
        "id=\"note-kind\"",
        "id=\"note-submit\"",
        "id=\"note-status\"",
        "id=\"note-result\"",
        "id=\"note-search\" data-view",
        "import(\"/assets/text-controller.mjs\")",
        "import(\"/assets/court-shell.mjs\")",
    ] {
        assert!(crate::INDEX_HTML.contains(expected), "missing {expected}");
    }
    let text_ctrl_mod = include_str!("../text-controller.mjs");
    let text_modules_mod = include_str!("../text-modules.mjs");
    for expected in [
        "data-text-action",
        "data-goto-task",
        "#translation/text",
        "textHash()",
        "textDrafts",
        "sessionStorage",
        "textDraftKey",
        "./text-modules.mjs",
    ] {
        assert!(
            text_ctrl_mod.contains(expected),
            "missing in text-controller.mjs: {expected}"
        );
    }
    for expected in [
        "importMod(\"/assets/text-render.mjs\")",
        "importMod(\"/assets/text-bridges.mjs\")",
        "importMod(\"/assets/materials-panel.mjs\")",
        "importMod(\"/assets/memory-references.mjs\")",
    ] {
        assert!(
            text_modules_mod.contains(expected),
            "missing in text-modules.mjs: {expected}"
        );
    }
    assert!(!text_ctrl_mod.contains("innerHTML"));
    assert!(!text_modules_mod.contains("innerHTML"));
    assert!(!include_str!("../materials-editor-fields.mjs").contains("innerHTML"));
    let text_versions_mod = include_str!("../text-versions.mjs");
    assert!(text_versions_mod.contains("computeWordDiff"));
    assert!(!text_versions_mod.contains("innerHTML"));
    assert!(!include_str!("../neo-submodes.mjs").contains("innerHTML"));
    assert!(!include_str!("../materials-assoc.mjs").contains("innerHTML"));
    let text_bridges_mod = include_str!("../text-bridges.mjs");
    for expected in [
        "/assets/project-usage.mjs",
        "/assets/project-qa.mjs",
        "/assets/text-versions.mjs",
        "/assets/verification-panel.mjs",
        "/assets/glossary-inline.mjs",
    ] {
        assert!(
            text_bridges_mod.contains(expected),
            "missing in text-bridges.mjs: {expected}"
        );
    }
    let memory_mod = include_str!("../memory-references.mjs");
    for expected in [
        "设为 local 或 deterministic",
        "request !== memoryRequest || project !== getProjectId()",
        "hit.source",
        "hit.translation",
    ] {
        assert!(
            memory_mod.contains(expected),
            "missing in memory-references.mjs: {expected}"
        );
    }
    assert!(!memory_mod.contains("innerHTML"));
    let notes_mod = include_str!("../notes-panel.mjs");
    assert!(notes_mod.contains("\"promote\""));
    assert!(notes_mod.contains("api(\"/notes\", body)"));
    assert!(!notes_mod.contains("innerHTML"));
    // 三栏在窄屏（390px 落在此区间）竖排；三栏对照与札记分栏都在同一处。
    // Windows 检出可能是 CRLF。
    let theme_css = crate::THEME_CSS.replace("\r\n", "\n");
    for css_expected in [
        "overflow-wrap: anywhere",
        "repeat(3, minmax(0, 1fr))",
        "body.viewer button:not([data-view])",
        "body.viewer input[id^=\"note-\"]:not([data-view])",
        ".badge.seal { white-space: normal; overflow-wrap: anywhere; }",
    ] {
        assert!(
            theme_css.contains(css_expected),
            "missing in theme.css: {css_expected}"
        );
    }
    let css = theme_css
        .split("/* ---- 翰林院 · 译书")
        .nth(1)
        .expect("要有译书的样式");
    assert!(css.contains("@media (max-width: 760px)"));
    assert!(css.contains(".text-compare { grid-template-columns: minmax(0, 1fr); }"));
    // 平板先把项目栏移到上方，避免三栏被挤成每行两字；术语与路径也须断行。
    assert!(css.contains(
        "@media (max-width: 1100px) {\n  .text-layout { grid-template-columns: minmax(0, 1fr); }"
    ));
    assert!(
        css.contains(
            ".text-material { font-size: 12.5px; min-width: 0; overflow-wrap: anywhere; }"
        )
    );
    // 按钮与 text status 的下一步一致：定稿后不能直接初译、修订，执行中与待准奏时不再下诏或定稿。
    // 人工三种状态复用既有徽章配色，理由与提示照服务端事实写。
    for expected in [
        "id=\"human-mode-bar\"",
        "id=\"human-editor-toggle\"",
        "id=\"block-prev\"",
        "id=\"block-next\"",
        "id=\"block-nav-pos\"",
        "id=\"text-human-editor\"",
        "id=\"text-materials-panel\"",
        "读取本地资料",
        "保存草稿",
        "校验",
        "复制恢复 JSON",
        "预览当前块",
        "准备生产资料",
        "对比草稿与生产",
        "导出备份文件",
        "确定性检查",
        "简易模式",
        "向导式新建",
        "导出术语表 CSV",
        "导入术语表 CSV",
        "materials-associations",
        "materials-restore",
        "放弃本地，载入服务器",
        "materials-save-state",
        "text-n2b-hints",
        "n2b-refresh",
        "verification-reload",
        "assoc-person-ids",
        "刷新段旁提示",
        "materials-validate-state",
        "text-new-project-dialog",
    ] {
        assert!(crate::INDEX_HTML.contains(expected), "missing {expected}");
    }
    assert!(text_ctrl_mod.contains("importMod(`/assets/human-editor.mjs"));
    assert!(text_ctrl_mod.contains("renderN2bHints"));
    let text_render_mod = include_str!("../text-render.mjs");
    for expected in [
        "初译",
        "审校",
        "修订",
        "逐段朱批",
        "御览定稿",
        "退回重修",
        "批准上下文",
        "已御览定稿；要重译或修订请先退回重修",
        "finalized: [\"translate\", \"revise\"]",
        "running: [\"translate\", \"review\", \"revise\", \"finalize\"]",
        "awaiting_approval: [\"translate\", \"review\", \"revise\", \"finalize\"]",
        "awaiting_approval: \"awaiting\"",
        "human_approved: \"awaiting\"",
        "human_finalized: \"accept\"",
        "human_stale: \"failed\"",
        "human_finalized: [\"translate\", \"review\", \"revise\", \"finalize\"]",
        "human_approved: [\"finalize\"]",
        "human_stale: [\"finalize\"]",
        "已人工定稿；要重译或修订请先退回重修",
        "已人工准奏并落盘；请在上方人工编辑器核对后人工御览定稿",
        "人工版本失效：原文、上下文或朱批已变",
        "case \"zhupi_changed\":",
        "\"朱批已变\"",
        "block.status.state.state === \"human_stale\"",
        "尚无文本项目。点「新建项目」建一个",
        "/text/projects",
        "项目已建立。请在「导入原文」选文件、预览",
        "只作记录，不作核验",
    ] {
        assert!(
            text_render_mod.contains(expected),
            "missing in text-render.mjs: {expected}"
        );
    }
    let materials_panel_mod = include_str!("../materials-panel.mjs");
    for expected in [
        "import(`/assets/materials-editor.mjs",
        "/assets/materials-collab.mjs",
        "/materials/draft",
        "/materials/validate",
        "/materials/preview",
        "/materials/prepare",
        "/materials/diff",
        "/qa",
        "第一次使用",
        "适用（applicable）",
        "fillAssocDatalists",
        "ziyuan text context approve",
    ] {
        assert!(
            materials_panel_mod.contains(expected),
            "missing in materials-panel.mjs: {expected}"
        );
    }
    let import_export_mod = include_str!("../text-import-export.mjs");
    for expected in [
        "定稿可选 TXT、Markdown 或 HTML",
        "HTML（保留文学标记）",
        "value=\"html\"",
        "格式与编排只用于导出定稿",
        "取回原件固定按归档字节、逐章请求",
        "kind === \"original\" ? \"txt\" : d.format",
        "kind === \"original\" ? \"chapters\" : d.layout",
        "id=\"import-paragraphs\"",
        "id=\"import-split-long\"",
        "data-import-expand",
        "Shift_JIS",
        "全部原文合计上限 8 MiB（JSON 请求上限 24 MiB）",
    ] {
        assert!(import_export_mod.contains(expected), "missing {expected}");
    }
    assert!(!crate::INDEX_HTML.contains("格式与编排不影响原件"));
    assert!(!crate::INDEX_HTML.contains("先用 ziyuan text init"));
    assert!(!crate::INDEX_HTML.contains("ziyuan text new"));
    assert!(!crate::INDEX_HTML.contains("的的"));
    // 写操作都经 text-actions.mjs 的 runAction/api(路径, 体) 走 POST；没有以查询串改状态的路子。
    let text_actions_mod = include_str!("../text-actions.mjs");
    assert!(!text_actions_mod.contains("innerHTML"));
    assert!(text_ctrl_mod.contains("createTextActionDispatcher"));
    for write in [
        "`${base}/zhupi`",
        "`${base}/finalize`",
        "`${base}/reopen`",
        "`${base}/issue`",
    ] {
        assert!(
            text_actions_mod.contains(write),
            "missing in text-actions.mjs: {write}"
        );
    }
    // 译书独立成页，不再埋在实录与驿站中。
    let translation = crate::INDEX_HTML
        .split("id=\"hall-translation\"")
        .nth(1)
        .unwrap()
        .split("id=\"hall-wuying\"")
        .next()
        .unwrap();
    assert!(translation.contains("id=\"text-card\""));
    assert!(!translation.contains("id=\"subscription-panel\""));
}

#[tokio::test]
async fn ordered_upload_preview_and_exact_confirmation() {
    let (base, root) = start("upload-preview", false).await;
    let texts = TextProjects::new(&root);
    let p = texts
        .create(NewProject {
            title: "上传".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Provenance::default(),
        })
        .unwrap();
    let route = format!("/text/{}/import", p.id);
    let preview_route = format!("{route}/preview");
    let mut body = json!({"files": [
        {"name": "second.md", "text": "# 第一章\n\n漢字《かんじ》\n\n<script>alert(1)</script>\n\n# 次章\n\n続き"},
        {"name": "first.txt", "text": "末尾"}
    ], "options": {"parsing": {"ruby": true, "heading_level": 1}, "chapter_titles": []}});
    let (code, _) = call(&base, &preview_route, Some(VIEWER), Some(body.clone())).await;
    assert_eq!(code, 403);
    let (code, preview) = call(&base, &preview_route, Some(TOKEN), Some(body.clone())).await;
    assert_eq!(code, 200, "{preview}");
    assert_eq!(preview["chapters"].as_array().unwrap().len(), 3);
    assert_eq!(preview["chapters"][0]["source_name"], "second.md");
    assert!(
        !preview["chapters"][0]["parsing"]["warnings"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let serialized = preview.to_string();
    assert!(serialized.contains("\"kind\":\"ruby\""));
    assert!(serialized.contains("<script>alert(1)</script>"));
    let (code, unchanged) = call(&base, &format!("/text/{}", p.id), Some(TOKEN), None).await;
    assert_eq!(code, 200);
    assert_eq!(unchanged["project"]["chapters"], 0);
    // The unchanged preview token cannot approve changed source or titles.
    body["fingerprint"] = preview["fingerprint"].clone();
    let mut stale = body.clone();
    stale["files"][0]["text"] = json!("changed");
    let (code, _) = call(&base, &route, Some(TOKEN), Some(stale)).await;
    assert_eq!(code, 400);
    let mut titled = body.clone();
    titled["options"]["chapter_titles"] = json!(["一", "二", "三"]);
    let (code, _) = call(&base, &route, Some(TOKEN), Some(titled.clone())).await;
    assert_eq!(code, 400);
    titled.as_object_mut().unwrap().remove("fingerprint");
    let (code, revised) = call(&base, &preview_route, Some(TOKEN), Some(titled.clone())).await;
    assert_eq!(code, 200, "{revised}");
    titled["fingerprint"] = revised["fingerprint"].clone();
    let (code, _) = call(&base, &route, Some(VIEWER), Some(titled.clone())).await;
    assert_eq!(code, 403);
    let (code, imported) = call(&base, &route, Some(TOKEN), Some(titled.clone())).await;
    assert_eq!(code, 200, "{imported}");
    assert_eq!(imported["chapters"][0]["parsing"]["title"], "一");
    let block = imported["chapters"][0]["blocks"][0]["block_id"]
        .as_str()
        .unwrap();
    let (code, source) = call(
        &base,
        &format!("/text/{}/blocks/{block}", p.id),
        Some(VIEWER),
        None,
    )
    .await;
    assert_eq!(code, 200, "{source}");
    assert!(
        source["source"]
            .to_string()
            .contains("<script>alert(1)</script>")
    );
    assert!(source["source"].to_string().contains("\"kind\":\"ruby\""));
    let (code, _) = call(&base, &route, Some(TOKEN), Some(titled)).await;
    assert_eq!(code, 400);
    let (code, _) = call(
        &base,
        &preview_route,
        Some(TOKEN),
        Some(json!({"files": [{"path": "/etc/passwd"}]})),
    )
    .await;
    assert_eq!(code, 422);
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn selected_references_http_permissions_confirmation_replay_and_snapshot() {
    let (base, root) = start("selected-references", true).await;
    let texts = TextProjects::new(&root);
    let p = texts
        .create(NewProject {
            title: "参考测试".into(),
            source_language: "ja".into(),
            target_language: "zh-CN".into(),
            provenance: Provenance::default(),
        })
        .unwrap();
    let first = root.join("reference.txt");
    let second = root.join("target.txt");
    fs::write(&first, "参考原文。\n").unwrap();
    fs::write(&second, "待译原文。\n").unwrap();
    let p = texts.import(&p.id, &[first, second]).unwrap();
    let source = &p.chapters[0].blocks[0].block_id;
    let target = &p.chapters[1].blocks[0].block_id;
    let mut court = Court::replay(&founding_events(7)).unwrap();
    let text = candidate(&p, source);
    let (events, task) = translate_events(&mut court, &p, source, &text);
    append(&root, &events);
    fs::create_dir_all(root.join(block_dir_rel(&p.id, source))).unwrap();
    fs::write(root.join(output_rel(&p.id, source)), text).unwrap();
    append(
        &root,
        &[CourtEvent::ChangesApplied {
            task,
            skipped: vec![],
        }],
    );
    let mut session = Session::open(EventLog::new(&root)).unwrap();
    session.finalize_translation(&root, &p.id, source).unwrap();
    assert_eq!(
        call(
            &base,
            &format!("/text/references/{}", task.0),
            Some(VIEWER),
            None
        )
        .await
        .0,
        404
    );
    let provider = ziyuan_memory::local::LocalProvider::new();
    session
        .memory_build(&root, &BTreeSet::from([p.id.clone()]), &provider)
        .unwrap();
    let hits = session
        .memory_search(&root, &BTreeSet::new(), &p.id, "参考", 8, &provider)
        .unwrap();
    let record = &hits[0].record;
    let selection =
        json!({"identity": record.identity, "digests": record.digests, "origin": record.origin});
    let request = json!({"selections": [selection], "authorized_projects": []});
    let route = format!("/text/{}/blocks/{target}/references", p.id);
    let preview_route = format!("{route}/preview");
    let issue_route = format!("{route}/issue");
    let body = json!({"kind": "translate", "request": request});
    assert_eq!(
        call(&base, &preview_route, None, Some(body.clone()))
            .await
            .0,
        401
    );
    let (code, mut preview) = call(&base, &preview_route, Some(VIEWER), Some(body.clone())).await;
    assert_eq!(code, 200, "{preview}");
    assert!(preview["prompt"].as_str().unwrap().contains("参考原文。"));
    assert_eq!(preview["references"].as_array().unwrap().len(), 1);
    assert!(preview["bytes"].as_u64().unwrap() <= 8192);
    let mut extra = body.clone();
    extra["text"] = json!("不能信任的客户端文本");
    assert_eq!(
        call(&base, &preview_route, Some(TOKEN), Some(extra))
            .await
            .0,
        422
    );
    let mut extra = body.clone();
    extra["request"]["selections"][0]["source"] = json!("伪造");
    assert_eq!(
        call(&base, &preview_route, Some(TOKEN), Some(extra))
            .await
            .0,
        422
    );
    for kind in ["review", "review_style"] {
        let mut wrong = body.clone();
        wrong["kind"] = json!(kind);
        assert_ne!(
            call(&base, &preview_route, Some(VIEWER), Some(wrong))
                .await
                .0,
            200
        );
    }
    let mut cross = body.clone();
    cross["request"]["authorized_projects"] = json!([p.id]);
    assert_eq!(
        call(&base, &preview_route, Some(VIEWER), Some(cross))
            .await
            .0,
        400
    );
    let mut cross = body.clone();
    cross["request"]["selections"][0]["identity"]["project"] = json!("other");
    assert_eq!(
        call(&base, &preview_route, Some(VIEWER), Some(cross))
            .await
            .0,
        400
    );
    let old_confirmation = json!({"kind": "translate", "submission": {
        "request": request, "fingerprint": preview["fingerprint"], "submission": "web-stale-materials"
    }});
    let (code, changed) = call(
        &base,
        &format!("/text/{}/blocks/{target}/zhupi", p.id),
        Some(TOKEN),
        Some(json!({"paragraph": p.chapters[1].blocks[0].paragraphs[0].id, "text": "预览后更新朱批"})),
    ).await;
    assert_eq!(code, 200, "{changed}");
    assert_eq!(
        call(&base, &issue_route, Some(TOKEN), Some(old_confirmation))
            .await
            .0,
        400
    );
    let (code, fresh) = call(&base, &preview_route, Some(VIEWER), Some(body)).await;
    assert_eq!(code, 200, "{fresh}");
    assert_ne!(fresh["fingerprint"], preview["fingerprint"]);
    preview = fresh;
    let submission = json!({"kind": "translate", "submission": {
        "request": request, "fingerprint": preview["fingerprint"], "submission": "web-confirmation-1"
    }});
    assert_eq!(
        call(&base, &issue_route, Some(VIEWER), Some(submission.clone()))
            .await
            .0,
        403
    );
    let mut stale = submission.clone();
    stale["submission"]["fingerprint"] = json!("stale");
    assert_eq!(
        call(&base, &issue_route, Some(TOKEN), Some(stale)).await.0,
        400
    );
    let (code, issued) = call(&base, &issue_route, Some(TOKEN), Some(submission.clone())).await;
    assert_eq!(code, 200, "{issued}");
    let (code, replay) = call(&base, &issue_route, Some(TOKEN), Some(submission.clone())).await;
    assert_eq!(code, 200, "{replay}");
    assert_eq!(replay, issued);
    let task = issued["tasks"][0].as_u64().unwrap();
    let snapshot_route = format!("/text/references/{task}");
    assert_eq!(call(&base, &snapshot_route, None, None).await.0, 401);
    let (code, view) = call(&base, &snapshot_route, Some(VIEWER), None).await;
    assert_eq!(code, 200, "{view}");
    assert_eq!(view["snapshot"], preview);
    assert_eq!(view["current"], json!(true));
    let mut session = Session::open(EventLog::new(&root)).unwrap();
    session
        .reopen_translation(&root, &p.id, source, "版本变动")
        .unwrap();
    let (code, view) = call(&base, &snapshot_route, Some(VIEWER), None).await;
    assert_eq!(code, 200, "{view}");
    assert_eq!(view["snapshot"], preview);
    assert_eq!(view["current"], json!(false));
    assert!(view["reason"].is_string());
    assert_eq!(
        call(&base, &issue_route, Some(TOKEN), Some(submission))
            .await
            .1,
        issued
    );
    fs::remove_dir_all(root).unwrap();
}
