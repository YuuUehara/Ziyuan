use super::*;
use crate::auth::is_token;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use ziyuan_app::Session;
use ziyuan_core::{
    CensorVerdict, CourtEvent, Department, FileChange, Office, Seal, TaskId, TokenUsage,
};
use ziyuan_runtime::{BoxError, ExecutionHooks, Job, Limits, WorkerBackend};
use ziyuan_storage::{EventLog, EventStore};

use std::time::Duration;
use ziyuan_runtime::DemoBackend;

pub(crate) const TOKEN: &str = "test-token";
pub(crate) const VIEWER: &str = "viewer-token";

struct SplitBackend;
impl WorkerBackend for SplitBackend {
    fn execute(&self, _job: &Job, _hooks: &dyn ExecutionHooks) -> Result<String, BoxError> {
        Ok("测试回奏".into())
    }

    fn complete(
        &self,
        _model: Option<&str>,
        _system: &str,
        _user: &str,
    ) -> Result<(String, TokenUsage), BoxError> {
        Ok((
            "#4：检查 storage\n#11：检查 runtime".into(),
            TokenUsage::default(),
        ))
    }
}

/// 在临时目录建朝并启动服务，返回 (基地址, 目录)。
async fn start(name: &str) -> (String, PathBuf) {
    start_with_backend(name, Arc::new(DemoBackend)).await
}

async fn start_with_backend(name: &str, backend: Arc<dyn WorkerBackend>) -> (String, PathBuf) {
    let root = std::env::temp_dir().join(format!("ziyuan-web-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    Session::found(EventLog::new(&root)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let config = Config {
        root: root.clone(),
        token: TOKEN.into(),
        viewer_token: Some(VIEWER.into()),
        backend,
        limits: Limits {
            max_concurrent: 2,
            timeout: Duration::from_secs(10),
        },
        github: None,
        model_profiles: Vec::new(),
    };
    // Embedding is deliberately timer-free: tests never contact the production source.
    tokio::spawn(async move {
        axum::serve(listener, router(config)).await.unwrap();
    });
    (base, root)
}

/// 阻塞地发送请求，返回 (状态码, JSON)。`token` 为 `None` 时不带令牌。
pub(crate) async fn call(
    base: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (u16, Value) {
    let url = format!("{base}/api{path}");
    let role = match token {
        Some(TOKEN) => "owner",
        Some(VIEWER) => "viewer",
        Some(_) => "other",
        None => "anonymous",
    };
    let body = body.map(|body| body.to_string());
    let context = format!(
        "{} {url} (role={role}, body_bytes={})",
        if body.is_some() { "POST" } else { "GET" },
        body.as_ref().map_or(0, String::len)
    );
    let token = token.map(|t| format!("Bearer {t}"));
    tokio::task::spawn_blocking(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let mut response = match body {
            Some(body) => {
                let mut request = agent.post(&url);
                if let Some(t) = &token {
                    request = request.header("Authorization", t);
                }
                // Auth can reject before reading the body; negotiate before uploading so an
                // early 401/403 is observed instead of racing a closed socket. Never replay POSTs.
                request
                    .header("Content-Type", "application/json")
                    .header("Expect", "100-continue")
                    .send(body)
                    .unwrap_or_else(|error| panic!("{context}: {error:?}"))
            }
            None => {
                let mut request = agent.get(&url);
                if let Some(t) = &token {
                    request = request.header("Authorization", t);
                }
                request
                    .call()
                    .unwrap_or_else(|error| panic!("{context}: {error:?}"))
            }
        };
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_string()
            .unwrap_or_else(|error| panic!("{context}, status={status}: {error:?}"));
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    })
    .await
    .unwrap()
}

/// 不跟随重定向地发送请求，返回 (状态码, Set-Cookie, Location)。
async fn raw(
    url: String,
    cookie: Option<String>,
    body: Option<Value>,
) -> (u16, Option<String>, Option<String>) {
    tokio::task::spawn_blocking(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .build()
            .into();
        let response = match body {
            Some(body) => agent
                .post(&url)
                .header("Content-Type", "application/json")
                .send(body.to_string()),
            None => {
                let mut request = agent.get(&url);
                if let Some(cookie) = &cookie {
                    request = request.header("Cookie", cookie);
                }
                request.call()
            }
        }
        .unwrap();
        let header = |name| {
            let value = response.headers().get(name)?;
            Some(value.to_str().unwrap().to_owned())
        };
        (
            response.status().as_u16(),
            header("set-cookie"),
            header("location"),
        )
    })
    .await
    .unwrap()
}

mod auth_and_court;
mod edicts_and_dag;
mod ops_and_neo;
