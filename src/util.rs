pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Writes `content` to `~/Downloads/<title>.md` without overwriting existing files; returns the path.
pub fn save_markdown(title: &str, content: &str) -> Result<String, String> {
    let slug: String = title
        .chars()
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let base = if slug.is_empty() { "marvin-answer".to_string() } else { format!("marvin-{}", slug.chars().take(40).collect::<String>()) };
    write_download(&base, "md", content.as_bytes())
}

/// Creates `~/Downloads/<base>[-n].<ext>` without overwriting anything; returns the path.
pub fn write_download(base: &str, ext: &str, data: &[u8]) -> Result<String, String> {
    use std::io::Write;
    let dir = dirs::download_dir().or_else(|| dirs::home_dir().map(|h| h.join("Downloads"))).ok_or("Cannot find the Downloads folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for n in 0..1000 {
        let name = if n == 0 { format!("{base}.{ext}") } else { format!("{base}-{n}.{ext}") };
        let path = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(data).map_err(|e| e.to_string())?;
                return Ok(path.display().to_string());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Too many files with this name".into())
}

pub fn bucket(updated: u64) -> (u8, &'static str) {
    match now().saturating_sub(updated) / 86_400 {
        0 => (0, "Today"),
        1 => (1, "Yesterday"),
        2..=6 => (2, "Previous 7 days"),
        _ => (3, "Older"),
    }
}

pub fn short(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    } else {
        s.into()
    }
}

/// Splits an Ollama model tag like `hf.co/org/Repo-GGUF:Q6_K` into a short title and a detail line.
pub fn model_parts(name: &str) -> (String, String) {
    let (path, tag) = name.rsplit_once(':').unwrap_or((name, ""));
    let path = path.strip_prefix("hf.co/").unwrap_or(path);
    let (org, repo) = path.rsplit_once('/').unwrap_or(("", path));
    let title = repo.strip_suffix("-GGUF").unwrap_or(repo);
    let detail = [org, tag].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
    (title.to_string(), detail)
}

/// Windows process flag that stops helper programs from flashing a console window.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
