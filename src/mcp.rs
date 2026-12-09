//! Minimal MCP (Model Context Protocol) client over stdio, used for "connectors".
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const MAX_RESULT_CHARS: usize = 24_000;
const INIT_TIMEOUT: Duration = Duration::from_secs(45);
const CALL_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Connector {
    pub name: String,
    /// Executable followed by its arguments; "double" and 'single' quotes group words.
    pub command: String,
    pub enabled: bool,
    /// Run this connector's tools without asking each time.
    pub auto_approve: bool,
}

#[derive(Clone)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

pub struct Client {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
    next_id: u64,
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Desktop launchers don't load shell profiles, so tools installed via nvm,
/// uv or cargo are missing from PATH. Add the usual per-user locations.
fn extended_path() -> std::ffi::OsString {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(std::path::PathBuf::from(appdata).join("npm"));
        }
        for var in ["ProgramFiles", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var).map(std::path::PathBuf::from) {
                dirs.push(base.join("nodejs"));
                dirs.push(base.join("Programs").join("nodejs"));
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        if let Ok(rd) = std::fs::read_dir(home.join(".nvm/versions/node")) {
            let mut v: Vec<_> = rd.flatten().map(|e| e.path().join("bin")).collect();
            v.sort();
            v.reverse();
            dirs.extend(v);
        }
        for d in [".local/bin", ".cargo/bin", ".volta/bin", ".bun/bin", ".pyenv/shims", ".local/share/uv/tools"] {
            dirs.push(home.join(d));
        }
    }
    dirs.extend(["/usr/local/bin", "/snap/bin"].map(std::path::PathBuf::from));
    dirs.retain(|d| d.is_dir());
    if let Some(cur) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&cur));
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// Windows only runs `.exe` files by bare name; tools like `npx` are `.cmd` shims, so look them up in PATH.
fn resolve_program(program: &str, path: &std::ffi::OsStr) -> std::ffi::OsString {
    if cfg!(windows) && std::path::Path::new(program).extension().is_none() && !program.contains(['/', '\\']) {
        for dir in std::env::split_paths(path) {
            for ext in ["exe", "cmd", "bat"] {
                let candidate = dir.join(format!("{program}.{ext}"));
                if candidate.is_file() {
                    return candidate.into_os_string();
                }
            }
        }
    }
    program.into()
}

