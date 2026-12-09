use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use crate::net::CONNECT_TIMEOUT;
use std::io::{BufRead, BufReader, Read};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Message {
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub thinking: String,
    #[serde(default)]
    pub sources: Vec<Source>,
    /// Legacy tool labels from chats saved before `tool_calls` existed.
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub tool_calls: Vec<ToolRecord>,
    /// Shown in the UI but never sent back to the model.
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub stats: Stats,
    /// Replaced by a summary: kept in the file but neither shown nor sent to the model.
    #[serde(default)]
    pub archived: bool,
    /// Summary standing in for the archived messages before it.
    #[serde(default)]
    pub summary: bool,
}

impl Message {
    /// The message as Ollama expects it: file text is appended, images go in `images`.
    pub fn to_api(&self) -> Value {
        let mut content = self.content.clone();
        let mut images = Vec::new();
        for a in &self.attachments {
            match (&a.text, &a.image) {
                (Some(t), _) => content.push_str(&format!("\n\n<file name=\"{}\">\n{t}\n</file>", a.name.replace('"', "'"))),
                (_, Some(img)) => images.push(img.clone()),
                _ => {}
            }
        }
        let mut v = json!({"role": self.role, "content": content});
        if !images.is_empty() {
            v["images"] = json!(images);
        }
        v
    }
}

/// A file attached to a user message: either extracted text or a base64 image.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Attachment {
    pub name: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ToolRecord {
    pub label: String,
    pub args: String,
    pub result: String,
}

/// Generation statistics reported by Ollama, summed over tool rounds.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Stats {
    pub eval_count: u64,
    pub eval_ms: u64,
    pub prompt_tokens: u64,
}

impl Stats {
    pub fn add(&mut self, o: &Stats) {
        self.eval_count += o.eval_count;
        self.eval_ms += o.eval_ms;
        self.prompt_tokens = o.prompt_tokens;
    }

    pub fn tokens_per_sec(&self) -> Option<f64> {
        (self.eval_ms > 0).then(|| self.eval_count as f64 / (self.eval_ms as f64 / 1000.0))
    }

