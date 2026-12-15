//! 奉天门：紫垣的 Web 界面（与终端界面同属紫禁城一层）。
//!
//! 页面是内嵌的单个 HTML 文件；数据经 JSON API 读写，执行中的流式输出与结局经 SSE 推送。
//! Web 界面同样代表皇帝，因此每个 API 请求都必须带令牌：浏览器经 `?token=` 或登录框换取
//! HttpOnly、SameSite=Strict 的 Cookie，脚本可用 `Authorization: Bearer`。令牌存于
//! `.ziyuan/web-token`，重启后不变，可重新生成。
//!
//! 请求共用一个缓存的 [`Session`](ziyuan_app::Session)（每次只增量读取新事件），同时有多个请求时另开会话；
//! 与 CLI 共用同一套多进程规则：写入以乐观并发提交，执行诏令前取得执行者锁。
mod auth;
mod continuity;
mod edicts;
mod json;
mod materials;
mod personnel;
mod run;
mod state;
mod subscriptions;
mod text;
mod timer;
mod views;

pub use auth::{load_or_create_token, load_or_create_viewer_token, random_token};
pub use json::{chronicle_json, court_json, mark_stale};

use axum::Router;
use axum::middleware::{self};
use axum::routing::{get, post};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use ziyuan_runtime::{Limits, WorkerBackend};

use crate::auth::{index, login, require_token};
use crate::edicts::{
    acquit, apply_changes, approve, cancel, censor, changelog, courier, dag_add, dag_deps, debate,
    discard_changes, draft, follow_up_edict, from_plan, github_pr, github_pull, github_reply,
    issue, preview_revert, recheck, redraft, remove_template, resume_failed_edict, revert_changes,
    review, revise_edict, save_template, split, urgent,
};
use crate::personnel::{
    abolish, appoint, budget, cane, crown, dismiss, exam, nominate, office_ceiling, office_model,
    palace, pardon, purge, recruit, reform, rename, retreat,
};
use crate::run::{run, stop_run};
use crate::state::{AppState, Inner};
use crate::views::doctor;
use crate::views::{
    changes_delta, duzhi, duzhi_export_download, events_stream, history, kaocheng, recommend,
    records, state,
};
const INDEX_HTML: &str = include_str!("index.html");
/// 奉天门主样式表（宋韵五境与宋刻乌丝栏），公开路由 `/theme.css` 以保证登录页首屏即有完整样式。
const THEME_CSS: &str = include_str!("theme.css");

/// 人工译稿标记编辑器的纯逻辑（`editor-core.mjs`）。浏览器经 `/assets/editor-core.mjs`
/// 取它，`node --test` 也读同一份源码，故界面、模块与服务端口径不会各说各话。
const EDITOR_CORE: &str = include_str!("editor-core.mjs");
/// 人工译稿编辑器界面（`human-editor.mjs`），同样由 `node --test` 直接读源码测试。
const HUMAN_EDITOR: &str = include_str!("human-editor.mjs");
/// 本地资料编辑器及其纯逻辑／预览模块；同样由 node --test 直接读源码测试。
const MATERIALS_MODEL: &str = include_str!("materials-model.mjs");
const MATERIALS_EDITOR: &str = include_str!("materials-editor.mjs");
const MATERIALS_PREVIEW: &str = include_str!("materials-preview.mjs");

/// 随界面内置的字体（JetBrains Mono，SIL OFL 1.1，许可证见 `fonts/JetBrainsMono-OFL.txt`）。
/// 中文与日文字体不内置，见 docs/guide.md。
const FONTS: &[(&str, &[u8])] = &[
    (
        "JetBrainsMono-Regular.woff2",
        include_bytes!("fonts/JetBrainsMono-Regular.woff2"),
    ),
    (
        "JetBrainsMono-Bold.woff2",
        include_bytes!("fonts/JetBrainsMono-Bold.woff2"),
    ),
    (
        "JetBrainsMono-OFL.txt",
        include_bytes!("fonts/JetBrainsMono-OFL.txt"),
    ),
];