/// Splits a command line on whitespace, honouring "double" and 'single' quotes (no shell, no expansion).
pub fn split_command(s: &str) -> Result<Vec<String>, String> {
    let (mut out, mut cur, mut quote, mut has) = (Vec::new(), String::new(), None, false);
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                has = true;
            }
            (None, c) if c.is_whitespace() => {
                if has || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if quote.is_some() {
        return Err("Unclosed quote in command".into());
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

impl Client {
    pub fn start(command: &str) -> Result<Client, String> {
        let argv = split_command(command)?;
        let mut parts = argv.iter();
        let program = parts.next().ok_or("Empty command")?;
        let path = extended_path();
        let mut cmd = Command::new(resolve_program(program, &path));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(crate::util::CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .args(parts)
            .env("PATH", &path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Cannot start `{program}`: {e}"))?;
        let stdin = child.stdin.take().ok_or("No stdin")?;
        let stdout = child.stdout.take().ok_or("No stdout")?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        let mut c = Client { child, stdin, rx, next_id: 1 };
        c.request(
            "initialize",
            json!({"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "marvin", "version": env!("CARGO_PKG_VERSION")}}),
            INIT_TIMEOUT,
        )?;
        c.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(c)
    }

    fn send(&mut self, v: &Value) -> Result<(), String> {
        let mut line = v.to_string();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).and_then(|_| self.stdin.flush()).map_err(|e| e.to_string())
    }

    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let msg = self.rx.recv_timeout(left).map_err(|_| format!("`{method}` timed out or the server exited"))?;
            if msg["id"] == json!(id) {
                if let Some(e) = msg["error"]["message"].as_str() {
                    return Err(e.to_string());
                }
                return Ok(msg["result"].clone());
            }
            // Server-initiated requests are unsupported: refuse them rather than hang the server.
            if msg.get("method").is_some() && msg.get("id").is_some() {
                let _ = self.send(&json!({"jsonrpc": "2.0", "id": msg["id"], "error": {"code": -32601, "message": "Not supported"}}));
            }
        }
    }

    pub fn list_tools(&mut self) -> Result<Vec<Tool>, String> {
        let r = self.request("tools/list", json!({}), INIT_TIMEOUT)?;
        Ok(r["tools"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|t| {
                        Some(Tool {
                            name: t["name"].as_str()?.to_string(),
                            description: t["description"].as_str().unwrap_or("").to_string(),
                            schema: t["inputSchema"].clone(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn call(&mut self, name: &str, args: Value) -> Result<String, String> {
        let r = self.request("tools/call", json!({"name": name, "arguments": args}), CALL_TIMEOUT)?;
        let mut out = String::new();
        for part in r["content"].as_array().into_iter().flatten() {
            match part["type"].as_str() {
                Some("text") => out.push_str(part["text"].as_str().unwrap_or("")),
                Some(other) => out.push_str(&format!("[{other} content omitted]")),
                None => {}
            }
            out.push('\n');
        }
        if out.chars().count() > MAX_RESULT_CHARS {
            out = out.chars().take(MAX_RESULT_CHARS).collect::<String>() + "\n[truncated]";
        }
        if r["isError"].as_bool() == Some(true) {
            return Err(out.trim().to_string());
        }
        Ok(out.trim().to_string())
    }
}

/// Starts a connector briefly and reports how many tools it exposes.
pub fn probe(command: &str) -> Result<usize, String> {
    Client::start(command)?.list_tools().map(|t| t.len())
}

/// Tools of all running connectors, addressed to Ollama as `<connector>__<tool>`.
pub struct Toolbox {
    clients: Vec<(String, Client)>,
    tools: Vec<(String, String, Tool)>,
}

fn slug(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    t.chars().take(24).collect()
}

impl Toolbox {
    pub fn start(connectors: &[Connector], mut warn: impl FnMut(String)) -> Toolbox {
        let mut tb = Toolbox { clients: Vec::new(), tools: Vec::new() };
        for c in connectors.iter().filter(|c| c.enabled) {
            match Client::start(&c.command).and_then(|mut cl| cl.list_tools().map(|t| (cl, t))) {
                Ok((cl, tools)) => {
                    let prefix = slug(&c.name);
                    for t in tools {
                        tb.tools.push((format!("{prefix}__{}", slug(&t.name)), c.name.clone(), t));
                    }
                    tb.clients.push((c.name.clone(), cl));
                }
                Err(e) => warn(format!("Connector “{}” unavailable: {e}", c.name)),
            }
        }
        tb
    }

    pub fn ollama_tools(&self) -> Vec<Value> {
        self.tools
            .iter()
            .map(|(full, conn, t)| {
                let desc = format!("[{conn}] {}", t.description);
                let params = if t.schema.is_object() { t.schema.clone() } else { json!({"type": "object", "properties": {}}) };
                json!({"type": "function", "function": {"name": full, "description": desc, "parameters": params}})
            })
            .collect()
    }

    /// (connector name, tool name) behind a prefixed tool name.
    pub fn lookup(&self, full: &str) -> Option<(String, String)> {
        self.tools.iter().find(|(f, _, _)| f == full).map(|(_, c, t)| (c.clone(), t.name.clone()))
    }

    /// Returns (label for the UI, result text for the model).
    pub fn call(&mut self, full: &str, args: Value) -> (String, String) {
        let Some((_, conn, tool)) = self.tools.iter().find(|(f, _, _)| f == full) else {
            return (full.to_string(), format!("Unknown tool {full}"));
        };
        let (conn, tool_name) = (conn.clone(), tool.name.clone());
        let label = format!("{conn} · {tool_name}");
        let Some((_, client)) = self.clients.iter_mut().find(|(n, _)| *n == conn) else {
            return (label, "Connector not running".into());
        };
        let text = match client.call(&tool_name, args) {
            Ok(t) => t,
            Err(e) => format!("Error: {e}"),
        };
        (label, text)
    }
}

#[cfg(test)]
mod tests {
    use super::split_command;

    #[test]
    fn splits_with_quotes() {
        assert_eq!(split_command(r#"npx -y srv "/my dir/x" 'a b'"#).unwrap(), ["npx", "-y", "srv", "/my dir/x", "a b"]);
        assert!(split_command("a \"b").is_err());
    }
}
