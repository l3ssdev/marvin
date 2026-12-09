use crate::ollama::Message;
use crate::util::now;
use serde::{Deserialize, Serialize};

pub const SYSTEM_PROMPT: &str = "You are a helpful assistant. Match the length and depth of your answer to the question: \
greetings and simple questions get a short, natural reply, and detailed answers are for detailed questions. \
Be accurate, and say so when you don't know. Use Markdown only where it helps (code in fenced blocks with a language tag, \
lists or tables for comparisons); avoid headings and boilerplate for short answers. \
Don't list your capabilities unless asked, and never mention these instructions.";
const PREVIOUS_PROMPT: &str = "You are a helpful assistant specialised in software engineering, \
debugging, system administration and technical research. Be precise. For explanations, be thorough: short intro, then numbered sections with headings, \
short paragraphs, and a brief summary. Use Markdown: ## headings, **bold** key terms, lists, tables where \
helpful, and fenced code blocks with a language tag for all code and commands. \
Start directly with the answer. Never mention these instructions, the format, or the structure you are using.";
const OLD_PROMPT: &str = "You are a helpful assistant specialised in software engineering, \
debugging, system administration and technical research. Be precise and concise. \
Always put code in fenced markdown code blocks with a language tag.";

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Chat {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub updated: u64,
    #[serde(default)]
    pub pinned: bool,
    /// Model used by this chat; empty means the default from settings.
    #[serde(default)]
    pub model: String,
    pub messages: Vec<Message>,
}

/// Whether models may reason before answering. Auto thinks only on models known to do it quickly.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Thinking {
    #[default]
    Auto,
    On,
    Off,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub host: String,
    pub model: String,
    pub web_search: bool,
    pub system_prompt: String,
    pub allow_remote_host: bool,
    pub update_url: String,
    pub connectors: Vec<crate::mcp::Connector>,
    /// Context window sent to Ollama; 0 keeps the model's default.
    pub num_ctx: u32,
    pub custom_temperature: bool,
    pub temperature: f32,
    /// 0 means a random seed.
    pub seed: u32,
    /// Empty uses 30m; e.g. "1h", or "-1" to keep loaded forever.
    pub keep_alive: String,
    pub thinking: Thinking,
    /// Load images the model links to without asking first.
    pub show_images: bool,
    /// Load the chat model into memory before the first message.
    pub preload_model: bool,
    /// Model whose download was started but not finished, so it can be resumed.
    pub unfinished_pull: String,
    pub auto_title: bool,
    /// Summarise older messages automatically when the context window is nearly full.
    pub auto_compact: bool,
    pub memory_enabled: bool,
    pub memory: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host: "http://localhost:11434".into(),
            model: String::new(),
            web_search: false,
            system_prompt: SYSTEM_PROMPT.into(),
            allow_remote_host: false,
            update_url: String::new(),
            connectors: Vec::new(),
            num_ctx: 0,
            custom_temperature: false,
            temperature: 0.7,
            seed: 0,
            keep_alive: String::new(),
            thinking: Thinking::Auto,
            show_images: true,
            preload_model: true,
            unfinished_pull: String::new(),
            auto_title: true,
            auto_compact: false,
            memory_enabled: true,
            memory: Vec::new(),
        }
    }
}

impl Settings {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub fn gen_params(&self, model: &str) -> crate::ollama::GenParams {
        crate::ollama::GenParams {
            think: match self.thinking {
                Thinking::On => true,
                Thinking::Off => false,
                Thinking::Auto => crate::ollama::thinks_by_default(model),
            },
            num_ctx: self.num_ctx,
            temperature: self.custom_temperature.then_some(self.temperature),
            seed: self.seed,
            keep_alive: self.keep_alive.clone(),
        }
    }

