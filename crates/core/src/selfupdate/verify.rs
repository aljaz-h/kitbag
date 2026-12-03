//! Signature check for downloaded updates (minisign, Ed25519).
//!
//! Nothing is ever installed unless this passes. The public key is built into the program
//! (`crates/core/update-key.pub`); the matching private key lives only in the repository's
//! secrets. A signature covers the file *and* a "trusted comment" that names the release:
//!
//! `kitbag version=0.6.0 asset=kitbag-0.6.0-windows-x64.zip`
//!
//! Both words are checked against what we asked for, so an old, genuinely signed build cannot
//! be passed off as a newer one, and a signed zip cannot be passed off as the installer.

use minisign_verify::{PublicKey, Signature};
use std::cmp::Ordering;

pub const KEY_FILE: &str = include_str!("../../update-key.pub");

/// The built-in key, or why there is none (a build made before the key was set up).
pub fn builtin_key() -> Result<PublicKey, String> {
    // Test builds only: end-to-end tests sign with a throw-away key and hand it over here.
    #[cfg(feature = "update-test")]
    if let Ok(text) = std::env::var("KITBAG_UPDATE_TEST_KEY") {
        return key_from(&text);
    }
    key_from(KEY_FILE)
}

pub fn key_from(text: &str) -> Result<PublicKey, String> {
    PublicKey::decode(text.trim()).map_err(|_| "This build of Kitbag has no update signing key, so it can only be updated by hand.".to_string())
}

/// `kitbag version=1.2.3 asset=name` -> (version, asset)
pub fn parse_trusted_comment(c: &str) -> Option<(String, String)> {
    let mut it = c.split_whitespace();
    if it.next()? != "kitbag" {
        return None;
    }
    let mut version = None;
    let mut asset = None;
    for part in it {
        match part.split_once('=') {
            Some(("version", v)) if version.is_none() => version = Some(v.to_string()),
            Some(("asset", a)) if asset.is_none() => asset = Some(a.to_string()),
            _ => return None,
        }
    }
    Some((version?, asset?))
}

/// Check `data` against `sig_text` (the contents of the `.minisig` file).
/// `current` is the running version: the signed version must be newer than it.
pub fn verify(key: &PublicKey, data: &[u8], sig_text: &str, expect_version: &str, expect_asset: &str, current: &str) -> Result<(), String> {
    let sig = Signature::decode(sig_text.trim()).map_err(|_| "the signature file is not valid".to_string())?;
    // `allow_legacy = false`: only the pre-hashed format that current minisign writes.
    key.verify(data, &sig, false).map_err(|_| "the signature does not match this file, so it was not trusted".to_string())?;
    let (v, a) = parse_trusted_comment(sig.trusted_comment()).ok_or_else(|| "the signature does not name a Kitbag release".to_string())?;
    if v != expect_version {
        return Err(format!("the signature is for version {v}, not {expect_version}"));
    }
    if a != expect_asset {
        return Err(format!("the signature is for {a}, not {expect_asset}"));
    }
    match crate::update::compare(current, &v) {
        Some(Ordering::Less) => Ok(()),
        _ => Err(format!("version {v} is not newer than the one you have ({current})")),
    }
}

#[cfg(test)]
pub mod testkit {
    //! A throw-away key pair for tests. Never the real key.
    use std::io::Cursor;
    pub struct Keys {
        pub pk: minisign::PublicKey,
        pub sk: minisign::SecretKey,
    }
    pub fn keys() -> Keys {
        let kp = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        Keys { pk: kp.pk, sk: kp.sk }
    }
    pub fn sign(k: &Keys, data: &[u8], trusted: &str) -> String {
        let b = minisign::sign(Some(&k.pk), &k.sk, Cursor::new(data), Some(trusted), Some("test")).unwrap();
        b.to_string()
    }
    pub fn verify_key(k: &Keys) -> minisign_verify::PublicKey {
        minisign_verify::PublicKey::decode(&k.pk.to_box().unwrap().to_string()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::*;
    use super::*;

    const ASSET: &str = "kitbag-0.6.0-windows-x64.zip";

    fn signed(data: &[u8], v: &str, a: &str) -> (minisign_verify::PublicKey, String) {
        let k = keys();
        let s = sign(&k, data, &format!("kitbag version={v} asset={a}"));
        (verify_key(&k), s)
    }

    #[test]
    fn good_signature_passes() {
        let (pk, s) = signed(b"payload", "0.6.0", ASSET);
        assert_eq!(verify(&pk, b"payload", &s, "0.6.0", ASSET, "0.5.2"), Ok(()));
    }

    #[test]
    fn tampered_file_fails() {
        let (pk, s) = signed(b"payload", "0.6.0", ASSET);
        assert!(verify(&pk, b"payloaD", &s, "0.6.0", ASSET, "0.5.2").is_err());
    }

    #[test]
    fn signature_from_another_key_fails() {
        let (_, s) = signed(b"payload", "0.6.0", ASSET);
        let other = verify_key(&keys());
        assert!(verify(&other, b"payload", &s, "0.6.0", ASSET, "0.5.2").is_err());
    }

    #[test]
    fn old_signed_build_cannot_pose_as_newer() {
        // A genuine signature for 0.5.9 offered as if it were 0.6.0.
        let (pk, s) = signed(b"old", "0.5.9", "kitbag-0.5.9-windows-x64.zip");
        let e = verify(&pk, b"old", &s, "0.6.0", ASSET, "0.5.2").unwrap_err();
        assert!(e.contains("0.5.9"), "{e}");
    }

    #[test]
    fn signed_zip_cannot_pose_as_installer() {
        let (pk, s) = signed(b"zip", "0.6.0", ASSET);
        assert!(verify(&pk, b"zip", &s, "0.6.0", "kitbag-0.6.0-x64.msi", "0.5.2").is_err());
    }

    #[test]
    fn never_downgrades_or_reinstalls() {
        let (pk, s) = signed(b"x", "0.6.0", ASSET);
        assert!(verify(&pk, b"x", &s, "0.6.0", ASSET, "0.6.0").is_err());
        assert!(verify(&pk, b"x", &s, "0.6.0", ASSET, "0.7.0").is_err());
    }

    #[test]
    fn garbage_signature_and_missing_key_fail() {
        let (pk, _) = signed(b"x", "0.6.0", ASSET);
        assert!(verify(&pk, b"x", "not a signature", "0.6.0", ASSET, "0.5.2").is_err());
        assert!(key_from("UNSET").is_err());
        assert!(KEY_FILE.trim() == "UNSET" || builtin_key().is_ok(), "update-key.pub must be a real minisign public key or the UNSET marker");
    }

    #[test]
    fn trusted_comment_parsing_is_strict() {
        assert_eq!(parse_trusted_comment("kitbag version=1.0.0 asset=a.zip"), Some(("1.0.0".into(), "a.zip".into())));
        assert_eq!(parse_trusted_comment("other version=1.0.0 asset=a.zip"), None);
        assert_eq!(parse_trusted_comment("kitbag version=1.0.0"), None);
        assert_eq!(parse_trusted_comment("kitbag version=1.0.0 version=2.0.0 asset=a.zip"), None);
        assert_eq!(parse_trusted_comment("kitbag version=1.0.0 asset=a.zip extra=1"), None);
    }
}
