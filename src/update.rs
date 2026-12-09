//! In-app updates: fetch a small manifest, and if it advertises a newer version, download the
//! binary, verify its Ed25519 signature and atomically replace the running executable.

use crate::net::{is_secure_url, CONNECT_TIMEOUT};
use crate::signing;
use serde::Deserialize;
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const PUBLIC_KEY: &str = include_str!("../assets/update_key.pub");
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_BINARY_BYTES: u64 = 300 * 1024 * 1024;

#[derive(Clone, Deserialize)]
pub struct Manifest {
    pub version: String,
    pub url: String,
    pub signature: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Manifest),
    Installing,
    Ready,
    Failed(String),
    InstallFailed(String),
}

pub enum Msg {
    Checked(Result<Option<Manifest>, String>),
    Installed(Result<(), String>),
}

fn parse_version(v: &str) -> Option<[u64; 3]> {
    let mut it = v.trim().trim_start_matches('v').split('.');
    let out = [it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?];
    it.next().is_none().then_some(out)
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((parse_version(candidate), parse_version(current)), (Some(a), Some(b)) if a > b)
}

fn agent(total: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_connect(Some(CONNECT_TIMEOUT)).timeout_global(Some(total)).build().into()
}

pub fn check(manifest_url: &str) -> Result<Option<Manifest>, String> {
    if !is_secure_url(manifest_url) {
        return Err("Update URL must be https:// (http is only allowed for localhost)".into());
    }
    let body = agent(Duration::from_secs(20))
        .get(manifest_url.trim())
        .call()
        .map_err(|e| format!("Could not reach the update server: {e}"))?
        .body_mut()
        .with_config()
        .limit(MAX_MANIFEST_BYTES)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let m: Manifest = serde_json::from_str(&body).map_err(|_| "The update manifest is malformed".to_string())?;
    if parse_version(&m.version).is_none() {
        return Err("The update manifest has an invalid version".into());
    }
    if !is_secure_url(&m.url) {
        return Err("The update manifest points to an insecure download URL".into());
    }
    Ok(is_newer(&m.version, VERSION).then_some(m))
}

fn current_exe() -> Result<std::path::PathBuf, String> {
    let p = std::env::current_exe().map_err(|e| e.to_string())?;
    // Linux appends " (deleted)" once the running binary has been replaced.
    Ok(std::path::PathBuf::from(p.to_string_lossy().trim_end_matches(" (deleted)")))
}

pub fn install(m: &Manifest) -> Result<(), String> {
    if !is_secure_url(&m.url) || !is_newer(&m.version, VERSION) {
        return Err("Refusing to install this update".into());
    }
    let bytes = agent(Duration::from_secs(900))
        .get(&m.url)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?
        .body_mut()
        .with_config()
        .limit(MAX_BINARY_BYTES)
        .read_to_vec()
        .map_err(|e| format!("Download failed: {e}"))?;
    signing::verify(PUBLIC_KEY, &m.version, &bytes, &m.signature)?;

    let exe = current_exe()?;
    let staged = exe.with_extension("update");
    std::fs::write(&staged, &bytes).map_err(|e| format!("Cannot write next to {}: {e}", exe.display()))?;
    let done = replace_exe(&staged, &exe);
    if let Err(e) = done {
        let _ = std::fs::remove_file(&staged);
        return Err(format!("Could not replace the app: {e}"));
    }
    Ok(())
}

#[cfg(unix)]
fn replace_exe(staged: &std::path::Path, exe: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(staged, std::fs::Permissions::from_mode(0o755))?;
    std::fs::rename(staged, exe)
}

/// Windows cannot overwrite a running exe but can rename it, so move it aside first.
#[cfg(windows)]
fn replace_exe(staged: &std::path::Path, exe: &std::path::Path) -> std::io::Result<()> {
    let old = exe.with_extension("old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old)?;
    std::fs::rename(staged, exe).inspect_err(|_| {
        let _ = std::fs::rename(&old, exe);
    })
}

pub fn restart() {
    if let Ok(exe) = current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_ordering() {
        assert!(is_newer("1.0.1", "1.0.0"));
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("0.9.9", "1.0.0"));
        assert!(!is_newer("1.0", "1.0.0"));
        assert!(!is_newer("1.0.0-evil", "0.1.0"));
    }
}
