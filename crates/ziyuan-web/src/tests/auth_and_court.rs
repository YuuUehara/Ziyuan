use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn editor_module_is_authenticated_and_served_from_the_tested_source() {
    let (base, root) = start("editor-assets").await;
    for (name, source, token, expected) in [
        (
            "editor-core.mjs",
            include_str!("../editor-core.mjs"),
            None,
            401,
        ),
        (
            "editor-core.mjs",
            include_str!("../editor-core.mjs"),
            Some(TOKEN),
            200,
        ),
        (
            "editor-core.mjs",
            include_str!("../editor-core.mjs"),
            Some(VIEWER),
            200,
        ),
        (
            "human-editor.mjs",
            include_str!("../human-editor.mjs"),
            None,
            401,
        ),
        (
            "human-editor.mjs",
            include_str!("../human-editor.mjs"),
            Some(TOKEN),
            200,
        ),
        (
            "human-editor.mjs",
            include_str!("../human-editor.mjs"),
            Some(VIEWER),
            200,
        ),
    ] {
        let url = format!("{base}/assets/{name}?retry=1");
        let (code, kind, cache, body) = tokio::task::spawn_blocking(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();
            let mut request = agent.get(&url);
            if let Some(token) = token {
                request = request.header("Authorization", &format!("Bearer {token}"));
            }
            let mut response = request.call().unwrap();
            let header = |key| {
                response
                    .headers()
                    .get(key)
                    .map(|v| v.to_str().unwrap().to_owned())
            };
            let kind = header("content-type");
            let cache = header("cache-control");
            let code = response.status().as_u16();
            let body = response.body_mut().read_to_string().unwrap();
            (code, kind, cache, body)
        })
        .await
        .unwrap();
        assert_eq!(code, expected, "{name}");
        if code == 200 {
            assert_eq!(kind.as_deref(), Some("text/javascript; charset=utf-8"));
            assert_eq!(cache.as_deref(), Some("no-cache"));
            assert_eq!(body, source, "{name}");
        }
    }
    let url = format!("{base}/assets/missing.mjs");
    let code = tokio::task::spawn_blocking(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        agent
            .get(&url)
            .header("Cookie", &format!("ziyuan_token={VIEWER}"))
            .call()
            .unwrap()
            .status()
            .as_u16()
    })
    .await
    .unwrap();
    assert_eq!(code, 404);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn bundled_fonts_are_served_without_a_token_and_carry_their_license() {
    let (base, _) = start("fonts").await;
    let fetch = |path: &'static str| {
        let url = format!("{base}{path}");
        tokio::task::spawn_blocking(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();
            let mut response = agent.get(&url).call().unwrap();
            let kind = response
                .headers()
                .get("content-type")
                .map(|v| v.to_str().unwrap().to_owned());
            let body = response.body_mut().read_to_vec().unwrap();
            (response.status().as_u16(), kind, body)
        })
    };
    let (status, kind, body) = fetch("/fonts/JetBrainsMono-Regular.woff2").await.unwrap();
    assert_eq!(status, 200);
    assert_eq!(kind.as_deref(), Some("font/woff2"));
    assert_eq!(&body[..4], b"wOF2");
    let (status, _, body) = fetch("/fonts/JetBrainsMono-OFL.txt").await.unwrap();
    assert_eq!(status, 200);
    assert!(
        String::from_utf8(body)
            .unwrap()
            .contains("SIL OPEN FONT LICENSE Version 1.1")
    );
    assert_eq!(fetch("/fonts/../lib.rs").await.unwrap().0, 404);
    assert_eq!(fetch("/fonts/missing.woff2").await.unwrap().0, 404);
}
#[tokio::test(flavor = "multi_thread")]
async fn subscriptions_auth_reads_are_side_effect_free_and_writes_are_typed() {
    let (base, root) = start("subscriptions-auth").await;
    let dir = root.join(".ziyuan/subscriptions");
    for path in ["/subscriptions", "/subscriptions/updates"] {
        assert_eq!(call(&base, path, None, None).await.0, 401);
        let (status, body) = call(&base, path, Some(VIEWER), None).await;
        assert_eq!(status, 200, "{body}");
    }
    for path in [
        "/subscriptions",
        "/subscriptions/remove",
        "/subscriptions/check",
        "/subscriptions/read",
        "/subscriptions/settings",
    ] {
        assert_eq!(call(&base, path, None, Some(json!({}))).await.0, 401);
        assert_eq!(
            call(&base, path, Some(VIEWER), Some(json!({}))).await.0,
            403
        );
    }
    assert!(
        !dir.exists(),
        "GET and rejected writes must not initialize files"
    );
    let t = Some(TOKEN);
    for body in [
        json!({"enabled":"false","interval_seconds":900}),
        json!({"enabled":true,"interval_seconds":899}),
        json!({"enabled":true,"interval_seconds":900,"mode":"evil"}),
    ] {
        assert_eq!(
            call(&base, "/subscriptions/settings", t, Some(body))
                .await
                .0,
            400
        );
    }
    assert_eq!(
        call(
            &base,
            "/subscriptions/check",
            t,
            Some(json!({"mode":"scheduled"}))
        )
        .await
        .0,
        400
    );
    assert_eq!(
        call(&base, "/subscriptions", t, Some(json!({"input":true})))
            .await
            .0,
        400
    );
    let (status, added) = call(&base, "/subscriptions", t, Some(json!({"input":"N1234AB"}))).await;
    assert_eq!(status, 200, "{added}");
    assert_eq!(added["item"]["code"], "n1234ab");
    assert!(added["item"].get("lease").is_none());
    assert_eq!(
        call(
            &base,
            "/subscriptions/settings",
            t,
            Some(json!({"enabled":true,"interval_seconds":900}))
        )
        .await
        .0,
        200
    );
    let (_, list) = call(&base, "/subscriptions", t, None).await;
    assert_eq!(list["settings"]["enabled"], true);
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        call(
            &base,
            "/subscriptions/remove",
            t,
            Some(json!({"code":"n1234ab"}))
        )
        .await
        .1["found"],
        true
    );
    assert_eq!(
        call(
            &base,
            "/subscriptions/remove",
            t,
            Some(json!({"input":"n1234ab"}))
        )
        .await
        .1["found"],
        false
    );
    assert_eq!(
        call(
            &base,
            "/subscriptions/read",
            t,
            Some(json!({"id":"missing"}))
        )
        .await
        .1["found"],
        false
    );
    std::fs::write(dir.join("state.json"), "corrupted").unwrap();
    assert_eq!(call(&base, "/subscriptions", t, None).await.0, 500);
    assert_eq!(call(&base, "/subscriptions/updates", t, None).await.0, 500);
}