    pub fn is_empty(&self) -> bool {
        self.eval_count == 0 && self.prompt_tokens == 0
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Source {
    pub title: String,
    pub url: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Decision {
    Once,
    Always,
    Deny,
}

/// A tool call waiting for the user's permission; the worker thread blocks on `reply`.
pub struct Approval {
    pub connector: String,
    pub tool: String,
    pub args: String,
    pub reply: Sender<Decision>,
}

pub enum Event {
    Token(String),
    Thinking(String),
    Status(String),
    Sources(Vec<Source>),
    Tool(ToolRecord),
    Stats(Stats),
    Approval(Approval),
    Remember(String),
    /// (chat id, title the chat had when generation started, generated title)
    Title(u64, String, String),
    /// Discard what the current reply has streamed so far because the request is being retried.
    Reset,
    /// (chat id, indices of the messages that were summarised, summary or error)
    Compacted(u64, Vec<usize>, Result<String, String>),
    Done,
    Error(String),
}

/// Sampling and runtime options sent with every request.
#[derive(Clone, Default)]
pub struct GenParams {
    pub num_ctx: u32,
    pub temperature: Option<f32>,
    pub seed: u32,
    pub keep_alive: String,
    pub think: bool,
}

impl GenParams {
    fn apply(&self, body: &mut Value) {
        let mut o = serde_json::Map::new();
        if self.num_ctx > 0 {
            o.insert("num_ctx".into(), json!(self.num_ctx));
        }
        if let Some(t) = self.temperature {
            o.insert("temperature".into(), json!(t));
        }
        if self.seed > 0 {
            o.insert("seed".into(), json!(self.seed));
        }
        if !o.is_empty() {
            body["options"] = Value::Object(o);
        }
        // Reloading a large model takes many seconds, so keep it warm longer than Ollama's 5 minute default.
        let k = self.keep_alive.trim();
        let k = if k.is_empty() { DEFAULT_KEEP_ALIVE } else { k };
        // Ollama takes a number of seconds (negative = forever) or a duration string like "30m".
        body["keep_alive"] = k.parse::<i64>().map(|n| json!(n)).unwrap_or_else(|_| json!(k));
    }
}

const DEFAULT_KEEP_ALIVE: &str = "30m";

/// Waits between retries when the server fails before replying (the model runner crashed or was evicted while loading).
const RETRY_WAITS: [u64; 2] = [3, 10];

/// Models that reason fast enough to think by default (mixture-of-experts with ~3B active parameters, gpt-oss).
/// Other models, including dense qwen3.x, can think for minutes before the first visible word, so they start without.
pub fn thinks_by_default(model: &str) -> bool {
    let m = model.to_lowercase();
    m.contains("gpt-oss") || (m.contains("qwen3") && m.contains("a3b"))
}

/// Upper bound for a streamed reply, so a misbehaving server cannot exhaust memory.
const MAX_STREAM_BYTES: u64 = 64 * 1024 * 1024;

pub fn list_models(host: &str) -> Result<Vec<String>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let v: serde_json::Value = agent
        .get(format!("{host}/api/tags"))
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())?;
    Ok(v["models"]
        .as_array()
        .map(|a| a.iter().filter_map(|m| m["name"].as_str().map(String::from)).collect())
        .unwrap_or_default())
}

#[derive(Default)]
pub struct Outcome {
    pub content: String,
    pub tool_calls: Vec<serde_json::Value>,
    pub error: Option<String>,
    pub stopped: bool,
}

/// Streams one chat round; `messages` are already prepared (system prompt included).
/// Tokens are emitted as they arrive; tool calls requested by the model are returned.
pub fn stream_chat(
    host: &str,
    model: &str,
    messages: &[serde_json::Value],
    tools: &[serde_json::Value],
    params: &GenParams,
    stop: &AtomicBool,
    mut emit: impl FnMut(Event),
) -> Outcome {
    let mut out = Outcome::default();
    let mut body = json!({ "model": model, "messages": messages, "stream": true });
    if !tools.is_empty() {
        body["tools"] = json!(tools);
    }
    params.apply(&mut body);
    body["think"] = json!(params.think);
    let agent = agent(None);
    let url = format!("{host}/api/chat");
    let mut retries = RETRY_WAITS.iter();
    let resp = loop {
        let mut resp = match agent.post(&url).send_json(&body) {
            Ok(r) => r,
            Err(e) => {
                out.error = Some(format!("Cannot reach Ollama at {host}: {e}"));
                return out;
            }
        };
        if resp.status().is_success() {
            break resp;
        }
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        let msg = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v["error"].as_str().map(String::from));
        if resp.status().as_u16() == 400 && msg.as_deref().is_some_and(|m| m.contains("think")) && body.get("think").is_some() {
            // The model has no thinking mode, so ask again without the option.
            body.as_object_mut().map(|o| o.remove("think"));
            continue;
        }
        if resp.status().is_server_error() {
            if let Some(wait) = retries.next() {
                if !sleep_unless_stopped(Duration::from_secs(*wait), stop) {
                    continue;
                }
                out.stopped = true;
                return out;
            }
        }
        out.error = Some(msg.unwrap_or_else(|| format!("Ollama returned {}", resp.status())));
        return out;
    };
    out.stopped = each_json(resp, stop, |v| {
        if let Some(err) = v["error"].as_str() {
            out.error = Some(err.to_string());
            return false;
        }
        if let Some(t) = v["message"]["thinking"].as_str() {
            if !t.is_empty() {
                emit(Event::Thinking(t.to_string()));
            }
        }
        if let Some(t) = v["message"]["content"].as_str() {
            if !t.is_empty() {
                out.content.push_str(t);
                emit(Event::Token(t.to_string()));
            }
        }
        if let Some(calls) = v["message"]["tool_calls"].as_array() {
            out.tool_calls.extend(calls.iter().cloned());
        }
        if v["done"].as_bool() == Some(true) {
            let stats = Stats {
                eval_count: v["eval_count"].as_u64().unwrap_or(0),
                eval_ms: v["eval_duration"].as_u64().unwrap_or(0) / 1_000_000,
                prompt_tokens: v["prompt_eval_count"].as_u64().unwrap_or(0),
            };
            if !stats.is_empty() {
                emit(Event::Stats(stats));
            }
            return false;
        }
        true
    });
    out
}