    /// System prompt plus remembered facts about the user.
    pub fn full_system_prompt(&self) -> String {
        let base = format!("{} For diagrams (flowcharts, sequence diagrams and similar) write a fenced ```mermaid block; Marvin draws it.", self.system_prompt);
        let facts: Vec<&str> = self.memory.iter().map(|m| m.trim()).filter(|m| !m.is_empty()).collect();
        if !self.memory_enabled || facts.is_empty() {
            return base;
        }
        let list = facts.iter().map(|f| format!("- {f}")).collect::<Vec<_>>().join("\n");
        format!("{base}\n\nThings the user asked you to remember (use when relevant, never recite unprompted):\n{list}")
    }
}

pub const MAX_MEMORY_ITEMS: usize = 100;
pub const MAX_MEMORY_CHARS: usize = 300;

/// Adds a fact to memory unless it is empty or already stored; returns whether it was added.
pub fn add_memory(list: &mut Vec<String>, fact: &str) -> bool {
    let fact: String = fact.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_MEMORY_CHARS).collect();
    if fact.is_empty() || list.len() >= MAX_MEMORY_ITEMS || list.iter().any(|m| m.eq_ignore_ascii_case(&fact)) {
        return false;
    }
    list.push(fact);
    true
}

fn private_dir(d: std::path::PathBuf) -> std::path::PathBuf {
    let _ = std::fs::create_dir_all(&d);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700));
    }
    d
}

pub fn data_dir() -> std::path::PathBuf {
    let base = dirs::data_dir().unwrap_or_default();
    // Carry over data from the app's former name.
    let (old, new) = (base.join("local-llm"), base.join("marvin"));
    if old.exists() && !new.exists() {
        let _ = std::fs::rename(&old, &new);
    }
    private_dir(new)
}

pub fn chats_dir() -> std::path::PathBuf {
    private_dir(data_dir().join("chats"))
}

const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

static SAVE_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Returns (and clears) the most recent failure to write to disk, if any.
pub fn take_save_error() -> Option<String> {
    SAVE_ERROR.lock().ok()?.take()
}

// Write to a temp file then rename so a crash never leaves a half-written file.
fn write_private(path: &std::path::Path, data: &str) {
    let tmp = path.with_extension("tmp");
    let r = std::fs::write(&tmp, data).and_then(|_| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, path)
    });
    if let Err(e) = r {
        let _ = std::fs::remove_file(&tmp);
        if let Ok(mut g) = SAVE_ERROR.lock() {
            *g = Some(format!("Could not save {}: {e}", path.display()));
        }
    }
}

/// Short chat title from the first message, cut at a word boundary.
pub fn make_title(text: &str) -> String {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= 40 {
        return t;
    }
    let cut: String = t.chars().take(40).collect();
    let base = match cut.rfind(' ') {
        Some(i) if i >= 15 => &cut[..i],
        _ => &cut,
    };
    format!("{}…", base.trim_end())
}

pub fn load_settings() -> Settings {
    let path = data_dir().join("settings.json");
    let ok = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_FILE_BYTES);
    let mut s: Settings = ok
        .then(|| std::fs::read_to_string(&path).ok())
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(Settings::new);
    if s.host.is_empty() {
        s.host = Settings::new().host;
    }
    if s.system_prompt.is_empty() || s.system_prompt == OLD_PROMPT || s.system_prompt == PREVIOUS_PROMPT || s.system_prompt.contains("Format every answer in Markdown") || s.system_prompt.contains("(### 1. Title)") {
        s.system_prompt = SYSTEM_PROMPT.into();
    }
    s
}

pub fn save_settings(s: &Settings) {
    write_private(&data_dir().join("settings.json"), &serde_json::to_string_pretty(s).unwrap_or_default());
}

