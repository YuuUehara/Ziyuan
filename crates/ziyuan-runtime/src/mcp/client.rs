//! 外藩 MCP 客户端连接、stdio/Streamable HTTP 传输与 JSON-RPC 往来。
use crate::BoxError;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};

use super::{Haoshe, MAX_OUTPUT, PROTOCOL, RemoteTool, SERVER_ENV, ServerConfig, TIMEOUT, expand};

/// 启动 stdio 子进程：工作目录为项目根，环境只给无害的几项与名册写明的变量。
fn spawn(
    root: &Path,
    name: &str,
    program: &str,
    args: &[String],
    env: &BTreeMap<String, String>,
    haoshe: Option<&Haoshe>,
) -> Result<Transport, BoxError> {
    #[cfg(windows)]
    if let Some(cell) = haoshe
        && crate::haoshe::Mode::from_env()? != crate::haoshe::Mode::Off
    {
        let mut merged_env = Vec::new();
        for key in SERVER_ENV {
            if let Ok(value) = std::env::var(key) {
                merged_env.push(((*key).to_owned(), value));
            }
        }
        for (key, value) in env {
            merged_env.push((key.clone(), expand(value)));
        }
        let operation = format!("外藩 {name}");
        let mut child = crate::haoshe::spawn_stdio_windows(&crate::haoshe::StdioRunSpec {
            operation: &operation,
            program,
            args,
            root,
            network: &cell.network,
            extra_write: &cell.write,
            env: &merged_env,
        })?;
        let stdin = child.take_stdin().expect("Windows 号舍已设 stdin 管道");
        let stdout = child.take_stdout().expect("Windows 号舍已设 stdout 管道");
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        return Ok(Transport::Stdio {
            child: StdioChild::WindowsHaoshe(Box::new(child)),
            stdin: Some(Box::new(stdin)),
            lines,
            scratch: None,
            _door: None,
        });
    }

    #[cfg(not(windows))]
    let (mut command, scratch, door) = match haoshe {
        Some(cell) if crate::haoshe::Mode::from_env()? != crate::haoshe::Mode::Off => {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "ziyuan-mcp-{name}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir)?;
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
            let mut writable = vec![dir.clone()];
            writable.extend(
                cell.write
                    .iter()
                    .filter_map(|w| match w.strip_prefix("~/") {
                        Some(rest) => home.as_ref().map(|h| h.join(rest)),
                        None => Some(root.join(w)),
                    }),
            );
            let rules = crate::haoshe::Rules {
                readable: vec![root.to_path_buf()],
                writable,
                hidden: vec![root.join(".ziyuan")],
                network: cell.network.clone(),
            };
            let confined = crate::haoshe::confine(program, args, &rules).map_err(|reason| {
                let _ = std::fs::remove_dir_all(&dir);
                crate::haoshe::SandboxUnavailable::new(format!("外藩 {name}"), reason)
            })?;
            (confined.command, Some(dir), confined.proxy)
        }
        _ => {
            let mut command = Command::new(program);
            command.args(args);
            (command, None, None)
        }
    };
    #[cfg(windows)]
    let (mut command, scratch, door) = {
        let mut command = Command::new(program);
        command.args(args);
        (
            command,
            None::<std::path::PathBuf>,
            None::<crate::haoshe::Proxy>,
        )
    };
    command
        .current_dir(root)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for key in SERVER_ENV {
        if let Ok(value) = std::env::var(key) {
            command.env(key, value);
        }
    }
    for (key, value) in env {
        command.env(key, expand(value));
    }
    if let Some(dir) = &scratch {
        command.env("TMPDIR", dir);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("外藩 {name} 启动失败（{program}）：{e}"))?;
    let stdin = child.stdin.take().expect("已设 piped");
    let stdout = child.stdout.take().expect("已设 piped");
    let (tx, lines) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    Ok(Transport::Stdio {
        child: StdioChild::Plain(child),
        stdin: Some(Box::new(stdin)),
        lines,
        scratch,
        _door: door,
    })
}

/// 一个已连上的外藩服务；`Drop` 时结束子进程，或请远端结束会话。
pub struct Server {
    pub(super) name: String,
    transport: Transport,
    next_id: u64,
}

enum StdioChild {
    Plain(Child),
    #[cfg(windows)]
    WindowsHaoshe(Box<crate::haoshe::WindowsStdioChild>),
}

enum Transport {
    Stdio {
        child: StdioChild,
        stdin: Option<Box<dyn Write + Send>>,
        lines: Receiver<String>,
        /// 号舍里可写的临时目录，服务停后删去（Windows 原生号舍由 `WindowsStdioChild` 自管）。
        scratch: Option<std::path::PathBuf>,
        /// 按域名放行时的门吏，随服务一同撤下。
        _door: Option<crate::haoshe::Proxy>,
    },
    Http {
        agent: ureq::Agent,
        url: String,
        headers: Vec<(String, String)>,
        /// 服务在握手时给的会话 ID，之后每个请求都带上。
        session: Option<String>,
        /// 握手议定的协议版本，之后每个请求都带上。
        protocol: Option<String>,
    },
}

