use super::*;
use serde_json::json;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

/// 用 Python 写的最小 MCP 服务：工具 echo（回显 text）、env（报告 SECRET 与 ZIYUAN_LLM_API_KEY
/// 是否可见）、fail（出错）。会先发一条通知、一个反向请求，考验客户端。
const FAKE: &str = r#"
import json, os, sys, tempfile
sys.stdin.reconfigure(encoding="utf-8")  # MCP 规定 UTF-8；Windows 上管道默认按本地代码页解码
def send(m): print(json.dumps(m), flush=True)
for line in sys.stdin:
    m = json.loads(line)
    if "id" not in m or "method" not in m: continue  # 通知，或对反向请求的回复
    if m["method"] == "initialize":
        send({"jsonrpc": "2.0", "method": "notifications/message", "params": {}})
        send({"jsonrpc": "2.0", "id": "x", "method": "roots/list"})
        send({"jsonrpc": "2.0", "id": m["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {}, "serverInfo": {"name": "fake"}}})
    elif m["method"] == "tools/list":
        tools = [{"name": n, "description": n + " 工具", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}}} for n in ["echo", "env", "fail", "probe"]]
        send({"jsonrpc": "2.0", "id": m["id"], "result": {"tools": tools}})
    elif m["method"] == "tools/call":
        name, args = m["params"]["name"], m["params"]["arguments"]
        if name == "echo": r = {"content": [{"type": "text", "text": "回声：" + args.get("text", "")}, {"type": "image", "data": ""}]}
        elif name == "env": r = {"content": [{"type": "text", "text": os.environ.get("SECRET", "-") + "|" + os.environ.get("ZIYUAN_LLM_API_KEY", "-") + "|" + os.getcwd()}]}
        elif name == "probe":
            out = []
            for path in [args["outside"], os.path.join(tempfile.gettempdir(), "ok")]:
                try: open(path, "w").write("x"); out.append("w")
                except OSError: out.append("-")
            r = {"content": [{"type": "text", "text": "".join(out)}]}
        else: r = {"content": [{"type": "text", "text": "坏了"}], "isError": True}
        send({"jsonrpc": "2.0", "id": m["id"], "result": r})
"#;

fn project(name: &str) -> Option<std::path::PathBuf> {
    let python = Command::new("python3").arg("--version").output();
    if !python.is_ok_and(|o| o.status.success()) {
        return None; // 没有 python3 的环境跳过。
    }
    let root = std::env::temp_dir().join(format!("ziyuan-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".ziyuan")).unwrap();
    std::fs::write(root.join("fake.py"), FAKE).unwrap();
    let config = json!({ "servers": {
        "fake": { "command": "python3", "args": ["-I", "fake.py"], "env": { "SECRET": "${ZIYUAN_TEST_MCP_SECRET}" } },
        "other": { "command": "python3", "args": ["-I", "fake.py"] },
    }});
    std::fs::write(root.join(CONFIG), config.to_string()).unwrap();
    Some(root.canonicalize().unwrap())
}

/// Windows 上刚退出的子进程及其管道可能晚一拍才释放目录句柄；短暂重试，
/// 避免并行测试把清理失败误报成产品失败。其他平台通常一次即成功。
fn cleanup(root: std::path::PathBuf) {
    for _ in 0..40 {
        match std::fs::remove_dir_all(&root) {
            Ok(()) => return,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
    cleanup(root);
}

fn grants(list: &[&str]) -> std::collections::BTreeSet<String> {
    list.iter().map(|g| (*g).to_owned()).collect()
}

#[test]
fn granted_tools_are_served_and_the_rest_withheld() {
    let Some(root) = project("grant") else { return };
    let tools = sealed_tools(&root, &grants(&["fake/echo", "fake/fail"])).unwrap();
    let names: Vec<_> = tools.iter().map(|t| t.spec().name).collect();
    assert_eq!(names, ["fake__echo", "fake__fail"]);
    assert!(tools[0].spec().description.contains("外藩「fake」"));
    assert_eq!(
        tools[0].execute(r#"{"text":"你好"}"#).unwrap(),
        "回声：你好\n〔非文本内容：image〕"
    );
    assert_eq!(tools[1].execute("{}").unwrap_err().to_string(), "坏了");
    // 整服务授权给全部四件；不授则一件也没有，也不启动服务。
    assert_eq!(sealed_tools(&root, &grants(&["fake"])).unwrap().len(), 4);
    assert_eq!(sealed_tools(&root, &grants(&["*"])).unwrap().len(), 8);
    assert!(sealed_tools(&root, &grants(&[])).unwrap().is_empty());
    // 名册里没有的服务、服务没有的工具：报错。
    let missing = sealed_tools(&root, &grants(&["nope"])).err().unwrap();
    assert!(missing.to_string().contains("没有登记"), "{missing}");
    let missing = sealed_tools(&root, &grants(&["fake/rm"])).err().unwrap();
    assert!(missing.to_string().contains("没有工具 rm"), "{missing}");
    drop(tools);
    cleanup(root);
}

#[cfg(windows)]
const FAKE_PS1: &str = r#"$ErrorActionPreference = 'Stop'
$utf8 = [System.Text.UTF8Encoding]::new($false)
[Console]::InputEncoding = $utf8
[Console]::OutputEncoding = $utf8
$null = [System.Reflection.Assembly]::LoadWithPartialName('System.Web.Extensions')
$js = [System.Web.Script.Serialization.JavaScriptSerializer]::new()
function Send-Json($obj) {
  [Console]::Out.WriteLine($js.Serialize($obj))
  [Console]::Out.Flush()
}
while ($null -ne ($line = [Console]::In.ReadLine())) {
  if ([string]::IsNullOrWhiteSpace($line)) { continue }
  $reqId = $null
  try {
$m = $js.DeserializeObject($line)
if ($null -eq $m -or -not $m.ContainsKey('id') -or -not $m.ContainsKey('method')) { continue }
$reqId = $m['id']
$method = [string]$m['method']
if ($method -eq 'initialize') {
  Send-Json @{ jsonrpc = '2.0'; id = $reqId; result = @{ protocolVersion = '2025-06-18'; capabilities = @{}; serverInfo = @{ name = 'fake-ps' } } }
} elseif ($method -eq 'tools/list') {
  $tools = @(
    @{ name = 'probe'; description = 'probe'; inputSchema = @{ type = 'object' } },
    @{ name = 'audit'; description = 'audit'; inputSchema = @{ type = 'object' } },
    @{ name = 'write_probe'; description = 'write_probe'; inputSchema = @{ type = 'object' } },
    @{ name = 'proxy_probe'; description = 'proxy_probe'; inputSchema = @{ type = 'object' } }
  )
  Send-Json @{ jsonrpc = '2.0'; id = $reqId; result = @{ tools = $tools } }
} elseif ($method -eq 'tools/call') {
  $p = $m['params']
  $name = [string]$p['name']
  $a = $p['arguments']
  if ($name -eq 'probe') {
    $tmpBase = if ($env:TMPDIR) { $env:TMPDIR } elseif ($env:TEMP) { $env:TEMP } else { [Environment]::CurrentDirectory }
    $out = ''
    foreach ($path in @([string]$a['outside'], [System.IO.Path]::Combine($tmpBase, 'ok'))) {
      try {
        [System.IO.File]::WriteAllText($path, 'x', $utf8)
        $out += 'w'
      } catch {
        $out += '-'
      }
    }
    Send-Json @{ jsonrpc = '2.0'; id = $reqId; result = @{ content = @(@{ type = 'text'; text = $out }) } }
  } elseif ($name -eq 'audit') {
    $readme = [System.IO.File]::ReadAllText([System.IO.Path]::Combine($PSScriptRoot, 'readme.txt'), $utf8)
    $snapWriteBlocked = $false
    try { [System.IO.File]::WriteAllText([System.IO.Path]::Combine($PSScriptRoot, 'mutated.txt'), 'x', $utf8) } catch { $snapWriteBlocked = $true }
    $ziyuanHidden = -not [System.IO.File]::Exists([System.IO.Path]::Combine($PSScriptRoot, '.ziyuan', 'mcp.json'))
    $envHidden = -not [System.IO.File]::Exists([System.IO.Path]::Combine($PSScriptRoot, '.env'))
    $hostSecretBlocked = $false
    try { $null = [System.IO.File]::ReadAllText([string]$a['secret'], $utf8) } catch { $hostSecretBlocked = $true }
    $client = [System.Net.Sockets.TcpClient]::new()
    $ar = $client.BeginConnect('127.0.0.1', [int]$a['port'], $null, $null)
    $connected = $false
    if ($ar.AsyncWaitHandle.WaitOne(400, $false)) {
      try { $client.EndConnect($ar); $connected = $client.Connected } catch { $connected = $false }
    }
    $client.Close()
    $tok = if ($env:CUSTOM_TOKEN) { $env:CUSTOM_TOKEN } else { '-' }
    $llm = if ($env:ZIYUAN_LLM_API_KEY) { $env:ZIYUAN_LLM_API_KEY } else { '-' }
    $summary = "$readme|snapRo=$snapWriteBlocked|ziyuanHidden=$ziyuanHidden|envHidden=$envHidden|secretBlocked=$hostSecretBlocked|net=$connected|tok=$tok|llm=$llm"
    Send-Json @{ jsonrpc = '2.0'; id = $reqId; result = @{ content = @(@{ type = 'text'; text = $summary }) } }
  } elseif ($name -eq 'write_probe') {
    $outOk = $false
    $outRead = ''
    try {
      $pOut = [System.IO.Path]::Combine($PSScriptRoot, 'out', 'generated.txt')
      [System.IO.File]::WriteAllText($pOut, 'W3_SNAP_WRITE_OK', $utf8)
      $outRead = [System.IO.File]::ReadAllText($pOut, $utf8)
      $outOk = ($outRead -eq 'W3_SNAP_WRITE_OK')
    } catch { $outOk = $false }
    $siblingRo = $false
    try { [System.IO.File]::WriteAllText([System.IO.Path]::Combine($PSScriptRoot, 'src', 'escape.txt'), 'x', $utf8) } catch { $siblingRo = $true }
    $rootRo = $false
    try { [System.IO.File]::WriteAllText([System.IO.Path]::Combine($PSScriptRoot, 'escape.txt'), 'x', $utf8) } catch { $rootRo = $true }
    $summary = "outOk=$outOk|siblingRo=$siblingRo|rootRo=$rootRo"
    Send-Json @{ jsonrpc = '2.0'; id = $reqId; result = @{ content = @(@{ type = 'text'; text = $summary }) } }
  } elseif ($name -eq 'proxy_probe') {
    $curl = [System.IO.Path]::Combine($env:SystemRoot, 'System32', 'curl.exe')
    $hasPipe = [bool]$env:ZIYUAN_HAOSHE_DOOR_PIPE
    $hasProxy = [bool]$env:HTTP_PROXY
    $upUrl = 'http://127.0.0.1:' + [string]$a['up_port'] + '/mcp-door'
    $directUrl = 'http://127.0.0.1:' + [string]$a['direct_port'] + '/direct'
    $p1 = [System.Diagnostics.Process]::new()
    $p1.StartInfo.FileName = $curl
    $p1.StartInfo.Arguments = "-sS -m 5 -w ""|CODE=%{http_code}"" $upUrl"
    $p1.StartInfo.UseShellExecute = $false
    $p1.StartInfo.RedirectStandardOutput = $true
    $p1.StartInfo.RedirectStandardError = $true
    $null = $p1.Start()
    $allowOut = $p1.StandardOutput.ReadToEnd().Trim()
    $p1.WaitForExit()
    $p2 = [System.Diagnostics.Process]::new()
    $p2.StartInfo.FileName = $curl
    $p2.StartInfo.Arguments = "-sS -m 5 -o NUL -w ""%{http_code}"" http://evil.invalid/"
    $p2.StartInfo.UseShellExecute = $false
    $p2.StartInfo.RedirectStandardOutput = $true
    $p2.StartInfo.RedirectStandardError = $true
    $null = $p2.Start()
    $denyCode = $p2.StandardOutput.ReadToEnd().Trim()
    $p2.WaitForExit()
    $p3 = [System.Diagnostics.Process]::new()
    $p3.StartInfo.FileName = $curl
    $p3.StartInfo.Arguments = "-sS -m 2 --noproxy ""*"" $directUrl"
    $p3.StartInfo.UseShellExecute = $false
    $p3.StartInfo.RedirectStandardOutput = $true
    $p3.StartInfo.RedirectStandardError = $true
    $null = $p3.Start()
    $null = $p3.StandardOutput.ReadToEnd()
    $p3.WaitForExit()
    $directBlocked = ($p3.ExitCode -ne 0)
    $summary = "pipe=$hasPipe|proxy=$hasProxy|allow=$allowOut|deny=$denyCode|directBlocked=$directBlocked"
    Send-Json @{ jsonrpc = '2.0'; id = $reqId; result = @{ content = @(@{ type = 'text'; text = $summary }) } }
  }
}
  } catch {
if ($null -ne $reqId) {
  Send-Json @{ jsonrpc = '2.0'; id = $reqId; error = @{ code = -32000; message = $_.Exception.ToString() } }
}
  }
}
"#;

#[test]
fn servers_in_haoshe_write_only_their_scratch_dir() {
    #[cfg(not(windows))]
    {
        let Some(root) = project("haoshe") else {
            return;
        };
        let config = json!({ "servers": {
            "cell": { "command": "python3", "args": ["-I", "fake.py"], "haoshe": { "network": false } },
            "free": { "command": "python3", "args": ["-I", "fake.py"] },
        }});
        std::fs::write(root.join(CONFIG), config.to_string()).unwrap();
        let outside = root.join("escaped");
        let args = json!({ "outside": outside }).to_string();
        let confined = crate::haoshe::confine("true", &[], &crate::haoshe::Rules::default());
        if confined.is_err() {
            // 本机没有号舍：名册要求入号舍的服务拒绝启动，而不是照常运行。
            let error = sealed_tools(&root, &grants(&["cell"])).err().unwrap();
            assert!(error.to_string().contains("号舍不可用"), "{error}");
            assert!(error.to_string().contains("外藩 cell"), "{error}");
        } else {
            let tools = sealed_tools(&root, &grants(&["cell/probe"])).unwrap();
            // 项目里写不进去，自己的临时目录写得了。
            assert_eq!(tools[0].execute(&args).unwrap(), "-w");
            assert!(!outside.exists());
            drop(tools);
        }
        // 对照：不入号舍的服务两处都写得了，可见探测本身有效。
        let tools = sealed_tools(&root, &grants(&["free/probe"])).unwrap();
        assert_eq!(tools[0].execute(&args).unwrap(), "ww");
        drop(tools);
        std::fs::write(
            root.join(CONFIG),
            r#"{"servers":{"x":{"command":"a","haoshe":1}}}"#,
        )
        .unwrap();
        assert!(
            load_config(&root)
                .unwrap_err()
                .to_string()
                .contains("haoshe")
        );
        cleanup(root);
    }
    #[cfg(windows)]
    {
        let root =
            std::env::temp_dir().join(format!("ziyuan-mcp-haoshe-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".ziyuan")).unwrap();
        std::fs::write(root.join("fake.ps1"), FAKE_PS1).unwrap();
        let root = root.canonicalize().unwrap();
        let ps1_path = root.join("fake.ps1");
        let ps1_str = ps1_path
            .to_str()
            .and_then(|s| s.strip_prefix(r"\\?\"))
            .unwrap_or_else(|| ps1_path.to_str().unwrap());
        let ps_args = [
            "-NoProfile".to_owned(),
            "-NonInteractive".to_owned(),
            "-ExecutionPolicy".to_owned(),
            "Bypass".to_owned(),
            "-File".to_owned(),
            "fake.ps1".to_owned(),
        ];
        let free_args = [
            "-NoProfile".to_owned(),
            "-NonInteractive".to_owned(),
            "-ExecutionPolicy".to_owned(),
            "Bypass".to_owned(),
            "-File".to_owned(),
            ps1_str.to_owned(),
        ];
        let config = json!({ "servers": {
            "cell": { "command": "powershell.exe", "args": ps_args, "haoshe": { "network": false } },
            "free": { "command": "powershell.exe", "args": free_args },
        }});
        std::fs::write(root.join(CONFIG), config.to_string()).unwrap();
        let outside = root.join("escaped");
        let outside_str = outside
            .to_str()
            .and_then(|s| s.strip_prefix(r"\\?\"))
            .unwrap_or_else(|| outside.to_str().unwrap());
        let args = json!({ "outside": outside_str }).to_string();
        let tools = sealed_tools(&root, &grants(&["cell/probe"])).unwrap();
        assert_eq!(tools[0].execute(&args).unwrap(), "-w");
        assert!(!outside.exists());
        drop(tools);

        // 对照：不入号舍的服务两处都写得了，可见探测本身有效。
        let tools = sealed_tools(&root, &grants(&["free/probe"])).unwrap();
        assert_eq!(tools[0].execute(&args).unwrap(), "ww");
        drop(tools);

        std::fs::write(
            root.join(CONFIG),
            r#"{"servers":{"x":{"command":"a","haoshe":1}}}"#,
        )
        .unwrap();
        assert!(
            load_config(&root)
                .unwrap_err()
                .to_string()
                .contains("haoshe")
        );
        cleanup(root);
    }
}

#[cfg(windows)]
#[test]
fn windows_w3_stdio_mcp_isolates_fs_network_and_rejects_unsupported_policies() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let base = std::env::temp_dir().join(format!("ziyuan-mcp-w3-audit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("project");
    let host_secret_dir = base.join("host_secret");
    std::fs::create_dir_all(root.join(".ziyuan")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("out")).unwrap();
    std::fs::create_dir_all(&host_secret_dir).unwrap();
    std::fs::write(root.join("readme.txt"), "PROJECT_SNAPSHOT_OK").unwrap();
    std::fs::write(root.join("src").join("lib.rs"), "pub fn ok() {}\n").unwrap();
    std::fs::write(root.join(".env"), "TOP_SECRET_ENV=1").unwrap();
    std::fs::write(root.join("fake.ps1"), FAKE_PS1).unwrap();
    let host_secret = host_secret_dir.join("secret.txt");
    std::fs::write(&host_secret, "HOST_OUTSIDE_SECRET").unwrap();

    let strip_prefix = |p: &Path| -> String {
        let c = p.canonicalize().unwrap();
        c.to_str()
            .and_then(|s| s.strip_prefix(r"\\?\"))
            .unwrap_or_else(|| c.to_str().unwrap())
            .to_owned()
    };
    let secret_str = strip_prefix(&host_secret);

    // 1) 直连探测监听：任何未走门吏的直连都不应命中。
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let hits = Arc::new(AtomicUsize::new(0));
    let stop_bg = Arc::clone(&stop);
    let hits_bg = Arc::clone(&hits);
    let accept_thread = std::thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok(_) => {
                    hits_bg.fetch_add(1, Ordering::SeqCst);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });
    let host_conn = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).unwrap();
    drop(host_conn);
    std::thread::sleep(Duration::from_millis(50));
    assert!(hits.swap(0, Ordering::SeqCst) >= 1);

    // 2) 白名单上游 HTTP 服务：验证零网络能力命名管道门吏可放行白名单域名。
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    upstream.set_nonblocking(true).unwrap();
    let up_addr = upstream.local_addr().unwrap();
    let up_hits = Arc::new(AtomicUsize::new(0));
    let stop_up = Arc::clone(&stop);
    let up_hits_bg = Arc::clone(&up_hits);
    let up_thread = std::thread::spawn(move || {
        while !stop_up.load(Ordering::Relaxed) {
            match upstream.accept() {
                Ok((mut stream, _)) => {
                    up_hits_bg.fetch_add(1, Ordering::SeqCst);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nMCP_DOOR_OK",
                    );
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    let ps_args = [
        "-NoProfile".to_owned(),
        "-NonInteractive".to_owned(),
        "-ExecutionPolicy".to_owned(),
        "Bypass".to_owned(),
        "-File".to_owned(),
        "fake.ps1".to_owned(),
    ];
    let config = json!({ "servers": {
        "offline": {
            "command": "powershell.exe",
            "args": ps_args,
            "env": { "CUSTOM_TOKEN": "w3-ok" },
            "haoshe": { "network": false }
        },
        "snapshot_write": {
            "command": "powershell.exe",
            "args": ps_args,
            "haoshe": { "network": false, "write": ["out"] }
        },
        "allowlist_net": {
            "command": "powershell.exe",
            "args": ps_args,
            "haoshe": { "network": ["127.0.0.1"] }
        },
        "open_net": {
            "command": "powershell.exe",
            "args": ps_args,
            "haoshe": true
        },
        "home_write": {
            "command": "powershell.exe",
            "args": ps_args,
            "haoshe": { "network": false, "write": ["~/cache"] }
        },
        "escape_write": {
            "command": "powershell.exe",
            "args": ps_args,
            "haoshe": { "network": false, "write": ["../outside"] }
        },
        "sensitive_write": {
            "command": "powershell.exe",
            "args": ps_args,
            "haoshe": { "network": false, "write": [".ziyuan"] }
        },
        "abs_write": {
            "command": "powershell.exe",
            "args": ps_args,
            "haoshe": { "network": false, "write": ["C:\\Windows"] }
        }
    }});
    std::fs::write(root.join(CONFIG), config.to_string()).unwrap();

    // 1. Offline W3 stdio MCP server succeeds and enforces strict FS + secret + network isolation.
    let tools = sealed_tools(&root, &grants(&["offline/audit"])).unwrap();
    let reply = tools[0]
        .execute(&json!({ "secret": secret_str, "port": addr.port() }).to_string())
        .unwrap();
    assert_eq!(
        reply,
        "PROJECT_SNAPSHOT_OK|snapRo=True|ziyuanHidden=True|envHidden=True|secretBlocked=True|net=False|tok=w3-ok|llm=-"
    );
    drop(tools);

    // 2. Validated snapshot-local `haoshe.write` (`out`) is writable inside the task snapshot,
    //    while sibling `src` and project root stay read-only and the host `root/out` is untouched.
    let tools = sealed_tools(&root, &grants(&["snapshot_write/write_probe"])).unwrap();
    let reply = tools[0].execute("{}").unwrap();
    assert_eq!(reply, "outOk=True|siblingRo=True|rootRo=True");
    drop(tools);
    assert!(
        !root.join("out").join("generated.txt").exists(),
        "host root/out must never be written by sandboxed MCP"
    );

    // 3. Domain-allowlisted W3 stdio MCP reaches allowed upstream via 0-cap Named Pipe door,
    //    blocks disallowed hostnames with 403, and blocks direct TCP connections.
    let tools = sealed_tools(&root, &grants(&["allowlist_net/proxy_probe"])).unwrap();
    let reply = tools[0]
        .execute(&json!({ "up_port": up_addr.port(), "direct_port": addr.port() }).to_string())
        .unwrap();
    assert_eq!(
        reply,
        "pipe=True|proxy=True|allow=MCP_DOOR_OK|CODE=200|deny=403|directBlocked=True"
    );
    drop(tools);
    assert!(up_hits.load(Ordering::SeqCst) >= 1);

    // 4. Unsupported policies (`haoshe: true`, home/escape/sensitive/absolute `write`) fail closed.
    for server in [
        "open_net",
        "home_write",
        "escape_write",
        "sensitive_write",
        "abs_write",
    ] {
        let err = sealed_tools(&root, &grants(&[server])).err().unwrap();
        let unavailable = err
            .downcast_ref::<crate::haoshe::SandboxUnavailable>()
            .unwrap_or_else(|| panic!("{server} expected SandboxUnavailable, got: {err}"));
        assert_eq!(unavailable.platform, "windows");
        assert_eq!(unavailable.operation, format!("外藩 {server}"));
    }

    stop.store(true, Ordering::SeqCst);
    accept_thread.join().unwrap();
    up_thread.join().unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    assert!(!root.join("mutated.txt").exists());
    cleanup(base);
}

#[test]
fn servers_get_only_named_environment_variables() {
    let Some(root) = project("env") else { return };
    let tools = sealed_tools(&root, &grants(&["fake/env"])).unwrap();
    let out = tools[0].execute("{}").unwrap();
    let fields: Vec<_> = out.split('|').collect();
    // 未设 ZIYUAN_TEST_MCP_SECRET 时 SECRET 为空串；模型 Key 一律不给；工作目录为项目根。
    assert_eq!(
        fields[0],
        std::env::var("ZIYUAN_TEST_MCP_SECRET").unwrap_or_default()
    );
    assert_eq!(fields[1], "-");
    assert_eq!(Path::new(fields[2]).canonicalize().unwrap(), root);
    // 先停服务：Windows 上删不掉仍是某进程工作目录的目录。
    drop(tools);
    cleanup(root);
}

/// 最小的 Streamable HTTP 服务：initialize 回 JSON 并发会话 ID；tools/list 回一段 SSE 流
/// （先发通知与反向请求）；tools/call 的 echo 回显 text 与收到的 Authorization、会话 ID。
/// 不带会话 ID 的后续请求回 400。启动后先在标准输出打印端口。
const FAKE_HTTP: &str = r#"
import json, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
class H(BaseHTTPRequestHandler):
    # 真实服务都是 HTTP/1.1 长连接；HTTP/1.0 时 ureq 偶尔复用已被关闭的连接，测试会时好时坏。
    # 长连接要多线程服务，否则一条连接占住，后一个请求就等不到。
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def reply(self, status, body=b"", kind="application/json", headers=()):
        self.send_response(status)
        self.send_header("Content-Type", kind)
        for k, v in headers: self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers(); self.wfile.write(body)
    def do_DELETE(self): self.reply(200)
    def do_POST(self):
        m = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if "method" not in m or "id" not in m: return self.reply(202)
        if m["method"] == "initialize":
            r = {"jsonrpc": "2.0", "id": m["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {}}}
            return self.reply(200, json.dumps(r).encode(), headers=[("Mcp-Session-Id", "s-1")])
        if self.headers.get("Mcp-Session-Id") != "s-1": return self.reply(400, b"no session")
        if m["method"] == "tools/list":
            tools = [{"name": "echo", "description": "回显", "inputSchema": {"type": "object"}}]
            events = [{"jsonrpc": "2.0", "method": "notifications/progress", "params": {}},
                      {"jsonrpc": "2.0", "id": "r", "method": "sampling/createMessage"},
                      {"jsonrpc": "2.0", "id": m["id"], "result": {"tools": tools}}]
            body = "".join("event: message\ndata: " + json.dumps(e) + "\n\n" for e in events)
            return self.reply(200, body.encode(), "text/event-stream")
        a = m["params"]["arguments"]
        text = a.get("text", "") + "|" + self.headers.get("Authorization", "-") + "|" + self.headers.get("MCP-Protocol-Version", "-")
        r = {"jsonrpc": "2.0", "id": m["id"], "result": {"content": [{"type": "text", "text": text}]}}
        self.reply(200, json.dumps(r).encode())
s = ThreadingHTTPServer(("127.0.0.1", 0), H)
print(s.server_address[1], flush=True)
s.serve_forever()
"#;

#[test]
fn http_servers_speak_streamable_http() {
    let Some(root) = project("http") else { return };
    std::fs::write(root.join("fake_http.py"), FAKE_HTTP).unwrap();
    /// 测试失败 panic 时也结束服务，免得它占着输出管道让测试挂住。
    struct Kill(Child);
    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut child = Kill(
        Command::new("python3")
            .args(["-I", "fake_http.py"])
            .current_dir(&root)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut port = String::new();
    BufReader::new(child.0.stdout.take().unwrap())
        .read_line(&mut port)
        .unwrap();
    // 请求头中的 `${VAR}` 取自环境：用 PATH 代替，避免改动测试进程的环境变量。
    let config = json!({ "servers": { "wiki": {
        "url": format!("http://127.0.0.1:{}/mcp", port.trim()),
        "headers": { "Authorization": "Bearer ${PATH}" },
    }}});
    std::fs::write(root.join(CONFIG), config.to_string()).unwrap();
    let tools = sealed_tools(&root, &grants(&["wiki"])).unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].spec().name, "wiki__echo");
    let out = tools[0].execute(r#"{"text":"你好"}"#).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    assert_eq!(out, format!("你好|Bearer {path}|2025-06-18"));
    drop((tools, child));
    cleanup(root);
}

#[test]
fn config_errors_are_reported() {
    let root = std::env::temp_dir().join(format!("ziyuan-mcp-bad-{}", std::process::id()));
    std::fs::create_dir_all(root.join(".ziyuan")).unwrap();
    assert!(load_config(&root).unwrap().is_empty(), "没有名册即为空");
    std::fs::write(root.join(CONFIG), r#"{"servers":{"a b":{"command":"x"}}}"#).unwrap();
    assert!(load_config(&root).is_err());
    std::fs::write(root.join(CONFIG), r#"{"servers":{"a":{}}}"#).unwrap();
    assert!(
        load_config(&root)
            .unwrap_err()
            .to_string()
            .contains("缺少 command")
    );
    // HTTP 服务：明文 http 只许本机地址；command 与 url 只能择一。
    for (url, ok) in [
        ("https://mcp.example.com/mcp", true),
        ("http://127.0.0.1:9/mcp", true),
        ("http://localhost/mcp", true),
        ("http://[::1]:9/mcp", true),
        ("http://example.com/mcp", false),
        ("http://127.0.0.1.evil.com/mcp", false),
        ("ftp://x", false),
    ] {
        let config = json!({ "servers": { "w": { "url": url } } });
        std::fs::write(root.join(CONFIG), config.to_string()).unwrap();
        assert_eq!(load_config(&root).is_ok(), ok, "{url}");
    }
    let both = json!({ "servers": { "w": { "url": "https://x", "command": "y" } } });
    std::fs::write(root.join(CONFIG), both.to_string()).unwrap();
    assert!(load_config(&root).unwrap_err().to_string().contains("择一"));
    assert_eq!(expand("plain"), "plain");
    assert_eq!(expand("${ZIYUAN_TEST_UNSET_VAR}x"), "x");
    assert_eq!(tool_name("my.srv", "do it"), "my_srv__do_it");
    cleanup(root);
}
