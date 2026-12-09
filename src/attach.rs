//! Turns dropped or picked files into message attachments (images, PDFs, plain text).
use crate::ollama::Attachment;
use base64::Engine;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const MAX_ATTACHMENTS: usize = 10;
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TEXT_CHARS: usize = 100_000;

const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];

/// Keeps the text within the prompt budget, noting when it was cut.
fn clip(mut s: String) -> String {
    if s.chars().count() > MAX_TEXT_CHARS {
        s = s.chars().take(MAX_TEXT_CHARS).collect();
        s.push_str("\n[…truncated]");
    }
    s
}

pub fn load(path: &Path) -> Result<Attachment, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let meta = std::fs::metadata(path).map_err(|e| format!("{name}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{name}: not a file"));
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if IMAGE_EXT.contains(&ext.as_str()) {
        if meta.len() > MAX_IMAGE_BYTES {
            return Err(format!("{name}: image is larger than 8 MB"));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        let image = base64::engine::general_purpose::STANDARD.encode(bytes);
        return Ok(Attachment { name, text: None, image: Some(image) });
    }
    if ext == "pdf" {
        let mut cmd = Command::new("pdftotext");
        no_window(&mut cmd);
        let out = cmd
            .arg("-layout")
            .arg(path)
            .arg("-")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| format!("{name}: PDF support needs `pdftotext` (Linux: sudo apt install poppler-utils; Windows: install poppler and add it to PATH)"))?;
        if !out.status.success() {
            return Err(format!("{name}: could not read this PDF"));
        }
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        if text.trim().is_empty() {
            return Err(format!("{name}: no extractable text (scanned PDF?)"));
        }
        return Ok(Attachment { name, text: Some(clip(text)), image: None });
    }
    if meta.len() > MAX_TEXT_BYTES {
        return Err(format!("{name}: larger than 2 MB"));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{name}: not a text, image or PDF file"))?;
    Ok(Attachment { name, text: Some(clip(text)), image: None })
}

fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(crate::util::CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Opens the desktop file chooser: `zenity` on Linux, the Windows file dialog via PowerShell.
#[cfg(not(windows))]
pub fn pick(multiple: bool, images_only: bool) -> Result<Vec<PathBuf>, String> {
    let mut cmd = Command::new("zenity");
    cmd.args(["--file-selection", "--separator=\n"]);
    if images_only {
        cmd.arg("--file-filter=Images | *.png *.jpg *.jpeg *.gif *.webp *.bmp");
    }
    if multiple {
        cmd.arg("--multiple");
    }
    let out = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output().map_err(|_| "File picker needs `zenity`; you can also drop files onto the window".to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect())
}

#[cfg(windows)]
pub fn pick(multiple: bool, images_only: bool) -> Result<Vec<PathBuf>, String> {
    let filter = if images_only { "Images|*.png;*.jpg;*.jpeg;*.gif;*.webp;*.bmp" } else { "All files|*.*" };
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Multiselect = ${}; $d.Filter = '{filter}'; if ($d.ShowDialog() -eq 'OK') {{ $d.FileNames | ForEach-Object {{ $_ }} }}",
        if multiple { "true" } else { "false" }
    );
    let mut cmd = Command::new("powershell");
    no_window(&mut cmd);
    let out = cmd
        .args(["-NoProfile", "-STA", "-Command", &script])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "Could not open the file picker; you can also drop files onto the window".to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_text_and_rejects_binary() {
        let dir = std::env::temp_dir().join(format!("marvin-attach-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let t = dir.join("a.rs");
        std::fs::write(&t, "fn main() {}").unwrap();
        let a = load(&t).unwrap();
        assert_eq!((a.name.as_str(), a.text.as_deref()), ("a.rs", Some("fn main() {}")));
        let b = dir.join("b.bin");
        std::fs::write(&b, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert!(load(&b).is_err());
        let i = dir.join("c.png");
        std::fs::write(&i, [1, 2, 3]).unwrap();
        assert_eq!(load(&i).unwrap().image.as_deref(), Some("AQID"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clip_marks_truncation() {
        let s = clip("x".repeat(MAX_TEXT_CHARS + 5));
        assert!(s.ends_with("[…truncated]"));
    }
}