/// 外藩发来的一条消息该怎么处置。
enum Incoming {
    /// 本请求的回复。
    Reply(Result<Value, String>),
    /// 外藩反向发来的请求（ID），一概回绝。
    Request(Value),
    /// 通知或别的回复，略过。
    Skip,
}

fn classify(message: &Value, id: u64) -> Incoming {
    if message.get("method").is_some() {
        return match message.get("id") {
            Some(their_id) => Incoming::Request(their_id.clone()),
            None => Incoming::Skip,
        };
    }
    if message["id"] != json!(id) {
        return Incoming::Skip;
    }
    match message.get("error") {
        Some(error) => Incoming::Reply(Err(error["message"]
            .as_str()
            .unwrap_or("未知错误")
            .to_owned())),
        None => Incoming::Reply(Ok(message["result"].clone())),
    }
}

fn refusal(their_id: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": their_id,
        "error": { "code": -32601, "message": "紫垣不受外藩反向请求" } })
}

impl Drop for Server {
    fn drop(&mut self) {
        match &mut self.transport {
            Transport::Stdio {
                child,
                stdin,
                scratch,
                ..
            } => {
                drop(stdin.take());
                match child {
                    StdioChild::Plain(c) => {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                    #[cfg(windows)]
                    StdioChild::WindowsHaoshe(w) => {
                        w.shutdown();
                    }
                }
                if let Some(dir) = scratch {
                    let _ = std::fs::remove_dir_all(dir);
                }
            }
            Transport::Http {
                agent,
                url,
                headers,
                session: Some(session),
                ..
            } => {
                let mut request = agent
                    .delete(url.as_str())
                    .header("Mcp-Session-Id", &*session);
                for (key, value) in headers.iter() {
                    request = request.header(key, value);
                }
                let _ = request.call();
            }
            Transport::Http { .. } => {}
        }
    }
}

impl Server {
    /// 连上服务（stdio 则启动子进程）并握手。
    pub fn connect(root: &Path, name: &str, config: &ServerConfig) -> Result<Self, BoxError> {
        let transport = match config {
            ServerConfig::Stdio {
                command,
                args,
                env,
                haoshe,
            } => spawn(root, name, command, args, env, haoshe.as_ref())?,
            ServerConfig::Http { url, headers } => Transport::Http {
                agent: ureq::Agent::config_builder()
                    .http_status_as_error(false)
                    .timeout_global(Some(TIMEOUT))
                    .build()
                    .into(),
                url: url.clone(),
                headers: headers
                    .iter()
                    .map(|(k, v)| (k.clone(), expand(v)))
                    .collect(),
                session: None,
                protocol: None,
            },
        };
        let mut server = Self {
            name: name.to_owned(),
            transport,
            next_id: 0,
        };
        let result = server.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL,
                "capabilities": {},
                "clientInfo": { "name": "ziyuan", "version": env!("CARGO_PKG_VERSION") },
            }),
        )?;
        if let Transport::Http { protocol, .. } = &mut server.transport {
            *protocol = Some(
                result["protocolVersion"]
                    .as_str()
                    .unwrap_or(PROTOCOL)
                    .to_owned(),
            );
        }
        server.notify(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(server)
    }

    /// 发一条不需回复的消息（通知，或对反向请求的回绝）。
    fn notify(&mut self, message: &Value) -> Result<(), BoxError> {
        match &mut self.transport {
            Transport::Stdio {
                stdin: Some(stdin), ..
            } => writeln!(stdin, "{message}")
                .and_then(|()| stdin.flush())
                .map_err(|e| format!("外藩 {} 已断开：{e}", self.name).into()),
            Transport::Stdio { stdin: None, .. } => {
                Err(format!("外藩 {} 已断开", self.name).into())
            }
            Transport::Http { .. } => {
                let response = self.post(message)?;
                let status = response.status().as_u16();
                if (200..300).contains(&status) {
                    Ok(())
                } else {
                    Err(format!("外藩 {} 回绝（HTTP {status}）", self.name).into())
                }
            }
        }
    }

    /// HTTP：POST 一条 JSON-RPC 消息，带上名册中的请求头、会话 ID 与协议版本。
    fn post(&self, message: &Value) -> Result<ureq::http::Response<ureq::Body>, BoxError> {
        let Transport::Http {
            agent,
            url,
            headers,
            session,
            protocol,
        } = &self.transport
        else {
            unreachable!("只在 HTTP 外藩上调用");
        };
        let mut request = agent
            .post(url.as_str())
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        for (key, value) in headers {
            request = request.header(key, value);
        }
        if let Some(session) = session {
            request = request.header("Mcp-Session-Id", session);
        }
        if let Some(protocol) = protocol {
            request = request.header("MCP-Protocol-Version", protocol);
        }
        request
            .send(message.to_string())
            .map_err(|e| format!("外藩 {} 连不上：{e}", self.name).into())
    }

    /// 发一个 JSON-RPC 请求，等到同一 ID 的回复。服务发来的通知略过，它反向发来的请求一概回绝。
    fn request(&mut self, method: &str, params: Value) -> Result<Value, BoxError> {
        self.next_id += 1;
        let id = self.next_id;
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let reply = match self.transport {
            Transport::Stdio { .. } => self.request_stdio(&message, id, method)?,
            Transport::Http { .. } => self.request_http(&message, id, method)?,
        };
        reply.map_err(|text| format!("外藩 {} 回绝（{method}）：{text}", self.name).into())
    }

    fn request_stdio(
        &mut self,
        message: &Value,
        id: u64,
        method: &str,
    ) -> Result<Result<Value, String>, BoxError> {
        self.notify(message)?;
        loop {
            let Transport::Stdio { lines, .. } = &self.transport else {
                unreachable!("只在 stdio 外藩上调用");
            };
            let line = match lines.recv_timeout(TIMEOUT) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => {
                    return Err(format!("外藩 {} 逾时未回（{method}）", self.name).into());
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(format!("外藩 {} 已断开（{method}）", self.name).into());
                }
            };
            let Ok(incoming) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            match classify(&incoming, id) {
                Incoming::Reply(reply) => return Ok(reply),
                Incoming::Request(their_id) => self.notify(&refusal(their_id))?,
                Incoming::Skip => {}
            }
        }
    }

    /// HTTP：回复或是一条 JSON，或是一段 SSE 流（逐条处理，直到本请求的回复）。
    fn request_http(
        &mut self,
        message: &Value,
        id: u64,
        method: &str,
    ) -> Result<Result<Value, String>, BoxError> {
        let response = self.post(message)?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            let mut body = String::new();
            let _ = response
                .into_body()
                .into_reader()
                .take(500)
                .read_to_string(&mut body);
            return Err(
                format!("外藩 {} 回绝（{method}，HTTP {status}）：{body}", self.name).into(),
            );
        }
        if let (Some(value), Transport::Http { session, .. }) = (
            response.headers().get("mcp-session-id"),
            &mut self.transport,
        ) {
            *session = value.to_str().ok().map(str::to_owned);
        }
        let event_stream = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/event-stream"));
        let mut reader = BufReader::new(response.into_body().into_reader());
        if !event_stream {
            let mut text = String::new();
            reader.read_to_string(&mut text)?;
            let incoming: Value = serde_json::from_str(&text)
                .map_err(|e| format!("外藩 {} 的回复不是 JSON（{method}）：{e}", self.name))?;
            return match classify(&incoming, id) {
                Incoming::Reply(reply) => Ok(reply),
                _ => Err(format!("外藩 {} 答非所问（{method}）", self.name).into()),
            };
        }
        let mut data = String::new();
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 {
                return Err(format!("外藩 {} 未回复就断开了（{method}）", self.name).into());
            }
            let line = line.trim_end_matches(['\r', '\n']);
            if let Some(value) = line.strip_prefix("data:") {
                data.push_str(value.strip_prefix(' ').unwrap_or(value));
                data.push('\n');
                continue;
            }
            if !line.is_empty() || data.is_empty() {
                continue; // event:、id: 等字段与注释略过；空行为一条事件的结尾。
            }
            let event = std::mem::take(&mut data);
            let Ok(incoming) = serde_json::from_str::<Value>(&event) else {
                continue;
            };
            match classify(&incoming, id) {
                Incoming::Reply(reply) => return Ok(reply),
                Incoming::Request(their_id) => self.notify(&refusal(their_id))?,
                Incoming::Skip => {}
            }
        }
    }

    pub fn list_tools(&mut self) -> Result<Vec<RemoteTool>, BoxError> {
        let result = self.request("tools/list", json!({}))?;
        Ok(result["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                Some(RemoteTool {
                    name: t["name"].as_str()?.to_owned(),
                    description: t["description"].as_str().unwrap_or_default().to_owned(),
                    input_schema: match &t["inputSchema"] {
                        Value::Object(_) => t["inputSchema"].clone(),
                        _ => json!({ "type": "object" }),
                    },
                })
            })
            .collect())
    }

    /// 调用一件工具，合并其文本内容；服务标为出错时返回错误。
    pub fn call(&mut self, tool: &str, args_json: &str) -> Result<String, BoxError> {
        let arguments: Value = serde_json::from_str(args_json)?;
        let result = self.request(
            "tools/call",
            json!({ "name": tool, "arguments": arguments }),
        )?;
        let mut parts = Vec::new();
        for item in result["content"].as_array().into_iter().flatten() {
            match item["type"].as_str() {
                Some("text") => parts.push(item["text"].as_str().unwrap_or_default().to_owned()),
                other => parts.push(format!("〔非文本内容：{}〕", other.unwrap_or("?"))),
            }
        }
        let mut text = parts.join("\n");
        if let Some((at, _)) = text.char_indices().nth(MAX_OUTPUT) {
            text.truncate(at);
            text.push_str(&format!("\n[已截断：仅显示前 {MAX_OUTPUT} 字]"));
        }
        if result["isError"] == json!(true) {
            return Err(text.into());
        }
        Ok(text)
    }
}
