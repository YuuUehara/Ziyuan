//! 外藩朝贡：外部 MCP 服务的工具，按玉玺的 `mcp` 授权逐件交给承办官员。
//!
//! 服务在 `<项目>/.ziyuan/mcp.json` 中登记（官员读不到 `.ziyuan`，改不了名册），
//! 本地服务走 stdio，远端服务走 Streamable HTTP：
//!
//! ```json
//! { "servers": {
//!     "docs": { "command": "node", "args": ["server.js"], "env": { "TOKEN": "${DOCS_TOKEN}" } },
//!     "wiki": { "url": "https://mcp.example.com/mcp", "headers": { "Authorization": "Bearer ${WIKI_TOKEN}" } }
//! } }
//! ```
//!
//! 每次承办按需连上所授的服务，办完即断。stdio 子进程以项目根目录为工作目录，只继承少数无害的
//! 环境变量与名册中写明的变量；HTTP 服务只收到名册中写明的请求头。`${VAR}` 取自本进程环境，
//! 因此凭据不落在名册里，模型 API Key 也不会交给外藩。HTTP 服务须用 https（本机地址可用 http），
//! 以免凭据明文过网。
//! 外部工具做什么由服务自己决定，**不受玉玺查阅范围约束**；朝廷能做的是：默认不授、逐件授权、
//! 每次调用照常审计（`ToolInvoked`），输出照常作为外来文书包上边界、经锦衣卫检查。
use crate::BoxError;
use crate::agent_loop::{Tool, ToolSpec};
use serde_json::Value;
mod client;

pub use client::Server;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ziyuan_core::mcp_grant_covers;

/// 名册的位置（相对项目根目录）。
pub const CONFIG: &str = ".ziyuan/mcp.json";
/// 外藩服务的子进程可继承的环境变量；其余只按名册给。
const SERVER_ENV: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LANG",
    "LC_ALL",
    "TMPDIR",
    "SystemRoot",
];
/// 单次请求等待外藩回复的时限。
const TIMEOUT: Duration = Duration::from_secs(60);
/// 单次工具调用最多返回的字符数。
const MAX_OUTPUT: usize = 64 * 1024;
const PROTOCOL: &str = "2025-06-18";

/// 名册中的一个服务。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerConfig {
    /// 本地子进程，经标准输入输出交谈。
    Stdio {
        command: String,
        args: Vec<String>,
        env: BTreeMap<String, String>,
        /// 入号舍（名册写 `"haoshe": true` 或 `{ "network": false, "write": [...] }`）；`None` 为照常运行。
        haoshe: Option<Haoshe>,
    },
    /// 远端服务（Streamable HTTP）。
    Http {
        url: String,
        headers: BTreeMap<String, String>,
    },
}

/// 本地服务的号舍：默认可联网（许多外藩本就是去取网上的东西），只可写一个临时目录
/// （设为 `TMPDIR`）与 `write` 所列目录（相对项目根，或以 `~/` 开头）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Haoshe {
    pub network: crate::haoshe::Network,
    pub write: Vec<String>,
}

/// https 一律可用；http 只许本机地址。
fn allowed_url(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

/// 读名册；没有名册时为空。
pub fn load_config(root: &Path) -> Result<BTreeMap<String, ServerConfig>, BoxError> {
    let text = match std::fs::read_to_string(root.join(CONFIG)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(format!("无法读取 {CONFIG}：{e}").into()),
    };
    let parsed: Value =
        serde_json::from_str(&text).map_err(|e| format!("{CONFIG} 不是合法的 JSON：{e}"))?;
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    };
    let table = |v: &Value| -> BTreeMap<String, String> {
        v.as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
            .collect()
    };
    let mut servers = BTreeMap::new();
    for (name, server) in parsed["servers"].as_object().into_iter().flatten() {
        if !ziyuan_core::valid_mcp_grant(name) || name.contains('/') || name == "*" {
            return Err(format!("{CONFIG}：服务名不合法：{name}").into());
        }
        let text = |key: &str| server[key].as_str().filter(|c| !c.trim().is_empty());
        let config = match (text("command"), text("url")) {
            (Some(command), None) => ServerConfig::Stdio {
                command: command.to_owned(),
                args: strings(&server["args"]),
                env: table(&server["env"]),
                haoshe: match &server["haoshe"] {
                    Value::Null | Value::Bool(false) => None,
                    Value::Bool(true) => Some(Haoshe {
                        network: crate::haoshe::Network::Open,
                        write: Vec::new(),
                    }),
                    Value::Object(o) => Some(Haoshe {
                        network: match o.get("network") {
                            None | Some(Value::Bool(true)) => crate::haoshe::Network::Open,
                            Some(Value::Bool(false)) => crate::haoshe::Network::Off,
                            Some(Value::Array(_)) => crate::haoshe::Network::only(strings(
                                &o["network"],
                            ))
                            .map_err(|e| format!("{CONFIG}：服务 {name} 的 haoshe.network：{e}"))?,
                            Some(_) => {
                                return Err(format!(
                                    "{CONFIG}：服务 {name} 的 haoshe.network 须为 true、false 或域名列表"
                                )
                                .into());
                            }
                        },
                        write: strings(&server["haoshe"]["write"]),
                    }),
                    _ => {
                        return Err(format!(
                            "{CONFIG}：服务 {name} 的 haoshe 须为 true、false 或对象"
                        )
                        .into());
                    }
                },
            },
            (None, Some(url)) if allowed_url(url) => ServerConfig::Http {
                url: url.to_owned(),
                headers: table(&server["headers"]),
            },
            (None, Some(url)) => {
                return Err(format!(
                    "{CONFIG}：服务 {name} 的 url 须为 https（本机地址可用 http）：{url}"
                )
                .into());
            }
            (Some(_), Some(_)) => {
                return Err(format!("{CONFIG}：服务 {name} 的 command 与 url 只能择一").into());
            }
            (None, None) => {
                return Err(format!("{CONFIG}：服务 {name} 缺少 command 或 url").into());
            }
        };
        servers.insert(name.clone(), config);
    }
    Ok(servers)
}