#[test]
fn subscriptions_frontend_contract() {
    for expected in [
        "id=\"subscription-panel\"",
        "id=\"subscription-queue\"",
        "for=\"subscription-queue\"",
        "兵部驿站 · 作品关注",
        "新章节自动入队（交工部，只入队不执行）",
        "history.replaceState(null, \"\", \"#wuying\")",
        "id=\"subscription-input\"",
        "id=\"subscription-add\"",
        "id=\"subscription-check\"",
        "id=\"subscription-enabled\"",
        "id=\"subscription-interval\"",
        "id=\"subscription-settings\"",
        "id=\"subscription-status\"",
        "id=\"subscription-items\"",
        "id=\"subscription-updates\"",
        "记录当前状态，之后变化才提醒",
        "最长约 2 小时",
        "不下载正文",
        "textContent",
        "if (hall === \"wuying\") loadSubscriptions()",
        "服务器程序关闭后不自动检查",
        "min=\"15\"",
        "for=\"subscription-input\"",
        "for=\"subscription-interval\"",
        "href=\"/theme.css\"",
        "import(\"/assets/subscriptions-panel.mjs\")",
    ] {
        assert!(INDEX_HTML.contains(expected), "missing {expected}");
    }
    for css_expected in ["body.viewer .write", "overflow-wrap: anywhere"] {
        assert!(
            crate::THEME_CSS.contains(css_expected),
            "missing in theme.css: {css_expected}"
        );
    }
    let subscriptions_src = include_str!("../subscriptions-panel.mjs");
    for expected in [
        "queue_new_chapters: !!$(\"subscription-queue\")?.checked",
        "\"subscription-queue\"",
        "addEventListener(\"input\"",
        "subscriptionCourier(r.courier)",
        "settingsDirty",
        "subscriptionLink",
        "if (subscriptionBusy || !isAuthed() || isViewer()) return;",
        "if (r.failed)",
    ] {
        assert!(
            subscriptions_src.contains(expected),
            "missing in subscriptions-panel.mjs: {expected}"
        );
    }
    // 作品关注并入武英殿的兵部驿站，排在 GitHub 之后；不再单列一殿。
    for gone in [
        "id=\"hall-subscriptions\"",
        "data-hall=\"subscriptions\"",
        "\"qiju\", \"subscriptions\"",
    ] {
        assert!(!INDEX_HTML.contains(gone), "still has {gone}");
    }
    let wuying = INDEX_HTML
        .split("id=\"hall-wuying\"")
        .nth(1)
        .unwrap()
        .split("id=\"hall-qiju\"")
        .next()
        .unwrap();
    let github = wuying.find("兵部驿站 · GitHub").unwrap();
    let panel = wuying.find("id=\"subscription-panel\"").unwrap();
    assert!(github < panel);
    for id in [
        "subscription-items",
        "subscription-updates",
        "subscription-result",
    ] {
        assert!(wuying.contains(&format!("id=\"{id}\"")), "{id}");
    }
    let settings_form = wuying
        .split("id=\"subscription-settings-form\"")
        .nth(1)
        .unwrap()
        .split("</form>")
        .next()
        .unwrap();
    assert!(settings_form.contains("id=\"subscription-queue\""));
    let subscriptions = include_str!("../subscriptions-panel.mjs");
    assert!(
        !subscriptions.contains("innerHTML"),
        "source strings must use textContent"
    );
    assert!(
        !subscriptions.contains("item.url"),
        "links must derive from validated codes"
    );
    assert!(subscriptions.contains("/^n[0-9]{4}[a-z]{1,6}$/"));
    let loader = subscriptions
        .split("function loadSubscriptions()")
        .nth(1)
        .unwrap()
        .split("async function subscriptionAction")
        .next()
        .unwrap();
    assert!(!loader.contains("POST"));
    assert!(!loader.contains("/check"));
    assert!(!loader.contains("/read"));
}

