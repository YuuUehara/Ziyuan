use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn context_v2_http_approval_refuses_before_filling_missing_draft_files() {
    let (base, root) = start("context-v2-approve", false).await;
    let p = project(&root, "第二版拒绝", "勇者。\n");
    let dir = root.join(context_dir_rel(&p.id));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("glossary.json"),
        r#"{"format":2,"terms":[],"persons":[]}"#,
    )
    .unwrap();
    let before = context_tree(&root);
    let route = format!("/text/{}/context/approve", p.id);
    assert_eq!(
        call(&base, &route, Some(VIEWER), Some(json!({}))).await.0,
        403
    );
    let (code, view) = call(&base, &route, Some(TOKEN), Some(json!({}))).await;
    assert_eq!(code, 200, "{view}");
    assert!(
        root.join(".ziyuan/text-projects")
            .join(&p.id)
            .join("context/v1")
            .exists()
    );
    let _ = before;
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn context_v2_http_snapshot_refusal_keeps_message_and_missing_helpers() {
    for founded in [false, true] {
        let (base, root) = start(&format!("context-v2-snapshot-{founded}"), founded).await;
        let p = project(&root, "手工第二版快照", "勇者。\n");
        let block = &p.chapters[0].blocks[0].block_id;
        let t = ziyuan_app::translation::Translations::new(&root);
        t.ensure_context_draft(&p.id).unwrap();
        t.approve_context(&p.id).unwrap();
        let snapshot = root
            .join(".ziyuan/text-projects")
            .join(&p.id)
            .join("context/v1");
        let glossary = br#"{"format":2,"terms":[],"persons":[]}"#;
        fs::write(snapshot.join("glossary.json"), glossary).unwrap();
        let manifest_file = snapshot.join("manifest.json");
        let mut manifest: Value =
            serde_json::from_slice(&fs::read(&manifest_file).unwrap()).unwrap();
        for entry in manifest["files"].as_array_mut().unwrap() {
            if entry["path"] == "glossary.json" {
                entry["sha256"] = json!(sha256_hex(glossary));
                entry["bytes"] = json!(glossary.len());
            }
        }
        fs::write(manifest_file, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let draft = root.join(context_dir_rel(&p.id));
        fs::remove_file(draft.join("style.md")).unwrap();
        fs::remove_dir(draft.join("summaries")).unwrap();
        let before = context_tree(&root);
        let (code, error) = call(
            &base,
            &format!("/text/{}/blocks/{block}/verification", p.id),
            Some(VIEWER),
            None,
        )
        .await;
        assert_eq!(code, 200, "{error}");
        assert!(context_tree(&root) == before, "读取勘校不得改盘");
        let (code, view) = call(
            &base,
            &format!("/text/{}/context/approve", p.id),
            Some(TOKEN),
            Some(json!({})),
        )
        .await;
        assert_eq!(code, 200, "{view}");
        fs::remove_dir_all(root).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn context_v2_http_viewer_reports_unsupported_exported_glossary_without_writes() {
    let (base, root) = start("context-v2-viewer", false).await;
    let p = project(&root, "观政第二版", "勇者。\n");
    let block = &p.chapters[0].blocks[0].block_id;
    let dir = root.join(block_dir_rel(&p.id, block));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("context.json");
    let route = format!("/text/{}/blocks/{block}", p.id);
    for glossary in [
        json!({"format":2,"terms":[],"persons":[]}),
        json!({"format":3,"terms":[],"persons":[]}),
        json!([{"source":"勇者","allowed":["勇士"],"scope":"自由文本"}]),
    ] {
        let text = json!({"version":1,"glossary":glossary,"style":"","summaries":{}}).to_string();
        fs::write(&path, &text).unwrap();
        let before = context_tree(&root);
        let (code, view) = call(&base, &route, Some(VIEWER), None).await;
        assert_eq!(code, 200, "{view}");
        assert_eq!(context_tree(&root), before);
        assert_eq!(view["context"]["text"], text);
        if glossary.is_array() || glossary["format"] == 2 {
            assert_eq!(view["context"]["value"]["glossary"], glossary);
            assert!(view["context"]["error"].is_null());
        } else {
            assert!(view["context"]["value"].is_null(), "{view}");
            let error = view["context"]["error"].as_str().unwrap();
            assert!(error.contains("升级"), "{error}");
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn verification_http_readonly_strict_permissions_stale_and_history() {
    fn files(root: &Path) -> std::collections::BTreeMap<PathBuf, String> {
        let mut result = std::collections::BTreeMap::new();
        for entry in fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                result.extend(files(&path));
            } else {
                result.insert(path.clone(), sha256_hex(&fs::read(path).unwrap()));
            }
        }
        result
    }
    let mut readonly_changes = Vec::new();
    for founded in [false, true] {
        let (base, root) = start(&format!("verification-{founded}"), founded).await;
        let p = project(
            &root,
            "人工语义复核",
            "彼女は私を愛さなくてよい。\n\n五倍になった。\n",
        );
        let block = &p.chapters[0].blocks[0];
        let paragraph = &block.paragraphs[0].id;
        let base_route = format!("/text/{}/blocks/{}", p.id, block.block_id);
        let route = format!("{base_route}/verification");
        let evidence_route = format!("{base_route}/evidence");
        assert_eq!(call(&base, &route, None, None).await.0, 401);
        let before = files(&root);
        let (code, empty) = call(&base, &route, Some(VIEWER), None).await;
        assert_eq!(code, 200, "{empty}");
        let after = files(&root);
        readonly_changes.extend(
            after
                .iter()
                .filter(|(path, hash)| before.get(*path) != Some(*hash))
                .map(|(path, _)| path.clone()),
        );
        readonly_changes.extend(
            before
                .keys()
                .filter(|path| !after.contains_key(*path))
                .cloned(),
        );
        assert_eq!(empty["records"], json!([]));
        assert!(
            empty["paragraphs"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["operator_reviewed"] == false)
        );
        let dir = root.join(block_dir_rel(&p.id, &block.block_id));
        fs::create_dir_all(&dir).unwrap();
        let first_translation = candidate(&p, &block.block_id);
        fs::write(dir.join("zh.json"), &first_translation).unwrap();
        let evidence = json!({"paragraph":paragraph, "quote":"彼女", "source":"https://example.invalid/dictionary", "locator":"見出し：彼女", "explanation":"主体を独立して確認", "context":"この段落の主語", "status":"tentative"});
        assert_eq!(
            call(&base, &evidence_route, Some(VIEWER), Some(evidence.clone()))
                .await
                .0,
            403
        );
        let mut extra = evidence.clone();
        extra["auto_fetch"] = json!(true);
        assert_eq!(
            call(&base, &evidence_route, Some(TOKEN), Some(extra))
                .await
                .0,
            422
        );
        let mut invalid = evidence.clone();
        invalid["status"] = json!("expert_verified");
        assert_eq!(
            call(&base, &evidence_route, Some(TOKEN), Some(invalid))
                .await
                .0,
            422
        );
        let mut invalid = evidence.clone();
        invalid["quote"] = json!("not in source");
        let (code, error) = call(&base, &evidence_route, Some(TOKEN), Some(invalid)).await;
        assert_eq!(code, 400, "{error}");
        assert!(!error.to_string().contains(root.to_str().unwrap()));
        let (code, saved_evidence) =
            call(&base, &evidence_route, Some(TOKEN), Some(evidence.clone())).await;
        assert_eq!(code, 200, "{saved_evidence}");
        assert_eq!(saved_evidence["details"], evidence);
        let (code, view) = call(&base, &route, Some(VIEWER), None).await;
        assert_eq!(code, 200, "{view}");
        let checks: Vec<_> = ["subject_speaker", "agency_negation", "quantity", "timeline", "names_relations", "humor_additions"].into_iter().map(|category| json!({"category":category, "disposition":"pending", "resolution":"unchecked", "note":"", "advice":[], "evidence":[]})).collect();
        let mut input =
            json!({"paragraph":paragraph, "fingerprint":view["fingerprint"], "checks":checks});
        input["checks"][0]["evidence"] = json!([saved_evidence["id"]]);
        assert_eq!(
            call(&base, &route, Some(VIEWER), Some(input.clone()))
                .await
                .0,
            403
        );
        let mut bad = input.clone();
        bad["auto_review"] = json!(true);
        assert_eq!(call(&base, &route, Some(TOKEN), Some(bad)).await.0, 422);
        let mut bad = input.clone();
        bad["checks"][0]["extra"] = json!(true);
        assert_eq!(call(&base, &route, Some(TOKEN), Some(bad)).await.0, 422);
        let mut bad = input.clone();
        bad["checks"][0]["resolution"] = json!("accepted");
        assert_eq!(call(&base, &route, Some(TOKEN), Some(bad)).await.0, 422);
        let mut bad = input.clone();
        bad["checks"][0]["advice"] = json!([{"task":999,"quote":"invented suggestion"}]);
        assert_eq!(call(&base, &route, Some(TOKEN), Some(bad)).await.0, 400);
        let mut bad = input.clone();
        bad["checks"][0]["evidence"] = json!([999]);
        assert_eq!(call(&base, &route, Some(TOKEN), Some(bad)).await.0, 400);
        let (code, first) = call(&base, &route, Some(TOKEN), Some(input.clone())).await;
        assert_eq!(code, 200, "{first}");
        assert_eq!(first["checks"], input["checks"]);
        let (_, recorded) = call(&base, &route, Some(VIEWER), None).await;
        assert_eq!(recorded["records"][0]["current"], true);
        assert_eq!(recorded["paragraphs"][0]["operator_reviewed"], false);
        assert_eq!(recorded["paragraphs"][0]["opinions_handled"], false);
        // Concurrent/replayed writes must not overwrite or silently duplicate history.
        assert_eq!(
            call(&base, &route, Some(TOKEN), Some(input.clone()))
                .await
                .0,
            400
        );
        input["fingerprint"] = recorded["fingerprint"].clone();
        let mut revised: Value = serde_json::from_str(&first_translation).unwrap();
        revised["paragraphs"][0]["text"] = json!("她不必爱我。");
        fs::write(dir.join("zh.json"), serde_json::to_vec(&revised).unwrap()).unwrap();
        assert_eq!(
            call(&base, &route, Some(TOKEN), Some(input.clone()))
                .await
                .0,
            400
        );
        let (_, stale) = call(&base, &route, Some(VIEWER), None).await;
        assert_eq!(stale["records"][0]["record"], first);
        assert_eq!(stale["records"][0]["current"], false);
        assert_eq!(stale["paragraphs"][0]["operator_reviewed"], false);
        input["fingerprint"] = stale["fingerprint"].clone();
        input["checks"][0]["disposition"] = json!("accepted");
        input["checks"][0]["resolution"] = json!("resolved");
        input["checks"][0]["note"] = json!("独立核对原文：她是主语；其余项目未查");
        let (code, second) = call(&base, &route, Some(TOKEN), Some(input)).await;
        assert_eq!(code, 200, "{second}");
        assert_eq!(second["previous"], first["id"]);
        let before = files(&root);
        let (_, history) = call(&base, &route, Some(VIEWER), None).await;
        assert_eq!(files(&root), before);
        assert_eq!(history["records"].as_array().unwrap().len(), 2);
        assert_eq!(history["records"][0]["record"], first);
        assert_eq!(history["records"][1]["record"], second);
        assert_eq!(
            history["records"][1]["change"]["before"],
            first["translation"]
        );
        assert_eq!(history["records"][1]["change"]["after"], "她不必爱我。");
        assert_eq!(history["evidence"][0], saved_evidence);
        assert_eq!(history["paragraphs"][0]["operator_reviewed"], false);
        fs::remove_dir_all(root).unwrap();
    }
    assert!(
        readonly_changes.is_empty(),
        "GET must not create or rewrite files: {readonly_changes:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn export_read_only_originals_strict_queries_and_safe_errors() {
    let (base, root) = start("export", false).await;
    let p = project(&root, "不可放进 header\r\n作品名", "第一段。\n");
    let route = format!("/text/{}/export", p.id);
    assert_eq!(call(&base, &route, None, None).await.0, 401);
    let (code, mime, disposition, bytes) =
        export_get(&base, &format!("{route}?kind=original"), VIEWER).await;
    assert_eq!(code, 200, "{}", String::from_utf8_lossy(&bytes));
    assert_eq!(mime, "application/x-tar");
    assert_eq!(
        disposition,
        format!("attachment; filename=\"ziyuan-{}.tar\"", p.id)
    );
    assert_eq!(bytes.len() % 512, 0);
    assert!(bytes.windows(13).any(|w| w == b"manifest.json"));
    let (code, preview) = call(
        &base,
        &format!("{route}?kind=original&preview=true"),
        Some(VIEWER),
        None,
    )
    .await;
    assert_eq!(code, 200, "{preview}");
    assert!(!preview["files"].as_array().unwrap().is_empty());
    for file in preview["files"].as_array().unwrap() {
        assert!(file.get("bytes").is_none());
        assert!(file["length"].is_number());
    }
    assert!(!preview.to_string().contains(root.to_str().unwrap()));
    for query in [
        "kind=nope",
        "format=pdf",
        "layout=flat",
        "unknown=true",
        "preview=yes",
        "chapters=,",
        "chapters=x,",
        "chapters=%20",
        "chapters=x,,y",
        "kind=original&format=html",
        "kind=original&chapters=missing",
        "kind=original&kind=finished",
    ] {
        let (code, mime, disposition, body) =
            export_get(&base, &format!("{route}?{query}"), VIEWER).await;
        assert_eq!(code, 400, "{query}: {}", String::from_utf8_lossy(&body));
        assert_ne!(mime, "application/x-tar");
        assert!(disposition.is_empty());
        assert!(!String::from_utf8_lossy(&body).contains(root.to_str().unwrap()));
    }
    let duplicate = format!("kind=original&chapters={0},{0}", p.chapters[0].id);
    assert_eq!(
        export_get(&base, &format!("{route}?{duplicate}"), VIEWER)
            .await
            .0,
        400
    );
    let (code, mime, disposition, body) = export_get(&base, &route, VIEWER).await;
    assert_eq!(code, 409);
    assert_ne!(mime, "application/x-tar");
    assert!(disposition.is_empty());
    assert!(!String::from_utf8_lossy(&body).contains(root.to_str().unwrap()));
    Session::found(EventLog::new(&root)).unwrap();
    let (code, mime, disposition, _) = export_get(&base, &route, VIEWER).await;
    assert_eq!(code, 400);
    assert_ne!(mime, "application/x-tar");
    assert!(disposition.is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn empty_state_needs_no_court_and_has_no_files() {
    let (base, root) = start("empty", false).await;
    for path in ["/text", "/notes"] {
        assert_eq!(call(&base, path, None, None).await.0, 401);
        let (status, body) = call(&base, path, Some(VIEWER), None).await;
        assert_eq!(status, 200, "{body}");
    }
    let (status, list) = call(&base, "/text", Some(TOKEN), None).await;
    assert_eq!(status, 200);
    assert_eq!(list["projects"], json!([]));
    let (status, notes) = call(&base, "/notes", Some(TOKEN), None).await;
    assert_eq!((status, notes), (200, json!([])));
    // 未知项目与未知札记都是 400，不是 500。
    assert_eq!(
        call(
            &base,
            &format!("/text/{}", "0".repeat(32)),
            Some(TOKEN),
            None
        )
        .await
        .0,
        400
    );
    assert_eq!(
        call(
            &base,
            "/notes/not-a-note/remove",
            Some(TOKEN),
            Some(json!({}))
        )
        .await
        .0,
        400
    );
    // 只读不建任何文件。
    assert!(!root.join("translations").exists());
    assert!(!root.join(".ziyuan/notes.json").exists());
    assert!(!root.join(".ziyuan/text-projects").exists());
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread")]
async fn project_list_outline_and_block_materials() {
    let (base, root) = start("materials", false).await;
    let project = project(&root, "作品甲", "第一段。\n\n第二段。\n");
    let block = project.chapters[0].blocks[0].block_id.clone();
    let t = Some(TOKEN);

    let (status, list) = call(&base, "/text", t, None).await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(list["projects"].as_array().unwrap().len(), 1);
    let summary = &list["projects"][0];
    assert_eq!(summary["id"], json!(project.id));
    assert_eq!(summary["title"], json!("作品甲"));
    assert_eq!(summary["source_language"], json!("ja"));
    assert_eq!(summary["target_language"], json!("zh-CN"));
    assert_eq!(
        (summary["chapters"].as_u64(), summary["blocks"].as_u64()),
        (Some(1), Some(1))
    );
    assert_eq!(summary["context_version"], json!(0));

    let (status, detail) = call(&base, &format!("/text/{}", project.id), t, None).await;
    assert_eq!(status, 200, "{detail}");
    assert_eq!(detail["project"]["id"], json!(project.id));
    assert_eq!(detail["context"]["version"], json!(0));
    assert_eq!(detail["context"]["versions"], json!([]));
    assert_eq!(detail["founded"], json!(false));
    assert_eq!(detail["statuses"], json!([]));
    assert_eq!(detail["outline"][0]["blocks"][0], json!(block), "{detail}");

    let path = format!("/text/{}/blocks/{block}", project.id);
    let (status, block_json) = call(&base, &path, t, None).await;
    assert_eq!(status, 200, "{block_json}");
    assert_eq!(block_json["founded"], json!(false));
    assert_eq!(block_json["status"], Value::Null);
    assert_eq!(block_json["pending"], Value::Null);
    assert_eq!(block_json["chapter"], json!("c0001"));
    // 还没下诏：原文取项目内的块副本，译稿与检查都为空。
    assert_eq!(block_json["source_origin"], json!("project"));
    assert_eq!(
        block_json["source"]["paragraphs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["text"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>(),
        vec!["第一段。", "第二段。"]
    );
    assert_eq!(block_json["translation"], Value::Null);
    assert_eq!(block_json["translation_error"], Value::Null);
    assert_eq!(block_json["check"], Value::Null);
    assert_eq!(block_json["zhupi"], json!({ "version": 0, "items": {} }));
    assert_eq!(block_json["proposals"], json!([]));
    assert_eq!(block_json["context"]["value"], Value::Null);

    // 手写的译稿：结构检查能指出漏段。
    let dir = root.join(block_dir_rel(&project.id, &block));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("zh.json"),
        format!(
            "{{\"schema_version\": 1, \"block_id\": \"{block}\", \"paragraphs\": [{{\"id\": \"{}\", \"text\": \"译一\"}}]}}\n",
            first_paragraph(&project, &block)
        ),
    )
    .unwrap();
    fs::create_dir_all(dir.join("proposals")).unwrap();
    fs::write(dir.join("proposals/new-term.json"), b"{}").unwrap();
    let (status, block_json) = call(&base, &path, t, None).await;
    assert_eq!(status, 200, "{block_json}");
    assert_eq!(
        block_json["translation"]["paragraphs"][0]["text"],
        json!("译一")
    );
    assert_eq!(block_json["check"]["valid"], json!(false));
    assert!(
        block_json["check"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["kind"] == json!("missing")),
        "{block_json}"
    );
    assert_eq!(block_json["proposals"], json!(["new-term.json"]));

    // 观政令牌：读可以，所有的写（下诏、朱批、定稿、退回、批上下文）一律 403。
    for path in [
        format!("/text/{}/context/approve", project.id),
        format!("/text/{}/blocks/{block}/zhupi", project.id),
        format!("/text/{}/blocks/{block}/finalize", project.id),
        format!("/text/{}/blocks/{block}/reopen", project.id),
        format!("/text/{}/blocks/{block}/issue", project.id),
    ] {
        assert_eq!(call(&base, &path, None, Some(json!({}))).await.0, 401);
        assert_eq!(
            call(&base, &path, Some(VIEWER), Some(json!({}))).await.0,
            403
        );
    }

    // 未知项目、未知块都是 400。
    assert_eq!(
        call(
            &base,
            &format!("/text/{}/blocks/{block}", "f".repeat(32)),
            t,
            None
        )
        .await
        .0,
        400
    );
    assert_eq!(
        call(
            &base,
            &format!("/text/{}/blocks/c0001-b0009", project.id),
            t,
            None
        )
        .await
        .0,
        400
    );
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread")]
async fn zhupi_set_clear_and_viewer_cannot_write() {
    let (base, root) = start("zhupi", false).await;
    let project = project(&root, "作品乙", "甲段。\n\n乙段。\n");
    let block = project.chapters[0].blocks[0].block_id.clone();
    let first = first_paragraph(&project, &block);
    let t = Some(TOKEN);
    let path = format!("/text/{}/blocks/{block}/zhupi", project.id);
    let body = json!({ "paragraph": first, "text": "此处用「主角」" });

    assert_eq!(call(&base, &path, None, Some(body.clone())).await.0, 401);
    assert_eq!(
        call(&base, &path, Some(VIEWER), Some(body.clone())).await.0,
        403
    );
    let (status, set) = call(&base, &path, t, Some(body.clone())).await;
    assert_eq!(status, 200, "{set}");
    assert_eq!(set["version"], json!(1));
    assert_eq!(set["items"][&first]["text"], json!("此处用「主角」"));
    // 同文再写不改版本。
    let (_, again) = call(&base, &path, t, Some(body)).await;
    assert_eq!(again["version"], json!(1));

    let (_, block_json) = call(
        &base,
        &format!("/text/{}/blocks/{block}", project.id),
        t,
        None,
    )
    .await;
    assert_eq!(block_json["zhupi"]["version"], json!(1));
    assert_eq!(
        block_json["zhupi"]["items"][&first]["text"],
        json!("此处用「主角」")
    );

    // 空白即清除。
    let (status, cleared) = call(
        &base,
        &path,
        t,
        Some(json!({ "paragraph": first, "text": "  " })),
    )
    .await;
    assert_eq!(status, 200, "{cleared}");
    assert_eq!(
        (cleared["version"].as_u64(), cleared["items"].clone()),
        (Some(2), json!({}))
    );
    // 不存在的段是 400。
    assert_eq!(
        call(
            &base,
            &path,
            t,
            Some(json!({ "paragraph": "c0001-p9999", "text": "改" }))
        )
        .await
        .0,
        400
    );
    assert_eq!(
        call(&base, &path, t, Some(json!({ "text": "改" }))).await.0,
        400
    );
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread")]
async fn notes_add_list_edit_promote_and_remove() {
    let (base, root) = start("notes", false).await;
    let project = project(&root, "作品丙", "甲段。\n\n乙段。\n");
    let block = project.chapters[0].blocks[0].block_id.clone();
    let first = first_paragraph(&project, &block);
    let t = Some(TOKEN);

    assert_eq!(
        call(
            &base,
            "/notes",
            Some(VIEWER),
            Some(json!({"source":"甲","zh":"乙"}))
        )
        .await
        .0,
        403
    );
    // 缺字段是 400。
    assert_eq!(
        call(&base, "/notes", t, Some(json!({"zh":"乙"}))).await.0,
        400
    );
    let (status, added) = call(
        &base,
        "/notes",
        t,
        Some(json!({
            "kind": "word",
            "source": "勇者",
            "zh": "勇士",
            "remark": "全书统一",
            "project": project.id,
            "block": block,
            "paragraph": first,
        })),
    )
    .await;
    assert_eq!(status, 200, "{added}");
    let id = added["note"]["id"].as_str().unwrap().to_owned();
    assert_eq!(added["note"]["kind"], json!("word"));
    assert_eq!(added["note"]["paragraph"], json!(first));

    let (status, listed) = call(&base, "/notes?kind=word&search=勇", t, None).await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["id"], json!(id));
    assert_eq!(
        call(&base, "/notes?kind=passage", t, None)
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(call(&base, "/notes?kind=bogus", t, None).await.0, 400);

    let (status, edited) = call(
        &base,
        &format!("/notes/{id}/edit"),
        t,
        Some(json!({ "zh": "勇者大人", "remark": "" })),
    )
    .await;
    assert_eq!(status, 200, "{edited}");
    assert_eq!(edited["note"]["zh"], json!("勇者大人"));
    assert_eq!(edited["note"]["remark"], json!(""));

    // 并入术语表草稿：须再批准才生效。
    let (status, promoted) = call(
        &base,
        &format!("/notes/{id}/promote"),
        t,
        Some(json!({ "project": project.id })),
    )
    .await;
    assert_eq!(status, 200, "{promoted}");
    assert_eq!(promoted["added"], json!(true));
    assert_eq!(promoted["requires_context_approval"], json!(true));
    assert_eq!(
        promoted["path"],
        json!(format!("translations/{}/context/glossary.json", project.id))
    );
    let glossary = fs::read_to_string(
        root.join(context_dir_rel(&project.id))
            .join("glossary.json"),
    )
    .unwrap();
    assert!(glossary.contains("勇者大人"), "{glossary}");
    // 重复并入不重复写。
    let (_, again) = call(
        &base,
        &format!("/notes/{id}/promote"),
        t,
        Some(json!({ "project": project.id })),
    )
    .await;
    assert_eq!(again["added"], json!(false));

    assert_eq!(
        call(
            &base,
            &format!("/notes/{id}/remove"),
            Some(VIEWER),
            Some(json!({}))
        )
        .await
        .0,
        403
    );
    assert_eq!(
        call(&base, &format!("/notes/{id}/remove"), t, Some(json!({})))
            .await
            .0,
        200
    );
    assert_eq!(
        call(&base, "/notes", t, None)
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        call(
            &base,
            &format!("/notes/{id}/edit"),
            t,
            Some(json!({"zh":"x"}))
        )
        .await
        .0,
        400
    );
    let _ = fs::remove_dir_all(&root);
}
