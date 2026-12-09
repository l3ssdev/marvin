//! Release helper:
//!   marvin-release keygen
//!   marvin-release publish --version 1.1.0 --binary target/release/marvin \
//!       --base-url https://example.com/marvin [--notes "What changed"] [--out dist]
//! The private key lives in ~/.config/marvin-release/signing.key and never leaves your machine.

#[path = "../signing.rs"]
#[allow(dead_code)]
mod signing;

use std::fs;
use std::io::Read;
use std::path::PathBuf;

fn key_path() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("marvin-release").join("signing.key")
}

fn private_write(path: &PathBuf, data: &str) -> Result<(), String> {
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(path, data).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn keygen() -> Result<(), String> {
    let path = key_path();
    if path.exists() {
        return Err(format!("{} already exists; refusing to overwrite your release key", path.display()));
    }
    let mut seed = [0u8; 32];
    fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut seed)).map_err(|e| e.to_string())?;
    let secret = signing::to_hex(&seed);
    private_write(&path, &secret)?;
    let public = signing::public_key_hex(&secret)?;
    fs::create_dir_all("assets").map_err(|e| e.to_string())?;
    fs::write("assets/update_key.pub", &public).map_err(|e| e.to_string())?;
    println!("Private key: {}\nPublic key written to assets/update_key.pub\nRebuild the app so it embeds the public key.", path.display());
    Ok(())
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn publish(args: &[String]) -> Result<(), String> {
    let version = flag(args, "--version").ok_or("--version is required")?;
    let binary = flag(args, "--binary").ok_or("--binary is required")?;
    let base = flag(args, "--base-url").ok_or("--base-url is required")?;
    let out = PathBuf::from(flag(args, "--out").unwrap_or_else(|| "dist".into()));
    let notes = flag(args, "--notes").unwrap_or_default();

    let bytes = fs::read(&binary).map_err(|e| format!("{binary}: {e}"))?;
    let secret = fs::read_to_string(key_path()).map_err(|_| "No signing key. Run `marvin-release keygen` first.".to_string())?;
    let signature = signing::sign(&secret, &version, &bytes)?;

    let file = format!("marvin-{version}-linux-x86_64");
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    fs::write(out.join(&file), &bytes).map_err(|e| e.to_string())?;
    let manifest = format!(
        "{{\n  \"version\": {},\n  \"url\": {},\n  \"signature\": \"{signature}\",\n  \"notes\": {}\n}}\n",
        json_str(&version),
        json_str(&format!("{}/{file}", base.trim_end_matches('/'))),
        json_str(&notes)
    );
    fs::write(out.join("latest.json"), manifest).map_err(|e| e.to_string())?;
    println!("Wrote {0}/{file} and {0}/latest.json. Upload both to {base}/", out.display());
    Ok(())
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o += "\\\"",
            '\\' => o += "\\\\",
            '\n' => o += "\\n",
            c if c.is_control() => o += &format!("\\u{:04x}", c as u32),
            c => o.push(c),
        }
    }
    o + "\""
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("keygen") => keygen(),
        Some("publish") => publish(&args),
        _ => Err("usage: marvin-release keygen | publish --version V --binary PATH --base-url URL [--notes TEXT] [--out DIR]".into()),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