async fn font(axum::extract::Path(name): axum::extract::Path<String>) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;
    match FONTS.iter().find(|(n, _)| *n == name) {
        Some((n, bytes)) => {
            let kind = if n.ends_with(".woff2") {
                "font/woff2"
            } else {
                "text/plain; charset=utf-8"
            };
            (
                [
                    (header::CONTENT_TYPE, kind),
                    (header::CACHE_CONTROL, "public, max-age=604800"),
                ],
                *bytes,
            )
                .into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn theme_css() -> axum::response::Response {
    use axum::http::header;
    use axum::response::IntoResponse;
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        THEME_CSS,
    )
        .into_response()
}

/// 前端静态资源：`/assets/{name}`。
///
/// 仅服务内置白名单脚本模块，未知资源一律 404。缓存用 `no-cache`（不是 `no-store`）：界面与模块
/// 必须同版本，浏览器可以存副本但每次都要回来核对，免得拿旧模块去跑新界面。
async fn asset(axum::extract::Path(name): axum::extract::Path<String>) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;
    let body = match name.as_str() {
        "editor-core.mjs" => EDITOR_CORE,
        "human-editor.mjs" => HUMAN_EDITOR,
        "materials-model.mjs" => MATERIALS_MODEL,
        "materials-editor.mjs" => MATERIALS_EDITOR,
        "materials-editor-fields.mjs" => include_str!("materials-editor-fields.mjs"),
        "materials-preview.mjs" => MATERIALS_PREVIEW,
        "continuity.mjs" => include_str!("continuity.mjs"),
        "translation-workspace.mjs" => include_str!("translation-workspace.mjs"),
        "continuity-issues.mjs" => include_str!("continuity-issues.mjs"),
        "continuity-reading.mjs" => include_str!("continuity-reading.mjs"),
        "continuity-search.mjs" => include_str!("continuity-search.mjs"),
        "continuity-memory.mjs" => include_str!("continuity-memory.mjs"),
        "continuity-document.mjs" => include_str!("continuity-document.mjs"),
        "import-decoder.mjs" => include_str!("import-decoder.mjs"),
        "command-palette.mjs" => include_str!("command-palette.mjs"),
        "project-qa.mjs" => include_str!("project-qa.mjs"),
        "doctor-panel.mjs" => include_str!("doctor-panel.mjs"),
        "quick-glossary.mjs" => include_str!("quick-glossary.mjs"),
        "neo-panel.mjs" => include_str!("neo-panel.mjs"),
        "neo-submodes.mjs" => include_str!("neo-submodes.mjs"),
        "neo-summary.mjs" => include_str!("neo-summary.mjs"),
        "text-versions.mjs" => include_str!("text-versions.mjs"),
        "verification-panel.mjs" => include_str!("verification-panel.mjs"),
        "materials-collab.mjs" => include_str!("materials-collab.mjs"),
        "materials-assoc.mjs" => include_str!("materials-assoc.mjs"),
        "materials-panel.mjs" => include_str!("materials-panel.mjs"),
        "project-usage.mjs" => include_str!("project-usage.mjs"),
        "court-overlays.mjs" => include_str!("court-overlays.mjs"),
        "glossary-inline.mjs" => include_str!("glossary-inline.mjs"),
        "subscriptions-panel.mjs" => include_str!("subscriptions-panel.mjs"),
        "notes-panel.mjs" => include_str!("notes-panel.mjs"),
        "text-import-export.mjs" => include_str!("text-import-export.mjs"),
        "text-render.mjs" => include_str!("text-render.mjs"),
        "text-bridges.mjs" => include_str!("text-bridges.mjs"),
        "text-actions.mjs" => include_str!("text-actions.mjs"),
        "text-controller.mjs" => include_str!("text-controller.mjs"),
        "text-modules.mjs" => include_str!("text-modules.mjs"),
        "batch-enqueue.mjs" => include_str!("batch-enqueue.mjs"),
        "memory-references.mjs" => include_str!("memory-references.mjs"),
        "court-edicts.mjs" => include_str!("court-edicts.mjs"),
        "court-halls.mjs" => include_str!("court-halls.mjs"),
        "court-shell.mjs" => include_str!("court-shell.mjs"),
        "court-events.mjs" => include_str!("court-events.mjs"),
        "court-actions.mjs" => include_str!("court-actions.mjs"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

/// 对外只读展示的模型配置摘要（来自 `.ziyuan/models.json`；绝不包含明文密钥）。
#[derive(Clone, Debug, serde::Serialize)]
pub struct ModelProfileInfo {
    pub name: String,
    pub provider: String,
    pub provider_label: String,
    pub model: String,
    pub base_url: String,
    pub api_key_env: Option<String>,
    pub api_key_ready: bool,
    pub is_default: bool,
}

pub struct Config {
    /// 朝廷所在目录（含 `.ziyuan/`），也是玉玺查阅范围的根。
    pub root: PathBuf,
    /// 皇帝令牌（见 [`load_or_create_token`]）。
    pub token: String,
    /// 观政令牌（见 [`load_or_create_viewer_token`]）：只能查看朝廷、起居注与实录；`None` 为不启用。
    pub viewer_token: Option<String>,
    pub backend: Arc<dyn WorkerBackend>,
    pub limits: Limits,
    /// 兵部驿站 · GitHub（`ZIYUAN_GITHUB_REPO` 未设时为 `None`）；凭据只在其中。
    pub github: Option<Arc<ziyuan_github::GitHub>>,
    /// `.ziyuan/models.json` 登记的非机密模型配置摘要。
    pub model_profiles: Vec<ModelProfileInfo>,
}

/// 在 `listener` 上提供 Web 界面，直到出错。
pub async fn serve(listener: TcpListener, config: Config) -> io::Result<()> {
    let service = subscriptions::Service::new(config.root.clone());
    serve_with_subscriptions(listener, config, service).await
}

async fn serve_with_subscriptions(
    listener: TcpListener,
    config: Config,
    service: subscriptions::Service,
) -> io::Result<()> {
    let app = app_state(config, service);
    let _scheduler = timer::Scheduler::start(app.clone());
    axum::serve(listener, router_for(app)).await
}

pub fn router(config: Config) -> Router {
    let service = subscriptions::Service::new(config.root.clone());
    router_for(app_state(config, service))
}

fn app_state(config: Config, subscriptions: subscriptions::Service) -> AppState {
    let (events, _) = broadcast::channel(1024);
    let workspace = materials::workspace_identity(&config.root, &config.token);
    AppState(Arc::new(Inner {
        config,
        subscriptions,
        events,
        run: Mutex::new(None),
        cache: Mutex::new(None),
        workspace,
    }))
}

#[cfg(test)]
fn router_with_subscriptions(config: Config, subscriptions: subscriptions::Service) -> Router {
    router_for(app_state(config, subscriptions))
}

fn router_for(app: AppState) -> Router {
    let api = Router::new()
        .route(
            "/subscriptions",
            get(crate::subscriptions::list).post(crate::subscriptions::add),
        )
        .route("/subscriptions/updates", get(crate::subscriptions::updates))
        .route("/subscriptions/remove", post(crate::subscriptions::remove))
        .route("/subscriptions/check", post(crate::subscriptions::check))
        .route("/subscriptions/read", post(crate::subscriptions::read))
        .route(
            "/subscriptions/settings",
            post(crate::subscriptions::settings),
        )
        .route("/state", get(state))
        .route("/history", get(history))
        .route("/recommend", get(recommend))
        .route("/kaocheng", get(kaocheng))
        .route("/doctor", get(doctor))
        .route("/duzhi", get(duzhi))
        .route("/duzhi/export", get(duzhi_export_download))
        .route("/budget", post(budget))
        .route("/events", get(events_stream))
        .route("/edicts", post(issue))
        .route("/courier", post(courier))
        .route("/templates", post(save_template))
        .route("/templates/remove", post(remove_template))
        .route("/tasks/{id}/urgent", post(urgent))
        .route("/run", post(run))
        .route("/run/stop", post(stop_run))
        .route("/tasks/{id}/cancel", post(cancel))
        .route("/tasks/{id}/review", post(review))
        .route("/tasks/{id}/approve", post(approve))
        .route("/tasks/{id}/draft", post(draft))
        .route("/tasks/{id}/redraft", post(redraft))
        .route("/tasks/{id}/censor", post(censor))
        .route("/tasks/{id}/from-plan", post(from_plan))
        .route("/tasks/{id}/revise", post(revise_edict))
        .route("/tasks/{id}/follow-up", post(follow_up_edict))
        .route("/tasks/{id}/resume-failed", post(resume_failed_edict))
        .route("/tasks/{id}/recheck", post(recheck))
        .route("/tasks/{id}/acquit", post(acquit))
        .route("/records", get(records))
        .route("/changelog", post(changelog))
        .route("/github/pull", post(github_pull))
        .route("/tasks/{id}/github/reply", post(github_reply))
        .route("/tasks/{id}/github/pr", post(github_pr))
        .route("/tasks/{id}/split", post(split))
        .route("/tasks/{id}/dag/add", post(dag_add))
        .route("/tasks/{id}/dag/deps", post(dag_deps))
        .route("/tasks/{id}/debate", post(debate))
        .route("/tasks/{id}/changes/delta", get(changes_delta))
        .route("/tasks/{id}/changes/apply", post(apply_changes))
        .route("/tasks/{id}/changes/discard", post(discard_changes))
        .route(
            "/tasks/{id}/changes/revert",
            get(preview_revert).post(revert_changes),
        )
        .route("/reform", post(reform))
        .route("/retreat", post(retreat))
        .route("/offices/model", post(office_model))
        .route("/offices/ceiling", post(office_ceiling))
        .route("/abolish", post(abolish))
        .route("/officials", post(recruit))
        .route("/officials/{id}/appoint", post(appoint))
        .route("/officials/{id}/dismiss", post(dismiss))
        .route("/officials/{id}/purge", post(purge))
        .route("/officials/{id}/exam", post(exam))
        .route("/officials/{id}/crown", post(crown))
        .route("/officials/{id}/cane", post(cane))
        .route("/officials/{id}/rename", post(rename))
        .route("/officials/{id}/pardon", post(pardon))
        .route("/nominate", post(nominate))
        .route("/palace", post(palace))
        .route("/text", get(text::list))
        .route("/text/backup", post(continuity::backup))
        .route(
            "/text/restore",
            post(continuity::restore)
                .layer(axum::extract::DefaultBodyLimit::max(256 * 1024 * 1024)),
        )
        .route("/text/projects", post(text::create_project))
        .route(
            "/text/{project}/source-update",
            post(continuity::update).layer(axum::extract::DefaultBodyLimit::max(24 * 1024 * 1024)),
        )
        .route(
            "/text/{project}/issues",
            get(continuity::issues).post(continuity::add_issue),
        )
        .route("/text/{project}/reading", get(continuity::reading))
        .route("/text/{project}/search", get(continuity::search))
        .route(
            "/text/{project}/document/import",
            post(continuity::document_import)
                .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .route(
            "/text/{project}/document/export",
            get(continuity::document_export),
        )
        .route("/text/{project}/tmx/export", get(continuity::tmx_export))
        .route(
            "/text/{project}/tmx/preview",
            post(continuity::tmx_preview)
                .layer(axum::extract::DefaultBodyLimit::max(17 * 1024 * 1024)),
        )
        .route(
            "/text/{project}/tmx/import",
            post(continuity::tmx_import)
                .layer(axum::extract::DefaultBodyLimit::max(17 * 1024 * 1024)),
        )
        .route(
            "/text/{project}/draft-replace",
            post(continuity::draft_replace),
        )
        .route(
            "/text/{project}/tm/{id}/update",
            post(continuity::tm_update),
        )
        .route(
            "/text/{project}/tm/{id}/delete",
            post(continuity::tm_delete),
        )
        .route("/text/{project}/tm/build", post(continuity::tm_build))
        .route(
            "/text/{project}/comments/{id}/reopen",
            post(continuity::comment_reopen),
        )
        .route("/text/{project}/delivery", get(continuity::delivery))
        .route(
            "/text/{project}/issues/{id}/review",
            post(continuity::review_issue),
        )
        .route("/text/{project}", get(text::project))
        .route("/text/{project}/export", get(text::export))
        .route(
            "/text/{project}/import/preview",
            post(text::import_preview)
                .layer(axum::extract::DefaultBodyLimit::max(24 * 1024 * 1024)),
        )
        .route(
            "/text/{project}/import",
            post(text::import_confirm)
                .layer(axum::extract::DefaultBodyLimit::max(24 * 1024 * 1024)),
        )
        .route("/text/{project}/memory", get(text::memory_status))
        .route("/text/{project}/memory/build", post(text::memory_build))
        .route("/text/{project}/memory/search", get(text::memory_search))
        .route("/text/{project}/blocks/{block}", get(text::block))
        .route(
            "/text/{project}/blocks/{block}/verification",
            get(text::verification).post(text::verification_record),
        )
        .route(
            "/text/{project}/blocks/{block}/verification/associations",
            get(text::verification_associations),
        )
        .route("/text/{project}/qa-report", get(text::qa_report))
        .route("/text/{project}/review-report", get(text::review_report))
        .route("/text/{project}/batch/preview", post(text::batch_preview))
        .route("/text/{project}/batch/issue", post(text::batch_issue))
        .route("/text/{project}/usage", get(text::usage))
        .route(
            "/text/{project}/qa-ignores",
            get(text::qa_ignores).post(text::qa_ignore_update),
        )
        .route("/text/{project}/blocks/{block}/qa", get(text::qa))
        .route(
            "/text/{project}/blocks/{block}/tm-suggest",
            get(text::tm_suggest),
        )
        .route(
            "/text/{project}/blocks/{block}/evidence",
            post(text::evidence_add),
        )
        .route(
            "/text/{project}/context/approve",
            post(text::approve_context),
        )
        .route("/text/{project}/blocks/{block}/zhupi", post(text::zhupi))
        .route(
            "/text/{project}/blocks/{block}/finalize",
            post(text::finalize),
        )
        .merge(materials::router())
        .route("/text/{project}/human/progress", get(text::human_progress))
        .route(
            "/text/{project}/blocks/{block}/human",
            get(text::human_view),
        )
        .route(
            "/text/{project}/blocks/{block}/human/draft",
            post(text::human_draft_save),
        )
        .route(
            "/text/{project}/blocks/{block}/human/submit",
            post(text::human_submit),
        )
        .route(
            "/text/{project}/blocks/{block}/human/approve",
            post(text::human_approve),
        )
        .route(
            "/text/{project}/blocks/{block}/human/finalize",
            post(text::human_finalize),
        )
        .route(
            "/text/{project}/blocks/{block}/versions",
            get(text::versions_list).post(text::version_save),
        )
        .route(
            "/text/{project}/blocks/{block}/versions/prune",
            post(text::versions_prune),
        )
        .route(
            "/text/{project}/blocks/{block}/versions/{id}",
            get(text::version_compare),
        )
        .route("/text/{project}/blocks/{block}/reopen", post(text::reopen))
        .route("/text/{project}/blocks/{block}/issue", post(text::issue))
        .route(
            "/text/{project}/blocks/{block}/references/preview",
            post(text::references_preview),
        )
        .route(
            "/text/{project}/blocks/{block}/references/issue",
            post(text::references_issue),
        )
        .route("/text/references/{task}", get(text::references_task))
        .route("/notes", get(text::notes_list).post(text::note_add))
        .route("/notes/{id}/edit", post(text::note_edit))
        .route("/notes/{id}/remove", post(text::note_remove))
        .route("/notes/{id}/promote", post(text::note_promote))
        .route_layer(middleware::from_fn_with_state(app.clone(), require_token));
    // 静态资源与 API 同一把令牌：没有令牌仍 401，观政可读（只 GET）。
    let assets = Router::new()
        .route("/{name}", get(asset))
        .route_layer(middleware::from_fn_with_state(app.clone(), require_token));
    Router::new()
        .route("/", get(index))
        .route("/theme.css", get(theme_css))
        .route("/login", post(login))
        .route("/fonts/{name}", get(font))
        .nest("/assets", assets)
        .nest("/api", api)
        .with_state(app)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_tests;
