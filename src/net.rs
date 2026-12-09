//! Network safety helpers shared by the Ollama client, web search and the UI.

use std::net::IpAddr;
use std::time::Duration;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Returns a normalised Ollama base URL, or an explanation of why it was rejected.
/// Only http(s) without embedded credentials is accepted, and non-loopback hosts
/// require `allow_remote` so prompts never leave the machine by accident.
pub fn validate_host(raw: &str, allow_remote: bool) -> Result<String, String> {
    let raw = raw.trim().trim_end_matches('/');
    let (scheme, rest) = raw.split_once("://").ok_or("Host must start with http:// or https://")?;
    if scheme != "http" && scheme != "https" {
        return Err("Host must use http or https".into());
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || rest.contains(['?', '#']) {
        return Err("Host must be a plain address like http://localhost:11434".into());
    }
    if !allow_remote && !is_loopback(authority) {
        return Err("Remote hosts are blocked. Enable “Allow remote host” in Settings to use one.".into());
    }
    Ok(raw.to_string())
}

/// Replaces a `localhost` authority with 127.0.0.1 (see App::host for why).
pub fn prefer_ipv4_loopback(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_string() };
    let (authority, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    match authority.rsplit_once(':') {
        Some((h, port)) if h.eq_ignore_ascii_case("localhost") => format!("{scheme}://127.0.0.1:{port}{tail}"),
        None if authority.eq_ignore_ascii_case("localhost") => format!("{scheme}://127.0.0.1{tail}"),
        _ => url.to_string(),
    }
}

fn is_loopback(authority: &str) -> bool {
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        authority.rsplit_once(':').map_or(authority, |(h, _)| h)
    };
    host.eq_ignore_ascii_case("localhost") || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Update sources must be https; plain http is tolerated only for loopback (local testing).
pub fn is_secure_url(url: &str) -> bool {
    let url = url.trim();
    if !is_web_url(url) {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    !authority.contains('@') && (scheme.eq_ignore_ascii_case("https") || is_loopback(authority))
}

/// Only plain web links may be opened; blocks `file:`, `javascript:`, `smb:` and friends.
pub fn is_web_url(url: &str) -> bool {
    let l = url.trim().to_ascii_lowercase();
    (l.starts_with("http://") || l.starts_with("https://")) && !l.chars().any(|c| c.is_control() || c == ' ')
}

/// Removes control characters (except newline/tab) and truncates, for untrusted text.
/// Identifies Marvin to websites that require a descriptive User-Agent (e.g. Wikimedia).
pub const USER_AGENT: &str = concat!("Marvin/", env!("CARGO_PKG_VERSION"), " (+https://github.com/l3ssdev/marvin)");

pub fn sanitize(s: &str, max_chars: usize) -> String {
    s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_validation() {
        assert!(validate_host("http://localhost:11434/", false).is_ok());
        assert!(validate_host("http://127.0.0.1:11434", false).is_ok());
        assert!(validate_host("http://[::1]:11434", false).is_ok());
        assert!(validate_host("http://192.168.1.5:11434", false).is_err());
        assert!(validate_host("http://192.168.1.5:11434", true).is_ok());
        assert!(validate_host("http://localhost@evil.com", false).is_err());
        assert!(validate_host("http://localhost.evil.com", false).is_err());
        assert!(validate_host("file:///etc/passwd", true).is_err());
    }

    #[test]
    fn localhost_becomes_ipv4() {
        assert_eq!(prefer_ipv4_loopback("http://localhost:11434"), "http://127.0.0.1:11434");
        assert_eq!(prefer_ipv4_loopback("http://LOCALHOST"), "http://127.0.0.1");
        assert_eq!(prefer_ipv4_loopback("http://my-localhost:1"), "http://my-localhost:1");
        assert_eq!(prefer_ipv4_loopback("https://example.com:443/x"), "https://example.com:443/x");
    }

    #[test]
    fn secure_urls() {
        assert!(is_secure_url("https://example.com/latest.json"));
        assert!(is_secure_url("http://127.0.0.1:8000/latest.json"));
        assert!(!is_secure_url("http://example.com/latest.json"));
        assert!(!is_secure_url("https://user@example.com/x"));
    }

    #[test]
    fn url_filter() {
        assert!(is_web_url("https://example.com/a?b=1"));
        assert!(!is_web_url("file:///etc/passwd"));
        assert!(!is_web_url("javascript:alert(1)"));
        assert!(!is_web_url("https://exa mple.com"));
    }
}
