//! Fetches images the model references in Markdown, with the same care as any request to an unknown host:
//! https only, no private or loopback addresses (also after redirects), size and time limits.
use eframe::egui;
use std::collections::HashMap;
use std::io::Read;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SIDE: u32 = 1600;
const MAX_REDIRECTS: usize = 3;

pub enum Slot {
    Loading,
    Ready(egui::ColorImage),
    Failed(String),
}

fn store() -> &'static Mutex<HashMap<String, Slot>> {
    static S: OnceLock<Mutex<HashMap<String, Slot>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

/// Host part of an https URL, for display.
pub fn host_of(url: &str) -> String {
    url.split_once("://").map(|(_, r)| r).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or("").to_string()
}

/// Current state of `url`: None if it was never requested.
pub fn take_if_ready(url: &str) -> Option<Result<egui::ColorImage, String>> {
    let mut s = store().lock().ok()?;
    match s.get(url)? {
        Slot::Ready(_) | Slot::Failed(_) => match s.remove(url)? {
            Slot::Ready(i) => Some(Ok(i)),
            Slot::Failed(e) => Some(Err(e)),
            Slot::Loading => None,
        },
        Slot::Loading => None,
    }
}

pub fn is_loading(url: &str) -> bool {
    store().lock().is_ok_and(|s| matches!(s.get(url), Some(Slot::Loading)))
}

/// Starts a background download unless one is already running.
pub fn request(url: &str, ctx: &egui::Context) {
    let u = url.to_string();
    request_job(url, ctx, move || fetch(&u));
}

/// Runs `job` in the background and stores its image under `key`, unless that key is already being produced.
pub fn request_job(key: &str, ctx: &egui::Context, job: impl FnOnce() -> Result<egui::ColorImage, String> + Send + 'static) {
    let url = key;
    {
        let Ok(mut s) = store().lock() else { return };
        if matches!(s.get(url), Some(Slot::Loading)) {
            return;
        }
        s.insert(url.to_string(), Slot::Loading);
    }
    let (url, ctx) = (url.to_string(), ctx.clone());
    std::thread::spawn(move || {
        let slot = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)) {
            Ok(Ok(i)) => Slot::Ready(i),
            Ok(Err(e)) => Slot::Failed(e),
            Err(_) => Slot::Failed("rendering failed".into()),
        };
        if let Ok(mut s) = store().lock() {
            s.insert(url, slot);
        }
        ctx.request_repaint();
    });
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || v.is_broadcast() || v.octets()[0] == 0 || (v.octets()[0] == 100 && (64..128).contains(&v.octets()[1]))),
        IpAddr::V6(v) => {
            let seg = v.segments();
            !(v.is_loopback() || v.is_unspecified() || (seg[0] & 0xfe00) == 0xfc00 || (seg[0] & 0xffc0) == 0xfe80 || v.to_ipv4_mapped().is_some_and(|m| !is_public(IpAddr::V4(m))))
        }
    }
}

/// Rejects anything that is not an https URL pointing at a public address.
fn check_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") || !crate::net::is_web_url(url) {
        return Err("Only https images are loaded".into());
    }
    let rest = &url["https://".len()..];
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Err("Blocked URL".into());
    }
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (h, tail) = v6.split_once(']').unwrap_or((v6, ""));
        (h, tail.strip_prefix(':').and_then(|p| p.parse().ok()).unwrap_or(443))
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        (h, p.parse().map_err(|_| "Blocked URL".to_string())?)
    } else {
        (authority, 443)
    };
    if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
        return Err("Blocked URL".into());
    }
    let addrs: Vec<_> = (host, port).to_socket_addrs().map_err(|_| "Could not resolve host".to_string())?.collect();
    if addrs.is_empty() || addrs.iter().any(|a| !is_public(a.ip())) {
        return Err("Blocked: address is not public".into());
    }
    Ok(())
}

fn fetch(url: &str) -> Result<egui::ColorImage, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(25)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut current = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        check_url(&current)?;
        let mut resp = agent.get(&current).header("Accept", "image/*").header("User-Agent", crate::net::USER_AGENT).call().map_err(|e| format!("Download failed: {e}"))?;
        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let loc = resp.headers().get("location").and_then(|v| v.to_str().ok()).ok_or("Bad redirect")?;
            current = resolve(&current, loc);
            continue;
        }
        if status != 200 {
            return Err(format!("Server answered {status}"));
        }
        let mut bytes = Vec::new();
        resp.body_mut().as_reader().take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("Image is larger than 8 MB".into());
        }
        return decode(&bytes);
    }
    Err("Too many redirects".into())
}

fn resolve(base: &str, loc: &str) -> String {
    if loc.starts_with("http://") || loc.starts_with("https://") {
        loc.to_string()
    } else if let Some(rest) = loc.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        let origin = base.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
        if loc.starts_with('/') { format!("{origin}{loc}") } else { format!("{origin}/{loc}") }
    }
}

fn decode(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    let img = image::load_from_memory(bytes).map_err(|_| "Not a supported image (png, jpeg, gif, webp, bmp)".to_string())?;
    let img = if img.width().max(img.height()) > MAX_SIDE { img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_private_and_insecure() {
        assert!(check_url("http://example.com/a.png").is_err());
        assert!(check_url("https://localhost/a.png").is_err());
        assert!(check_url("https://127.0.0.1/a.png").is_err());
        assert!(check_url("https://192.168.1.5/a.png").is_err());
        assert!(check_url("https://[::1]/a.png").is_err());
        assert!(check_url("https://user@example.com/a.png").is_err());
    }

    #[test]
    fn resolves_redirect_locations() {
        assert_eq!(resolve("https://a.com/x/y.png", "/z.png"), "https://a.com/z.png");
        assert_eq!(resolve("https://a.com/x/y.png", "//b.com/q"), "https://b.com/q");
        assert_eq!(resolve("https://a.com/x", "https://c.com/"), "https://c.com/");
    }

    #[test]
    fn decodes_png() {
        let mut png = Vec::new();
        image::DynamicImage::new_rgba8(3, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert_eq!(decode(&png).unwrap().width(), 3);
        assert!(decode(b"nope").is_err());
    }
}