/// Sleeps in short slices; returns true if `stop` was raised meanwhile.
fn sleep_unless_stopped(total: Duration, stop: &AtomicBool) -> bool {
    let end = std::time::Instant::now() + total;
    while std::time::Instant::now() < end {
        if stop.load(Ordering::Relaxed) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    stop.load(Ordering::Relaxed)
}

/// Reads newline-delimited JSON on a helper thread so `stop` is honoured even when the
/// server goes quiet. `f` returns false to end the stream. Returns true if stopped by the user.
fn each_json(resp: ureq::http::Response<ureq::Body>, stop: &AtomicBool, mut f: impl FnMut(Value) -> bool) -> bool {
    let reader = BufReader::new(resp.into_body().into_reader().take(MAX_STREAM_BYTES));
    let (ltx, lrx) = channel();
    std::thread::spawn(move || {
        for line in reader.lines() {
            if ltx.send(line).is_err() {
                break;
            }
        }
    });
    loop {
        if stop.load(Ordering::Relaxed) {
            return true;
        }
        let line = match lrx.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(l)) => l,
            Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => return false,
            Err(RecvTimeoutError::Timeout) => continue,
        };
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if !f(v) {
                return false;
            }
        }
    }
}

fn agent(global: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .http_status_as_error(false)
        .timeout_global(global)
        .build()
        .into()
}

fn error_text(resp: &mut ureq::http::Response<ureq::Body>) -> String {
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| v["error"].as_str().map(String::from))
        .unwrap_or_else(|| format!("Ollama returned {}", resp.status()))
}

/// Same model despite an implicit ":latest" tag.
pub fn same_model(a: &str, b: &str) -> bool {
    let norm = |s: &str| if s.contains(':') { s.to_string() } else { format!("{s}:latest") };
    norm(a) == norm(b)
}

/// Names of the models Ollama currently holds in memory.
pub fn loaded_models(host: &str) -> Vec<String> {
    let Ok(mut resp) = agent(Some(Duration::from_secs(10))).get(format!("{host}/api/ps")).call() else { return Vec::new() };
    let v: Value = resp.body_mut().read_json().unwrap_or_default();
    v["models"]
        .as_array()
        .map(|a| a.iter().filter_map(|m| m["model"].as_str().or(m["name"].as_str()).map(String::from)).collect())
        .unwrap_or_default()
}

/// Frees a model's memory right away.
pub fn unload_model(host: &str, name: &str) {
    let _ = agent(Some(Duration::from_secs(60))).post(format!("{host}/api/generate")).send_json(json!({"model": name, "keep_alive": 0}));
}

/// Unloads every loaded model except `keep`, so only one large model sits in RAM/VRAM.
/// Returns whether `keep` is already loaded (otherwise the next request must load it first).
pub fn unload_others(host: &str, keep: &str, mut on_unload: impl FnMut(&str)) -> bool {
    let mut keep_loaded = false;
    for m in loaded_models(host) {
        if same_model(&m, keep) {
            keep_loaded = true;
        } else {
            on_unload(&m);
            unload_model(host, &m);
        }
    }
    keep_loaded
}

/// Loads a model into memory without generating anything, using the same options as a chat so Ollama doesn't reload it later.
pub fn preload(host: &str, model: &str, params: &GenParams) {
    let mut body = json!({"model": model, "stream": false});
    params.apply(&mut body);
    let _ = agent(Some(Duration::from_secs(300))).post(format!("{host}/api/generate")).send_json(body);
}

pub enum PullEvent {
    Progress { status: String, done: u64, total: u64 },
    Done,
    Error(String),
}

