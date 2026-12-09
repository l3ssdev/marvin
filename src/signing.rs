//! Release signing shared by the app (verification) and the `marvin-release` tool (signing).
//! The signature covers the version too, so an old signed build can't be replayed as a new release.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};

fn message(version: &str, binary: &[u8]) -> Vec<u8> {
    let mut m = format!("marvin-update-v1\n{version}\n").into_bytes();
    m.extend_from_slice(binary);
    m
}

pub fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

pub fn verify(public_key_hex: &str, version: &str, binary: &[u8], signature_hex: &str) -> Result<(), String> {
    let key: [u8; 32] = from_hex(public_key_hex)
        .and_then(|k| k.try_into().ok())
        .ok_or("This build has no valid update key")?;
    let key = VerifyingKey::from_bytes(&key).map_err(|e| e.to_string())?;
    let sig: [u8; 64] = from_hex(signature_hex).and_then(|s| s.try_into().ok()).ok_or("Malformed signature")?;
    key.verify(&message(version, binary), &Signature::from_bytes(&sig))
        .map_err(|_| "Signature check failed: the download was not signed by the release key".to_string())
}

#[allow(dead_code)] // used by the release tool only
pub fn sign(secret_hex: &str, version: &str, binary: &[u8]) -> Result<String, String> {
    let secret: [u8; 32] = from_hex(secret_hex).and_then(|k| k.try_into().ok()).ok_or("Malformed signing key")?;
    Ok(to_hex(&SigningKey::from_bytes(&secret).sign(&message(version, binary)).to_bytes()))
}

#[allow(dead_code)] // used by the release tool only
pub fn public_key_hex(secret_hex: &str) -> Result<String, String> {
    let secret: [u8; 32] = from_hex(secret_hex).and_then(|k| k.try_into().ok()).ok_or("Malformed signing key")?;
    Ok(to_hex(SigningKey::from_bytes(&secret).verifying_key().as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "0101010101010101010101010101010101010101010101010101010101010101";

    #[test]
    fn sign_and_verify() {
        let public = public_key_hex(SECRET).unwrap();
        let sig = sign(SECRET, "1.2.0", b"binary").unwrap();
        assert!(verify(&public, "1.2.0", b"binary", &sig).is_ok());
        assert!(verify(&public, "1.2.0", b"tampered", &sig).is_err());
        assert!(verify(&public, "1.3.0", b"binary", &sig).is_err());
    }

    #[test]
    fn hex_roundtrip() {
        assert_eq!(from_hex(&to_hex(&[0, 15, 255])), Some(vec![0, 15, 255]));
        assert_eq!(from_hex("abc"), None);
    }
}