#[tokio::test(flavor = "multi_thread")]
async fn api_requires_the_token() {
    let (base, root) = start("auth").await;
    assert_eq!(call(&base, "/state", None, None).await.0, 401);
    assert_eq!(call(&base, "/state", Some("wrong"), None).await.0, 401);
    let edict = json!({ "department": "works", "text": "越权" });
    assert_eq!(call(&base, "/edicts", None, Some(edict)).await.0, 401);
    // 令牌不再经 API 的查询参数传递（会留在日志与历史记录里）。
    let query = format!("/history?token={TOKEN}");
    assert_eq!(call(&base, &query, None, None).await.0, 401);
    let (status, state) = call(&base, "/state", Some(TOKEN), None).await;
    assert_eq!(
        (status, state["mode"]["code"].as_str()),
        (200, Some("chancellor"))
    );

    // 带令牌打开首页：种下 HttpOnly、SameSite=Strict 的 Cookie，重定向到不含令牌的地址。
    let (status, cookie, location) = raw(format!("{base}/?token={TOKEN}"), None, None).await;
    assert_eq!((status, location.as_deref()), (303, Some("/")));
    let cookie = cookie.unwrap();
    assert!(
        cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"),
        "{cookie}"
    );
    let pair = cookie.split(';').next().unwrap().to_owned();
    let api = format!("{base}/api/state");
    assert_eq!(raw(api.clone(), Some(pair), None).await.0, 200);
    let wrong = Some("ziyuan_token=wrong; other=1".to_owned());
    assert_eq!(raw(api.clone(), wrong, None).await.0, 401);
    // 令牌错误：只给页面（登录框），不种 Cookie。
    let (status, cookie, _) = raw(format!("{base}/?token=wrong"), None, None).await;
    assert_eq!((status, cookie), (200, None));
    // 登录框。
    let login = format!("{base}/login");
    let (status, cookie, _) = raw(login.clone(), None, Some(json!({ "token": TOKEN }))).await;
    assert_eq!(status, 200);
    assert!(
        cookie
            .unwrap()
            .starts_with(&format!("ziyuan_token={TOKEN};"))
    );
    let (status, cookie, _) = raw(login, None, Some(json!({ "token": "nope" }))).await;
    assert_eq!((status, cookie), (401, None));

    // 令牌文件：首次生成、之后沿用；重新生成后旧令牌作废；内容不合格则重新生成。
    let first = load_or_create_token(&root, false).unwrap();
    assert_eq!(load_or_create_token(&root, false).unwrap(), first);
    let rotated = load_or_create_token(&root, true).unwrap();
    assert!(rotated != first && is_token(&rotated));
    let path = root.join(".ziyuan/web-token");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    std::fs::write(&path, "short\n").unwrap();
    assert!(is_token(&load_or_create_token(&root, false).unwrap()));
    // 观政令牌另存一处，与皇帝令牌互不影响。
    let viewer = load_or_create_viewer_token(&root, false).unwrap();
    assert!(is_token(&viewer) && viewer != load_or_create_token(&root, false).unwrap());
    assert_eq!(load_or_create_viewer_token(&root, false).unwrap(), viewer);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn viewer_token_can_only_look() {
    let (base, root) = start("viewer").await;
    let v = Some(VIEWER);
    // 能看：朝廷（标明观政）、起居注、实录。
    let (status, court) = call(&base, "/state", v, None).await;
    assert_eq!((status, &court["viewer"]), (200, &json!(true)));
    assert_eq!(
        call(&base, "/state", Some(TOKEN), None).await.1["viewer"],
        json!(false)
    );
    assert_eq!(call(&base, "/history", v, None).await.0, 200);
    assert_eq!(call(&base, "/records", v, None).await.0, 200);
    // 不能动：下诏、改制、度支、执行一律 403，事件簿不变。
    let before = call(&base, "/state", Some(TOKEN), None).await.1["task_total"].clone();
    for (path, body) in [
        (
            "/edicts",
            // A large denied upload must still return 403 without mutating the court.
            json!({ "department": "works", "text": "x".repeat(1024 * 1024) }),
        ),
        ("/reform", json!({ "mode": "direct" })),
        ("/budget", json!({ "scope": "court", "tokens": 1 })),
        ("/run", json!({})),
    ] {
        assert_eq!(call(&base, path, v, Some(body)).await.0, 403, "{path}");
    }
    let after = call(&base, "/state", Some(TOKEN), None).await.1;
    assert_eq!(
        (after["task_total"].clone(), after["mode"]["code"].clone()),
        (before, court["mode"]["code"].clone())
    );
    // 观政令牌也能经登录框换 Cookie，Cookie 同样只读。
    let (status, cookie, _) = raw(
        format!("{base}/login"),
        None,
        Some(json!({ "token": VIEWER })),
    )
    .await;
    assert_eq!(status, 200);
    let pair = cookie.unwrap().split(';').next().unwrap().to_owned();
    assert_eq!(
        raw(format!("{base}/api/state"), Some(pair), None).await.0,
        200
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn offices_can_be_given_models_and_seal_ceilings() {
    let (base, root) = start("offices").await;
    let t = Some(TOKEN);
    let model = json!({ "office": "clerk:works", "model": "deepseek-v4-pro" });
    assert_eq!(call(&base, "/offices/model", t, Some(model)).await.0, 200);
    let bad = json!({ "office": "clerk:works", "model": "two words" });
    assert_eq!(call(&base, "/offices/model", t, Some(bad)).await.0, 400);
    let ceiling = json!({ "office": "clerk:works", "scope": ["src"], "tools": ["search_code"] });
    assert_eq!(
        call(&base, "/offices/ceiling", t, Some(ceiling)).await.0,
        200
    );
    let escape = json!({ "office": "clerk:works", "scope": ["../x"] });
    assert_eq!(
        call(&base, "/offices/ceiling", t, Some(escape)).await.0,
        400
    );

    let (_, state) = call(&base, "/state", t, None).await;
    let clerk = state["offices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["code"] == "clerk:works")
        .unwrap();
    assert_eq!(clerk["model"], "deepseek-v4-pro");
    assert_eq!(clerk["ceiling"], "工具：search_code；范围：src；外藩：*");
    let official = state["officials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["office"]["code"] == "clerk:works")
        .unwrap();
    assert_eq!(official["model"], "deepseek-v4-pro");
    // 演示后端无单价：不显示花费。
    assert!(state["cost"].is_null());

    let clear = json!({ "office": "clerk:works", "clear": true });
    call(&base, "/offices/ceiling", t, Some(clear)).await;
    let (_, state) = call(&base, "/state", t, None).await;
    assert!(state["officials"][3]["ceiling"].is_null());

    // 户部度支：官职每件、朝廷总额；非正数与未知范围被拒。
    assert!(state["treasury"].is_null());
    let office = json!({ "scope": "office", "office": "clerk:works", "tokens": 800 });
    assert_eq!(call(&base, "/budget", t, Some(office)).await.0, 200);
    let court = json!({ "scope": "court", "tokens": 5000 });
    assert_eq!(call(&base, "/budget", t, Some(court)).await.0, 200);
    for bad in [
        json!({ "scope": "court", "tokens": 0 }),
        json!({ "scope": "court", "tokens": -3 }),
        json!({ "scope": "realm", "tokens": 9 }),
        json!({ "scope": "task", "task": 42, "tokens": 9 }),
    ] {
        assert_eq!(
            call(&base, "/budget", t, Some(bad.clone())).await.0,
            400,
            "{bad}"
        );
    }
    let (_, state) = call(&base, "/state", t, None).await;
    assert_eq!(
        state["treasury"],
        json!({ "limit": 5000, "remaining": 5000 })
    );
    let clerk = state["offices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["code"] == "clerk:works")
        .unwrap();
    assert_eq!(clerk["budget"], 800);
    let (_, duzhi) = call(&base, "/duzhi", t, None).await;
    let report = duzhi["report"].as_str().unwrap();
    assert!(report.contains("工部郎中每件限 800 tokens"), "{report}");
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn abolition_and_cabinet_approval() {
    let (base, root) = start("cabinet").await;
    let t = Some(TOKEN);
    // 革去丞相 #1 并废相；废相后不能再一键朱元璋（本测试末尾在丞相制下一键株连）。
    assert_eq!(
        call(&base, "/officials/1/purge", t, Some(json!({})))
            .await
            .0,
        200
    );
    let direct = json!({ "mode": "direct" });
    assert_eq!(call(&base, "/reform", t, Some(direct)).await.0, 200);
    assert_eq!(call(&base, "/abolish", t, Some(json!({}))).await.0, 400);
    let (_, reformed) = call(&base, "/reform", t, Some(json!({ "mode": "cabinet" }))).await;
    assert!(reformed["note"].as_str().unwrap().contains("四叔"));
    for path in ["/officials/6/dismiss", "/officials/5/purge"] {
        assert_eq!(call(&base, path, t, Some(json!({}))).await.0, 200, "{path}");
    }
    // 已革职者不能再任官。
    let office = json!({ "office": "first-secretary" });
    assert_eq!(
        call(&base, "/officials/1/appoint", t, Some(office.clone()))
            .await
            .0,
        400
    );
    call(&base, "/officials/6/appoint", t, Some(office)).await;
    let edict = json!({ "department": "works", "text": "查" });
    call(&base, "/edicts", t, Some(edict)).await;
    let (_, state) = call(&base, "/state", t, None).await;
    let task = &state["tasks"][0];
    assert_eq!(task["needs_approval"], true);
    assert!(task["draft"].is_null());
    assert!(
        task["preview"]["route"][1]
            .as_str()
            .unwrap()
            .contains("内阁首辅")
    );
    // 演示后端不调用模型：按旧例拟派；改票给他部官员被拒，改给本部尚书则路线随之改变。
    let (status, drafted) = call(&base, "/tasks/1/draft", t, Some(json!({}))).await;
    assert_eq!((status, drafted["worker"].as_u64()), (200, Some(4)));
    let other = json!({ "worker": 3 });
    assert_eq!(call(&base, "/tasks/1/redraft", t, Some(other)).await.0, 400);
    let minister = json!({ "worker": 2, "note": "尚书亲办" });
    assert_eq!(
        call(&base, "/tasks/1/redraft", t, Some(minister)).await.0,
        200
    );
    let (_, state) = call(&base, "/state", t, None).await;
    let task = &state["tasks"][0];
    assert_eq!(task["draft"]["note"], "御笔改票：尚书亲办");
    let route = task["preview"]["route"].as_array().unwrap();
    assert!(
        route
            .last()
            .unwrap()
            .as_str()
            .unwrap()
            .ends_with("（票拟）")
    );
    assert_eq!(task["candidates"].as_array().unwrap().len(), 2);
    assert!(state["officials"][0]["purged"].as_bool().unwrap());
    assert_eq!(
        call(&base, "/tasks/1/approve", t, Some(json!({}))).await.0,
        200
    );
    let (_, state) = call(&base, "/state", t, None).await;
    assert_eq!(state["tasks"][0]["needs_approval"], false);

    // 一键朱元璋：在任官员全部株连革职，无人再有官职。
    let chancellor = json!({ "mode": "chancellor" });
    call(&base, "/reform", t, Some(chancellor)).await;
    let (status, abolished) = call(&base, "/abolish", t, Some(json!({}))).await;
    assert_eq!(status, 200);
    assert!(abolished["summary"].as_str().unwrap().contains("株连所及"));
    let (_, state) = call(&base, "/state", t, None).await;
    assert_eq!(state["mode"]["code"], "direct");
    let officials = state["officials"].as_array().unwrap();
    assert!(
        officials.iter().all(|o| o["office"].is_null()),
        "{officials:?}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn nominations_appoint_with_a_note_and_caning_is_guarded() {
    let (base, root) = start("court").await;
    let t = Some(TOKEN);
    let works = json!({ "office": "minister:works" });
    // 未出缺不能廷推。
    assert_eq!(
        call(&base, "/nominate", t, Some(works.clone())).await.0,
        400
    );
    call(&base, "/officials/2/dismiss", t, Some(json!({}))).await;
    let (status, r) = call(&base, "/nominate", t, Some(works.clone())).await;
    assert_eq!(status, 200, "{r}");
    let top = r["tally"][0]["id"].as_u64().unwrap();
    assert!(!r["votes"].as_array().unwrap().is_empty(), "{r}");
    assert!(r["note"].is_null(), "不枚卜则不任命");
    let (status, r) = call(&base, &format!("/officials/{top}/appoint"), t, Some(works)).await;
    assert_eq!(status, 200, "{r}");
    assert!(r["note"].as_str().unwrap().contains("廷推"), "{r}");
    let (_, state) = call(&base, "/state", t, None).await;
    let official = &state["officials"][(top - 1) as usize];
    assert!(
        official["record"]["nominated"].as_u64().unwrap() > 0,
        "{official}"
    );
    assert!(official["demotion"].is_null());
    // 未遭弹劾不能廷杖；未降级无须宽宥。
    for path in [
        format!("/officials/{top}/cane"),
        format!("/officials/{top}/pardon"),
    ] {
        assert_eq!(
            call(&base, &path, t, Some(json!({}))).await.0,
            400,
            "{path}"
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn history_can_be_filtered() {
    let (base, root) = start("history").await;
    let t = Some(TOKEN);
    let edict = json!({ "department": "works", "text": "查起居注", "queue": true });
    assert_eq!(call(&base, "/edicts", t, Some(edict)).await.0, 200);
    let (_, all) = call(&base, "/history", t, None).await;
    assert_eq!(all["truncated"], false);
    let all = all["entries"].as_array().unwrap();
    // 只取最近两条：标出还有更早的，序号仍是事件簿中的序号。
    let (_, tail) = call(&base, "/history?limit=2", t, None).await;
    assert_eq!(tail["truncated"], true);
    assert_eq!(
        tail["entries"].as_array().unwrap()[..],
        all[all.len() - 2..]
    );
    // 时辰不单列；持久化的事件簿记了时辰，各条都有时间。
    assert!(
        all.iter()
            .all(|e| e["kind"] != "clock" && e["time"].is_string()),
        "{all:?}"
    );
    let (_, edicts) = call(&base, "/history?kind=edict&since=1h&task=1", t, None).await;
    assert_eq!(edicts["entries"].as_array().unwrap().len(), 1, "{edicts}");
    let (_, none) = call(&base, "/history?until=2000-01-01", t, None).await;
    assert!(none["entries"].as_array().unwrap().is_empty());
    for bad in [
        "/history?kind=nope",
        "/history?since=yesterday",
        "/history?task=x",
    ] {
        assert_eq!(call(&base, bad, t, None).await.0, 400, "{bad}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn templates_are_saved_listed_and_applied() {
    let (base, root) = start("templates").await;
    let t = Some(TOKEN);
    let save = json!({
        "name": "查锁", "department": "works", "text": "检查加锁顺序",
        "tools": ["search_code"], "scope": ["src"], "criteria": ["列出所有锁", " ", "说明顺序"],
    });
    assert_eq!(call(&base, "/templates", t, Some(save)).await.0, 200);
    // 写权限唯工部：礼部模板盖 write_file 被拒。
    let bad = json!({ "name": "坏", "department": "rites", "text": "x", "tools": ["write_file"], "criteria": ["a"] });
    assert_eq!(call(&base, "/templates", t, Some(bad)).await.0, 400);
    let edict = json!({ "department": "works", "text": "检查加锁顺序：只看 src", "scope": ["src"], "tools": ["search_code"], "template": "查锁" });
    let (status, issued) = call(&base, "/edicts", t, Some(edict)).await;
    assert_eq!((status, issued["id"].as_u64()), (200, Some(1)));
    let missing = json!({ "department": "works", "text": "x", "template": "没有" });
    assert_eq!(call(&base, "/edicts", t, Some(missing)).await.0, 400);
    let (_, state) = call(&base, "/state", t, None).await;
    let names: Vec<_> = state["templates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["审查unsafe", "补测试", "写文档", "条陈", "查锁"]);
    let custom = &state["templates"][4];
    assert_eq!(
        (custom["builtin"].as_bool(), custom["scope"].clone()),
        (Some(false), json!(["src"]))
    );
    assert_eq!(custom["criteria"], json!(["列出所有锁", "说明顺序"]));
    assert_eq!(
        state["tasks"].as_array().unwrap().len(),
        1,
        "被拒的不留诏令"
    );
    assert_eq!(
        state["tasks"][0]["template"],
        json!({ "name": "查锁", "criteria": ["列出所有锁", "说明顺序"] })
    );
    let (status, error) = call(
        &base,
        "/templates/remove",
        t,
        Some(json!({ "name": "写文档" })),
    )
    .await;
    assert!(status == 400 && error["error"].as_str().unwrap().contains("内置模板"));
    assert_eq!(
        call(
            &base,
            "/templates/remove",
            t,
            Some(json!({ "name": "查锁" }))
        )
        .await
        .0,
        200
    );
    std::fs::remove_dir_all(root).unwrap();
}