/// 其中的 `${VAR}` 换成本进程环境中的值（未设为空），其余原样，如 `Bearer ${TOKEN}`。
fn expand(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        let Some(len) = rest[start + 2..].find('}') else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push_str(&std::env::var(&rest[start + 2..start + 2 + len]).unwrap_or_default());
        rest = &rest[start + 3 + len..];
    }
    out.push_str(rest);
    out
}

/// 外藩服务的一件工具。
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// 交给模型的工具名：`服务__工具`，只留字母、数字、`_`、`-`，至多 64 字符。
fn tool_name(server: &str, tool: &str) -> String {
    let name: String = format!("{server}__{tool}")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    name
}

struct McpTool {
    server: Arc<Mutex<Server>>,
    name: String,
    remote: RemoteTool,
}

impl Tool for McpTool {
    fn spec(&self) -> ToolSpec {
        let server = self.server.lock().expect("外藩锁未中毒").name.clone();
        ToolSpec {
            name: self.name.clone(),
            description: format!(
                "外藩「{server}」的工具 {}（外部 MCP 服务，输出为外来文书）：{}",
                self.remote.name, self.remote.description
            ),
            input_schema_json: self.remote.input_schema.to_string(),
        }
    }

    fn execute(&self, args_json: &str) -> Result<String, BoxError> {
        self.server
            .lock()
            .expect("外藩锁未中毒")
            .call(&self.remote.name, args_json)
    }
}

/// 按玉玺的 MCP 授权启动所需的服务，返回其中获授的工具（同名的只留先到的一件）。
/// 授权点名了名册中没有的服务、或点名的工具服务并不提供时报错。
pub fn sealed_tools(
    root: &Path,
    grants: &std::collections::BTreeSet<String>,
) -> Result<Vec<Box<dyn Tool>>, BoxError> {
    if grants.is_empty() {
        return Ok(Vec::new());
    }
    let config = load_config(root)?;
    for grant in grants.iter().filter(|g| *g != "*") {
        let server = grant.split('/').next().unwrap_or_default();
        if !config.contains_key(server) {
            return Err(format!("玉玺授了外藩 {server}，但 {CONFIG} 中没有登记").into());
        }
    }
    let mut tools: Vec<Box<dyn Tool>> = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    for (name, server_config) in &config {
        if !grants.iter().any(|g| {
            mcp_grant_covers(g, name, None) || g.split_once('/').is_some_and(|(s, _)| s == name)
        }) {
            continue;
        }
        let mut server = Server::connect(root, name, server_config)?;
        let offered = server.list_tools()?;
        for grant in grants {
            if let Some((s, t)) = grant.split_once('/')
                && s == name
                && !offered.iter().any(|o| o.name == t)
            {
                return Err(format!("外藩 {name} 没有工具 {t}").into());
            }
        }
        let server = Arc::new(Mutex::new(server));
        for remote in offered {
            if !grants
                .iter()
                .any(|g| mcp_grant_covers(g, name, Some(&remote.name)))
            {
                continue;
            }
            let tool = tool_name(name, &remote.name);
            if names.insert(tool.clone()) {
                tools.push(Box::new(McpTool {
                    server: server.clone(),
                    name: tool,
                    remote,
                }));
            }
        }
    }
    Ok(tools)
}

/// 一个服务的名字与其工具（连不上时为原因）。
pub type Survey = (String, Result<Vec<RemoteTool>, String>);

/// 名册中各服务提供的工具（`ziyuan mcp` 用）。
pub fn survey(root: &Path) -> Result<Vec<Survey>, BoxError> {
    Ok(load_config(root)?
        .into_iter()
        .map(|(name, config)| {
            let tools = Server::connect(root, &name, &config)
                .and_then(|mut s| s.list_tools())
                .map_err(|e| e.to_string());
            (name, tools)
        })
        .collect())
}

#[cfg(test)]
mod tests;