/// Downloads a model, reporting progress until it finishes, fails or is stopped.
pub fn pull_model(host: &str, name: &str, stop: &AtomicBool, emit: impl Fn(PullEvent)) {
    let mut resp = match agent(None).post(format!("{host}/api/pull")).send_json(json!({"model": name, "stream": true})) {
        Ok(r) => r,
        Err(e) => return emit(PullEvent::Error(format!("Cannot reach Ollama at {host}: {e}"))),
    };
    if !resp.status().is_success() {
        return emit(PullEvent::Error(error_text(&mut resp)));
    }
    let (mut failed, mut finished) = (false, false);
    let stopped = each_json(resp, stop, |v| {
        if let Some(e) = v["error"].as_str() {
            emit(PullEvent::Error(e.to_string()));
            failed = true;
            return false;
        }
        let status = v["status"].as_str().unwrap_or("").to_string();
        finished = status == "success";
        emit(PullEvent::Progress { status, done: v["completed"].as_u64().unwrap_or(0), total: v["total"].as_u64().unwrap_or(0) });
        true
    });
    if stopped {
        emit(PullEvent::Error("Download cancelled".into()));
    } else if finished {
        emit(PullEvent::Done);
    } else if !failed {
        emit(PullEvent::Error("Download interrupted".into()));
    }
}

pub fn delete_model(host: &str, name: &str) -> Result<(), String> {
    let mut resp = agent(Some(Duration::from_secs(30)))
        .delete(format!("{host}/api/delete"))
        .force_send_body()
        .send_json(json!({"model": name}))
        .map_err(|e| e.to_string())?;
    if resp.status().is_success() { Ok(()) } else { Err(error_text(&mut resp)) }
}

/// Asks the model for a short chat title; returns None on any failure.
pub fn generate_title(host: &str, model: &str, user: &str, assistant: &str, params: &GenParams) -> Option<String> {
    let clip = |s: &str| s.chars().take(600).collect::<String>();
    let mut body = json!({
        "model": model,
        "stream": false,
        "think": false,
        "messages": [
            {"role": "system", "content": "Write a title of 3 to 6 words for this conversation. Reply with only the title: no quotes, no trailing punctuation."},
            {"role": "user", "content": format!("User: {}\n\nAssistant: {}", clip(user), clip(assistant))},
        ],
    });
    params.apply(&mut body);
    body["options"]["temperature"] = json!(0.2);
    let mut resp = agent(Some(Duration::from_secs(60))).post(format!("{host}/api/chat")).send_json(&body).ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let v: Value = resp.body_mut().read_json().ok()?;
    clean_title(v["message"]["content"].as_str()?)
}

/// Asks the model for a summary of `transcript` that can stand in for it in later requests.
pub fn generate_summary(host: &str, model: &str, transcript: &str, params: &GenParams) -> Result<String, String> {
    let mut body = json!({
        "model": model,
        "stream": false,
        "think": false,
        "messages": [
            {"role": "system", "content": "Summarise this conversation so it can replace the original in a later request. Keep every fact, decision, name, number, file path, code snippet and open question that could matter later; drop pleasantries and repetition. Write compact notes, not a narrative. Reply with only the summary."},
            {"role": "user", "content": transcript},
        ],
    });
    params.apply(&mut body);
    body["options"]["temperature"] = json!(0.2);
    let mut resp = agent(Some(Duration::from_secs(600))).post(format!("{host}/api/chat")).send_json(&body).map_err(|e| e.to_string())?;
    let v: Value = resp.body_mut().read_json().map_err(|e| e.to_string())?;
    let s = v["message"]["content"].as_str().unwrap_or("").trim().to_string();
    if s.is_empty() { Err("The model returned an empty summary.".into()) } else { Ok(s) }
}

