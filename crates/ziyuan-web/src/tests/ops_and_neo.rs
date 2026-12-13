use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn revert_endpoint_allows_viewer_preview_forbids_viewer_post_and_reverts_cleanly() {
    let (base, root) = start("revert").await;
    let t = Some(TOKEN);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.rs"), "fn old() {}\n").unwrap();

    // 下诏、准奏落盘 src/a.rs -> fn new() {}
    {
        let mut s = Session::open(EventLog::new(&root)).unwrap();
        let mut seal = Seal::default();
        seal.capabilities.insert(ziyuan_core::Capability::WriteFile);
        let edict = s.issue(Department::Works, "改 a.rs".into(), seal).unwrap();
        let worker = s.court().route(&edict).unwrap().worker;
        let task = edict.id;
        let mut log = EventLog::new(&root);
        let expected = log.load().unwrap().len();
        log.append(
            expected,
            &[
                CourtEvent::TaskAssigned {
                    task,
                    worker,
                    model: None,
                },
                CourtEvent::ChangesProposed {
                    task,
                    changes: vec![FileChange {
                        path: "src/a.rs".into(),
                        before: Some("fn old() {}\n".into()),
                        after: "fn new() {}\n".into(),
                        deleted: false,
                    }],
                },
                CourtEvent::TaskCompleted {
                    task,
                    worker,
                    summary: "完成".into(),
                },
            ],
        )
        .unwrap();
        s.apply_changes(task, &root, Vec::new()).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(root.join("src/a.rs")).unwrap(),
        "fn new() {}\n"
    );

    // 观政令牌可 GET 预览，但 POST 执行返回 403
    let (status, preview) = call(&base, "/tasks/1/changes/revert", Some(VIEWER), None).await;
    assert_eq!(status, 200, "{preview}");
    assert_eq!(preview["safe"], true);
    assert_eq!(preview["files"][0]["path"], "src/a.rs");
    assert_eq!(preview["files"][0]["action"], "restore");
    assert_eq!(preview["files"][0]["status"], "ready");
    let version = preview["version"].as_str().unwrap().to_owned();

    let (status, _) = call(
        &base,
        "/tasks/1/changes/revert",
        Some(VIEWER),
        Some(json!({ "version": version })),
    )
    .await;
    assert_eq!(status, 403);

    // 错误 version 返回 409 且不改磁盘
    let (status, _) = call(
        &base,
        "/tasks/1/changes/revert",
        t,
        Some(json!({ "version": "sha256:stale" })),
    )
    .await;
    assert_eq!(status, 409);
    assert_eq!(
        std::fs::read_to_string(root.join("src/a.rs")).unwrap(),
        "fn new() {}\n"
    );

    // 皇帝令牌带正确 version 安全回滚
    let (status, done) = call(
        &base,
        "/tasks/1/changes/revert",
        t,
        Some(json!({ "version": version })),
    )
    .await;
    assert_eq!(status, 200, "{done}");
    assert_eq!(done["reverted"], 1);
    assert_eq!(done["skipped"], 0);
    assert_eq!(
        std::fs::read_to_string(root.join("src/a.rs")).unwrap(),
        "fn old() {}\n"
    );

    // 再次回滚幂等跳过
    let (status, again) = call(&base, "/tasks/1/changes/revert", t, Some(json!({}))).await;
    assert_eq!(status, 200, "{again}");
    assert_eq!(again["reverted"], 0);
    assert_eq!(again["skipped"], 1);

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn sse_forward_emits_live_tool_progress_events() {
    let root = std::env::temp_dir().join(format!("ziyuan-web-tool-sse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let app = app_state(
        Config {
            root: root.clone(),
            backend: Arc::new(ziyuan_runtime::DemoBackend),
            limits: Limits {
                max_concurrent: 2,
                timeout: Duration::from_secs(10),
            },
            token: TOKEN.into(),
            viewer_token: None,
            github: None,
            model_profiles: Vec::new(),
        },
        crate::subscriptions::Service::new(root.clone()),
    );
    let mut rx = app.0.events.subscribe();
    crate::run::forward(
        &app,
        ziyuan_app::RunUpdate::ToolStarted {
            task: TaskId(7),
            step: 2,
            tool: "run_tests",
            summary: "unit",
        },
    );
    crate::run::forward(
        &app,
        ziyuan_app::RunUpdate::ToolFinished {
            task: TaskId(7),
            step: 2,
            tool: "run_tests",
            ok: true,
            duration_ms: 850,
        },
    );
    let (ev1, data1) = rx.try_recv().unwrap();
    assert_eq!(ev1, "tool");
    let v1: Value = serde_json::from_str(&data1).unwrap();
    assert_eq!(
        v1,
        json!({ "task": 7, "phase": "started", "step": 2, "tool": "run_tests", "summary": "unit" })
    );
    let (ev2, data2) = rx.try_recv().unwrap();
    assert_eq!(ev2, "tool");
    let v2: Value = serde_json::from_str(&data2).unwrap();
    assert_eq!(
        v2,
        json!({ "task": 7, "phase": "finished", "step": 2, "tool": "run_tests", "ok": true, "duration_ms": 850 })
    );
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test(flavor = "multi_thread")]
async fn follow_up_api_issues_read_only_task_and_blocks_viewer() {
    let (base, root) = start("follow-up-api").await;
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "pub fn v() -> u32 { 1 }\n").unwrap();

    let (status, issued) = call(
        &base,
        "/edicts",
        Some(TOKEN),
        Some(json!({
            "department": "works",
            "text": "实现 v()",
            "scope": ["src"],
            "tools": ["read_file", "write_file", "run_tests"],
            "run": false
        })),
    )
    .await;
    assert_eq!(status, 200, "{issued}");
    let id = issued["id"].as_u64().unwrap();

    // 直接通过事件簿完成该诏令，检验 follow_up_draft 与 POST /tasks/{id}/follow-up。
    let session = Session::open(EventLog::new(&root)).unwrap();
    let worker = session.court().agents().next().unwrap().id;
    let mut log = EventLog::new(&root);
    let expected = log.load().unwrap().len();
    log.append(
        expected,
        &[
            CourtEvent::TaskAssigned {
                task: TaskId(id),
                worker,
                model: None,
            },
            CourtEvent::TaskCompleted {
                task: TaskId(id),
                worker,
                summary: "已完成初版实现。".into(),
            },
        ],
    )
    .unwrap();

    let (status, state) = call(&base, "/state", Some(TOKEN), None).await;
    assert_eq!(status, 200);
    let prior = state["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .unwrap();
    assert!(prior["follow_up_draft"].is_object(), "{prior}");

    // 观政令牌不得发起续问。
    let (status, _) = call(
        &base,
        &format!("/tasks/{id}/follow-up"),
        Some(VIEWER),
        Some(json!({ "question": "检查边界条件" })),
    )
    .await;
    assert_eq!(status, 403);

    // 皇帝令牌发起续问，应强制剥离写/测权限。
    let (status, created) = call(
        &base,
        &format!("/tasks/{id}/follow-up"),
        Some(TOKEN),
        Some(json!({
            "department": "rites",
            "scope": ["src"],
            "question": "核查文档是否同步"
        })),
    )
    .await;
    assert_eq!(status, 200, "{created}");
    assert_eq!(created["department"], "rites");
    assert_eq!(created["scope"], json!(["src"]));
    let new_id = created["id"].as_u64().unwrap();

    let session = Session::open(EventLog::new(&root)).unwrap();
    let follow = session.court().task(TaskId(new_id)).unwrap();
    assert_eq!(follow.edict.department, Department::Rites);
    assert!(
        !follow
            .edict
            .seal
            .capabilities
            .contains(&ziyuan_core::Capability::WriteFile)
    );
    assert!(
        !follow
            .edict
            .seal
            .capabilities
            .contains(&ziyuan_core::Capability::RunTests)
    );
    assert!(
        follow
            .edict
            .seal
            .capabilities
            .contains(&ziyuan_core::Capability::ReadFile)
    );
    assert!(
        follow
            .edict
            .seal
            .capabilities
            .contains(&ziyuan_core::Capability::SearchCode)
    );

    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn duzhi_export_endpoint_serves_csv_with_bom_and_json_for_viewer() {
    let (base, root) = start("duzhi-export-api").await;

    let mut session = Session::open(EventLog::new(&root)).unwrap();
    let edict = session
        .issue(Department::Works, "查度支导出".into(), Seal::default())
        .unwrap();
    let worker = session.court().agents().next().unwrap().id;
    let mut log = EventLog::new(&root);
    let expected = log.load().unwrap().len();
    log.append(
        expected,
        &[
            CourtEvent::TaskAssigned {
                task: edict.id,
                worker,
                model: Some("test-model".into()),
            },
            CourtEvent::ModelUsage {
                task: edict.id,
                usage: TokenUsage::with_cache(800, 200, 300, 50),
                trace: None,
            },
        ],
    )
    .unwrap();

    let fetch_raw = |url: String, token: &'static str| async move {
        tokio::task::spawn_blocking(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();
            let mut resp = agent
                .get(&url)
                .header("Authorization", &format!("Bearer {token}"))
                .call()
                .unwrap();
            let status = resp.status().as_u16();
            let ct = resp
                .headers()
                .get("content-type")
                .map(|v| v.to_str().unwrap().to_owned());
            let cd = resp
                .headers()
                .get("content-disposition")
                .map(|v| v.to_str().unwrap().to_owned());
            let body = resp.body_mut().read_to_string().unwrap();
            (status, ct, cd, body)
        })
        .await
        .unwrap()
    };

    // 观政令牌也可下载 CSV（带 BOM）与 JSON。
    let (status, ct, cd, csv) =
        fetch_raw(format!("{base}/api/duzhi/export?format=csv&bom=1"), VIEWER).await;
    assert_eq!(status, 200);
    assert_eq!(ct.as_deref(), Some("text/csv; charset=utf-8"));
    assert!(cd.as_deref().unwrap_or("").contains("duzhi-report.csv"));
    assert!(csv.starts_with('\u{feff}'));
    assert!(csv.contains("总计,全部用量,1000"), "{csv}");
    assert!(csv.contains("模型,test-model,1000"), "{csv}");

    let (status, ct, cd, json_str) =
        fetch_raw(format!("{base}/api/duzhi/export?format=json"), VIEWER).await;
    assert_eq!(status, 200);
    assert_eq!(ct.as_deref(), Some("application/json; charset=utf-8"));
    assert!(cd.as_deref().unwrap_or("").contains("duzhi-report.json"));
    let parsed: Value = serde_json::from_str(&json_str).unwrap();
    assert_eq!(parsed["total_tokens"], 1000);
    assert_eq!(parsed["cache_read_tokens"], 300);

    let (status, _, _, _) = fetch_raw(format!("{base}/api/duzhi/export?format=xml"), TOKEN).await;
    assert_eq!(status, 400);

    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn doctor_endpoint_is_readonly_viewer_accessible_and_leaks_no_secrets() {
    let root = std::env::temp_dir().join(format!("ziyuan-web-doctor-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    Session::found(EventLog::new(&root)).unwrap();
    let secret = "sk-web-doctor-secret-never-echo-77777";
    std::fs::write(
        root.join(".ziyuan").join("models.json"),
        format!(
            r#"{{"profiles":{{"bad":{{"provider":"openai","model":"gpt-4o","api_key":"{secret}"}}}}}}"#
        ),
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let config = Config {
        root: root.clone(),
        token: TOKEN.into(),
        viewer_token: Some(VIEWER.into()),
        backend: Arc::new(ziyuan_runtime::DemoBackend),
        limits: Limits {
            max_concurrent: 2,
            timeout: Duration::from_secs(10),
        },
        github: None,
        model_profiles: Vec::new(),
    };
    let server = tokio::spawn(async move {
        axum::serve(listener, router(config)).await.unwrap();
    });

    // 未鉴权必须返回 401。
    let (status, _) = call(&base, "/doctor", None, None).await;
    assert_eq!(status, 401);

    // 观政只读令牌可读取，且绝不回显明文密钥。
    let (status, report) = call(&base, "/doctor", Some(VIEWER), None).await;
    assert_eq!(status, 200, "{report}");
    let body = report.to_string();
    assert!(!body.contains(secret), "doctor 绝不能回显密钥：{body}");
    assert_eq!(report["overall"], "error");
    assert!(
        report["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == "llm.models_json" && c["severity"] == "error")
    );

    // 静态模块 /assets/doctor-panel.mjs 需鉴权后返回 JS。
    let asset_url = format!("{base}/assets/doctor-panel.mjs");
    let (status, asset) = tokio::task::spawn_blocking(move || {
        let mut resp = ureq::get(&asset_url)
            .header("Authorization", &format!("Bearer {VIEWER}"))
            .call()
            .unwrap();
        let code = resp.status().as_u16();
        let body = resp.body_mut().read_to_string().unwrap();
        (code, body)
    })
    .await
    .unwrap();
    assert_eq!(status, 200);
    assert!(asset.contains("renderDoctorReport"));

    server.abort();
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn office_model_supports_department_batch_and_exposes_model_profiles() {
    let root = std::env::temp_dir().join(format!("ziyuan-web-dept-model-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    Session::found(EventLog::new(&root)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let config = Config {
        root: root.clone(),
        token: TOKEN.into(),
        viewer_token: Some(VIEWER.into()),
        backend: Arc::new(ziyuan_runtime::DemoBackend),
        limits: Limits {
            max_concurrent: 2,
            timeout: Duration::from_secs(10),
        },
        github: None,
        model_profiles: vec![crate::ModelProfileInfo {
            name: "claude-sonnet".into(),
            provider: "anthropic".into(),
            provider_label: "Anthropic（实验性）".into(),
            model: "claude-sonnet-4-20250514".into(),
            base_url: "https://api.anthropic.com/v1".into(),
            api_key_env: Some("ANTHROPIC_API_KEY".into()),
            api_key_ready: false,
            is_default: false,
        }],
    };
    tokio::spawn(async move {
        axum::serve(listener, router(config)).await.unwrap();
    });

    // 观政可读取 model_profiles，且不得修改模型。
    let (status, state) = call(&base, "/state", Some(VIEWER), None).await;
    assert_eq!(status, 200);
    assert_eq!(state["model_profiles"][0]["name"], "claude-sonnet");
    assert_eq!(
        state["model_profiles"][0]["api_key_env"],
        "ANTHROPIC_API_KEY"
    );
    assert!(state["model_profiles"][0].get("api_key").is_none());

    let (status, _) = call(
        &base,
        "/offices/model",
        Some(VIEWER),
        Some(json!({ "department": "works", "model": "claude-sonnet" })),
    )
    .await;
    assert_eq!(status, 403);

    // 不能同时传 office 和 department。
    let (status, _) = call(
        &base,
        "/offices/model",
        Some(TOKEN),
        Some(
            json!({ "office": "minister:works", "department": "works", "model": "claude-sonnet" }),
        ),
    )
    .await;
    assert_eq!(status, 400);

    // 按部批量设置工部三职（尚书、侍郎、郎中）。
    let (status, res) = call(
        &base,
        "/offices/model",
        Some(TOKEN),
        Some(json!({ "department": "works", "model": "claude-sonnet" })),
    )
    .await;
    assert_eq!(status, 200, "{res}");
    assert_eq!(
        res["offices"],
        json!(["minister:works", "vice-minister:works", "clerk:works"])
    );

    let (status, state) = call(&base, "/state", Some(TOKEN), None).await;
    assert_eq!(status, 200);
    for code in ["minister:works", "vice-minister:works", "clerk:works"] {
        let entry = state["offices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["code"] == code)
            .unwrap();
        assert_eq!(entry["model"], "claude-sonnet", "{code}");
    }

    // 恢复工部默认。
    let (status, _) = call(
        &base,
        "/offices/model",
        Some(TOKEN),
        Some(json!({ "department": "works", "model": null })),
    )
    .await;
    assert_eq!(status, 200);
    let (_, state) = call(&base, "/state", Some(TOKEN), None).await;
    for code in ["minister:works", "vice-minister:works", "clerk:works"] {
        let entry = state["offices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["code"] == code)
            .unwrap();
        assert!(entry["model"].is_null(), "{code}");
    }

    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn resume_failed_api_reissues_failed_task_blocks_viewer_and_rejects_completed() {
    let (base, root) = start("resume-failed-api").await;
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "pub fn v() -> u32 { 1 }\n").unwrap();

    let (status, issued) = call(
        &base,
        "/edicts",
        Some(TOKEN),
        Some(json!({
            "department": "works",
            "text": "修复边界解析",
            "scope": ["src"],
            "tools": ["read_file", "write_file"],
            "run": false
        })),
    )
    .await;
    assert_eq!(status, 200, "{issued}");
    let id = issued["id"].as_u64().unwrap();

    // 未失败前调用 resume-failed 应返回 400。
    let (status, _) = call(
        &base,
        &format!("/tasks/{id}/resume-failed"),
        Some(TOKEN),
        Some(json!({ "note": "太早" })),
    )
    .await;
    assert_eq!(status, 400);

    // 记一次工具足迹与失败结局。
    let session = Session::open(EventLog::new(&root)).unwrap();
    let worker = session.court().agents().next().unwrap().id;
    let mut log = EventLog::new(&root);
    let expected = log.load().unwrap().len();
    log.append(
        expected,
        &[
            CourtEvent::TaskAssigned {
                task: TaskId(id),
                worker,
                model: None,
            },
            CourtEvent::ToolInvoked {
                task: TaskId(id),
                tool: "symbol_impact".into(),
                args_json: r#"{"symbol":"v"}"#.into(),
                ok: true,
            },
            CourtEvent::TaskFailed {
                task: TaskId(id),
                reason: "上游 503 抖动".into(),
            },
        ],
    )
    .unwrap();

    let (status, state) = call(&base, "/state", Some(TOKEN), None).await;
    assert_eq!(status, 200);
    let prior = state["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .unwrap();
    assert!(prior["resume_failed_draft"].is_object(), "{prior}");
    assert_eq!(
        prior["resume_failed_draft"]["failure_reason"],
        "上游 503 抖动"
    );

    // 观政令牌不得发起续办。
    let (status, _) = call(
        &base,
        &format!("/tasks/{id}/resume-failed"),
        Some(VIEWER),
        Some(json!({ "note": "试图越权" })),
    )
    .await;
    assert_eq!(status, 403);

    // 皇帝令牌成功续办，保留写权限并携带失败原因与工具足迹。
    let (status, created) = call(
        &base,
        &format!("/tasks/{id}/resume-failed"),
        Some(TOKEN),
        Some(json!({ "scope": ["src"], "note": "继续完成" })),
    )
    .await;
    assert_eq!(status, 200, "{created}");
    assert_eq!(created["department"], "works");
    assert_eq!(created["cancelled"], false);
    let new_id = created["id"].as_u64().unwrap();

    let session = Session::open(EventLog::new(&root)).unwrap();
    let resumed = session.court().task(TaskId(new_id)).unwrap();
    assert!(
        resumed
            .edict
            .seal
            .capabilities
            .contains(&ziyuan_core::Capability::WriteFile)
    );
    assert!(resumed.edict.text.contains("上游 503 抖动"));
    assert!(resumed.edict.text.contains("symbol_impact（成功）"));
    assert!(resumed.edict.text.contains("继续完成"));

    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn neo_panel_asset_and_classical_theme_contract() {
    for expected in [
        "href=\"/theme.css\"",
        "id=\"neo-mode-btn\"",
        "class=\"switch-toggle pivotal-switch\"",
        "id=\"hall-neo\"",
        "id=\"neo-panel-root\"",
        "data-theme=\"xiangzhi\"",
        "data-theme=\"ye\"",
        "import(\"/assets/neo-panel.mjs\")",
        "import(\"/assets/court-halls.mjs\")",
        "import(\"/assets/court-events.mjs\")",
        "垂拱枢机",
    ] {
        assert!(INDEX_HTML.contains(expected), "missing {expected}");
    }
    for css_expected in [
        "body.pivotal-mode",
        "[data-theme=\"xiangzhi\"]",
        "[data-theme=\"ye\"]",
        "body.neo-wusilan",
    ] {
        assert!(
            crate::THEME_CSS.contains(css_expected),
            "missing in theme.css: {css_expected}"
        );
    }
    let css_resp = super::theme_css().await;
    assert_eq!(css_resp.status(), axum::http::StatusCode::OK);
    assert_eq!(
        css_resp
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("text/css; charset=utf-8")
    );
    let css_bytes = axum::body::to_bytes(css_resp.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        String::from_utf8(css_bytes.to_vec()).unwrap(),
        crate::THEME_CSS
    );
    assert!(!INDEX_HTML.contains("id=\"hall-nav-neo\""));
    assert!(!INDEX_HTML.contains("新政 · Neo 枢机"));

    let resp = super::asset(axum::extract::Path("neo-panel.mjs".into())).await;
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("text/javascript; charset=utf-8")
    );
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8(bytes.to_vec()).unwrap();
    assert_eq!(body, include_str!("../neo-panel.mjs"));
    assert!(body.contains("renderNeoPanel"));
    let neo_summary_src = include_str!("../neo-summary.mjs");
    assert!(neo_summary_src.contains("宣和缃帙"));
    assert!(neo_summary_src.contains("玄夜秉烛"));

    for (name, expected_src) in [
        ("neo-summary.mjs", include_str!("../neo-summary.mjs")),
        ("court-overlays.mjs", include_str!("../court-overlays.mjs")),
        (
            "glossary-inline.mjs",
            include_str!("../glossary-inline.mjs"),
        ),
        (
            "subscriptions-panel.mjs",
            include_str!("../subscriptions-panel.mjs"),
        ),
        ("notes-panel.mjs", include_str!("../notes-panel.mjs")),
        (
            "text-import-export.mjs",
            include_str!("../text-import-export.mjs"),
        ),
        ("court-edicts.mjs", include_str!("../court-edicts.mjs")),
        ("court-halls.mjs", include_str!("../court-halls.mjs")),
        ("court-events.mjs", include_str!("../court-events.mjs")),
        ("court-actions.mjs", include_str!("../court-actions.mjs")),
        (
            "memory-references.mjs",
            include_str!("../memory-references.mjs"),
        ),
        (
            "materials-panel.mjs",
            include_str!("../materials-panel.mjs"),
        ),
        ("text-render.mjs", include_str!("../text-render.mjs")),
        ("text-bridges.mjs", include_str!("../text-bridges.mjs")),
        ("batch-enqueue.mjs", include_str!("../batch-enqueue.mjs")),
    ] {
        let resp = super::asset(axum::extract::Path(name.into())).await;
        assert_eq!(resp.status(), axum::http::StatusCode::OK, "{name}");
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(String::from_utf8(bytes.to_vec()).unwrap(), expected_src);
    }
    for (name, src) in [
        ("court-halls.mjs", include_str!("../court-halls.mjs")),
        ("court-events.mjs", include_str!("../court-events.mjs")),
        ("court-actions.mjs", include_str!("../court-actions.mjs")),
        (
            "memory-references.mjs",
            include_str!("../memory-references.mjs"),
        ),
        (
            "materials-panel.mjs",
            include_str!("../materials-panel.mjs"),
        ),
        ("text-render.mjs", include_str!("../text-render.mjs")),
        ("text-bridges.mjs", include_str!("../text-bridges.mjs")),
        ("batch-enqueue.mjs", include_str!("../batch-enqueue.mjs")),
    ] {
        assert!(!src.contains("innerHTML"), "{name} must use pure DOM API");
    }
}