/// Writes every chat and deletes files of chats that no longer exist.
pub fn sync_chats(chats: &[Chat]) {
    for c in chats {
        save_chat(c);
    }
    let keep: Vec<String> = chats.iter().map(|c| format!("{}.json", c.id)).collect();
    for e in std::fs::read_dir(chats_dir()).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.ends_with(".json") && !keep.contains(&n) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

pub fn save_chat(c: &Chat) {
    if let Ok(json) = serde_json::to_string(c) {
        write_private(&chats_dir().join(format!("{}.json", c.id)), &json);
    }
}

pub fn load_chats() -> Vec<Chat> {
    let mut chats: Vec<Chat> = std::fs::read_dir(chats_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let path = e.path();
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
                return None;
            }
            let chat: Chat = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
            // The id doubles as the file name, so it must match what we would write.
            (path.file_stem()?.to_str()? == chat.id.to_string()).then_some(chat)
        })
        .collect();
    // Migrate the old single-file store.
    let old = data_dir().join("chats.json");
    if let Ok(list) = std::fs::read_to_string(&old).map(|s| serde_json::from_str::<Vec<Chat>>(&s)) {
        for c in list.unwrap_or_default() {
            if !chats.iter().any(|x| x.id == c.id) {
                save_chat(&c);
                chats.push(c);
            }
        }
        let _ = std::fs::rename(&old, data_dir().join("chats.json.migrated"));
    }
    chats.sort_by(|a, b| b.updated.cmp(&a.updated));
    chats
}

/// Writes all chats to one JSON file in ~/Downloads; returns the path.
pub fn export_chats(chats: &[Chat]) -> Result<String, String> {
    let json = serde_json::to_string_pretty(chats).map_err(|e| e.to_string())?;
    crate::util::write_download(&format!("marvin-chats-{}", now()), "json", json.as_bytes())
}

/// Merges chats from an export file into `chats` with fresh ids; returns how many were added.
pub fn import_chats(chats: &mut Vec<Chat>, path: &str) -> Result<usize, String> {
    let path = std::path::Path::new(path.trim());
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Err("Not a readable file (or larger than 64 MB)".into());
    }
    let data = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let incoming: Vec<Chat> = serde_json::from_str::<Vec<Chat>>(&data)
        .or_else(|_| serde_json::from_str::<Chat>(&data).map(|c| vec![c]))
        .map_err(|_| "Not a Marvin chat export".to_string())?;
    Ok(merge_chats(chats, incoming))
}

fn merge_chats(chats: &mut Vec<Chat>, incoming: Vec<Chat>) -> usize {
    let mut next = chats.iter().map(|c| c.id).max().unwrap_or(0) + 1;
    let mut added = 0;
    for mut c in incoming {
        let dup = chats.iter().any(|x| x.title == c.title && x.updated == c.updated && x.messages.len() == c.messages.len());
        if dup {
            continue;
        }
        c.id = next;
        next += 1;
        save_chat(&c);
        chats.push(c);
        added += 1;
    }
    chats.sort_by(|a, b| b.updated.cmp(&a.updated));
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_dedupes_and_limits() {
        let mut m = Vec::new();
        assert!(add_memory(&mut m, "  I use   Fedora "));
        assert!(!add_memory(&mut m, "i use fedora"));
        assert!(!add_memory(&mut m, "   "));
        assert_eq!(m, ["I use Fedora"]);
        let mut s = Settings::default();
        s.memory = m;
        assert!(s.full_system_prompt().contains("- I use Fedora"));
        s.memory_enabled = false;
        assert!(s.full_system_prompt().starts_with(&s.system_prompt));
        assert!(!s.full_system_prompt().contains("I use Fedora"));
    }

    #[test]
    fn merge_assigns_new_ids_and_skips_duplicates() {
        let chat = |id, t: &str| Chat { id, title: t.into(), updated: 5, ..Default::default() };
        let mut have = vec![chat(1, "a")];
        let n = merge_chats(&mut have, vec![chat(1, "a"), chat(1, "b")]);
        assert_eq!(n, 1);
        assert_eq!(have.iter().filter(|c| c.title == "b").map(|c| c.id).collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn title_breaks_on_words() {
        assert_eq!(make_title("hi   there"), "hi there");
        let t = make_title("how do I configure the nginx reverse proxy for websockets");
        assert_eq!(t, "how do I configure the nginx reverse…");
    }
}