pub fn clean_title(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    let t = line.trim_matches(|c: char| c == '"' || c == '\'' || c == '*' || c == '#' || c == '`' || c.is_whitespace()).trim_end_matches(['.', ':']);
    (!t.is_empty()).then(|| t.chars().take(60).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_names_compare_with_latest() {
        assert!(same_model("llama3", "llama3:latest"));
        assert!(!same_model("llama3:8b", "llama3:latest"));
    }

    #[test]
    fn titles_are_cleaned() {
        assert_eq!(clean_title("\n  \"Rust Borrow Checker Basics.\"\nextra").as_deref(), Some("Rust Borrow Checker Basics"));
        assert_eq!(clean_title("   "), None);
    }

    #[test]
    fn api_message_carries_attachments() {
        let m = Message {
            role: "user".into(),
            content: "hi".into(),
            attachments: vec![
                Attachment { name: "a.txt".into(), text: Some("body".into()), image: None },
                Attachment { name: "p.png".into(), text: None, image: Some("QUJD".into()) },
            ],
            ..Default::default()
        };
        let v = m.to_api();
        assert!(v["content"].as_str().unwrap().contains("<file name=\"a.txt\">\nbody\n</file>"));
        assert_eq!(v["images"][0], "QUJD");
    }

    #[test]
    fn gen_params_map_to_options() {
        let mut b = json!({});
        GenParams { num_ctx: 8192, temperature: Some(0.5), seed: 7, keep_alive: "30m".into(), think: false }.apply(&mut b);
        assert_eq!(b["options"]["num_ctx"], 8192);
        assert_eq!(b["options"]["seed"], 7);
        assert_eq!(b["keep_alive"], "30m");
        let mut b = json!({});
        GenParams { keep_alive: "-1".into(), ..Default::default() }.apply(&mut b);
        assert_eq!(b["keep_alive"], -1);
        assert!(b.get("options").is_none());
        let mut b = json!({});
        GenParams::default().apply(&mut b);
        assert_eq!(b["keep_alive"], "30m");
    }

    #[test]
    fn thinking_default_by_model() {
        assert!(thinks_by_default("qwen3.6:35b-a3b"));
        assert!(thinks_by_default("gpt-oss:20b"));
        assert!(!thinks_by_default("qwen3.6:27b"));
        assert!(!thinks_by_default("llama3.1:8b"));
    }

    /// Serves one HTTP response (closed by the server) made of `lines`, then waits `stall` before closing.
    fn mock(lines: Vec<String>, stall: Duration) -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut buf = [0u8; 8192];
            let _ = c.read(&mut buf);
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nConnection: close\r\n\r\n");
            for line in lines {
                let _ = c.write_all(format!("{line}\n").as_bytes());
                let _ = c.flush();
            }
            std::thread::sleep(stall);
        });
        format!("http://{addr}")
    }

    #[test]
    fn stream_collects_tokens_and_stats() {
        let host = mock(
            vec![
                r#"{"message":{"content":"Hel"}}"#.into(),
                r#"{"message":{"content":"lo"}}"#.into(),
                r#"{"done":true,"eval_count":2,"eval_duration":1000000000,"prompt_eval_count":9}"#.into(),
            ],
            Duration::ZERO,
        );
        let events = std::cell::RefCell::new(Vec::new());
        let out = stream_chat(&host, "m", &[], &[], &GenParams::default(), &AtomicBool::new(false), |e| {
            if let Event::Stats(s) = e {
                events.borrow_mut().push(s);
            }
        });
        assert_eq!(out.content, "Hello");
        assert_eq!(events.into_inner(), [Stats { eval_count: 2, eval_ms: 1000, prompt_tokens: 9 }]);
        assert!(out.error.is_none() && !out.stopped);
    }

    #[test]
    fn stop_works_when_server_stalls() {
        let host = mock(vec![r#"{"message":{"content":"a"}}"#.into()], Duration::from_secs(10));
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            s2.store(true, Ordering::Relaxed);
        });
        let t = std::time::Instant::now();
        let out = stream_chat(&host, "m", &[], &[], &GenParams::default(), &stop, |_| {});
        assert!(out.stopped && out.content == "a");
        assert!(t.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn pull_reports_progress_then_done() {
        let host = mock(vec![r#"{"status":"pulling","completed":5,"total":10}"#.into(), r#"{"status":"success"}"#.into()], Duration::ZERO);
        let seen = std::cell::RefCell::new(Vec::new());
        pull_model(&host, "x", &AtomicBool::new(false), |e| {
            seen.borrow_mut().push(match e {
                PullEvent::Progress { done, total, .. } => format!("p{done}/{total}"),
                PullEvent::Done => "done".into(),
                PullEvent::Error(e) => e,
            })
        });
        assert_eq!(seen.into_inner(), ["p5/10", "p0/0", "done"]);
    }
}
