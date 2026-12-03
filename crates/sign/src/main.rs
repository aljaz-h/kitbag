//! Release signing helper, used by CI (not shipped). It speaks the minisign file formats, so the
//! key can be made with the official `minisign` tool and the signatures check with any minisign.
//!
//!   kitbag-sign sign   <file> <version> <asset>      -> writes <file>.minisig
//!   kitbag-sign verify <file> <pubkey-file> <version> <asset>
//!   kitbag-sign test-keys <pub-out> <secret-out>     (throw-away unencrypted keys, for tests)
//!
//! `sign` reads the secret key text from MINISIGN_KEY (or the file named in MINISIGN_KEY_FILE)
//! and its password from MINISIGN_PASSWORD (empty = no password). Nothing is ever printed
//! except file names.

use minisign::{PublicKeyBox, SecretKeyBox, SignatureBox};
use std::io::Cursor;

fn run() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("sign") if a.len() == 5 => sign(&a[2], &a[3], &a[4]),
        Some("verify") if a.len() == 6 => verify(&a[2], &a[3], &a[4], &a[5]),
        Some("test-keys") if a.len() == 4 => {
            let kp = minisign::KeyPair::generate_unencrypted_keypair().map_err(|e| e.to_string())?;
            std::fs::write(&a[2], kp.pk.to_box().map_err(|e| e.to_string())?.to_string()).map_err(|e| e.to_string())?;
            std::fs::write(&a[3], kp.sk.to_box(None).map_err(|e| e.to_string())?.to_string()).map_err(|e| e.to_string())
        }
        _ => Err("usage: kitbag-sign sign <file> <version> <asset> | verify <file> <pubkey> <version> <asset> | test-keys <pub> <secret>".into()),
    }
}

fn comment(version: &str, asset: &str) -> String {
    format!("kitbag version={version} asset={asset}")
}

fn sign(file: &str, version: &str, asset: &str) -> Result<(), String> {
    let key_text = match std::env::var("MINISIGN_KEY") {
        Ok(t) if !t.trim().is_empty() => t,
        _ => std::fs::read_to_string(std::env::var("MINISIGN_KEY_FILE").map_err(|_| "set MINISIGN_KEY (the secret key text) or MINISIGN_KEY_FILE".to_string())?).map_err(|e| e.to_string())?,
    };
    let pass = std::env::var("MINISIGN_PASSWORD").ok().filter(|p| !p.is_empty());
    let boxed = SecretKeyBox::from_string(key_text.trim()).map_err(|e| format!("the secret key is not valid: {e}"))?;
    let sk = match pass {
        Some(p) => boxed.into_secret_key(Some(p)).map_err(|_| "the secret key could not be unlocked (wrong password?)".to_string())?,
        None => boxed.into_unencrypted_secret_key().map_err(|_| "the secret key needs its password: set MINISIGN_PASSWORD".to_string())?,
    };
    let data = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let sig = minisign::sign(None, &sk, Cursor::new(&data), Some(&comment(version, asset)), Some("kitbag release signature")).map_err(|e| e.to_string())?;
    let out = format!("{file}.minisig");
    std::fs::write(&out, sig.to_string()).map_err(|e| e.to_string())?;
    println!("signed {out}");
    Ok(())
}

fn verify(file: &str, pubkey: &str, version: &str, asset: &str) -> Result<(), String> {
    let pk = PublicKeyBox::from_string(std::fs::read_to_string(pubkey).map_err(|e| e.to_string())?.trim()).map_err(|e| e.to_string())?.into_public_key().map_err(|e| e.to_string())?;
    let sig = SignatureBox::from_string(&std::fs::read_to_string(format!("{file}.minisig")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let data = std::fs::read(file).map_err(|e| e.to_string())?;
    minisign::verify(&pk, &sig, Cursor::new(&data), true, false, false).map_err(|_| "the signature does NOT verify with the public key in the repository".to_string())?;
    let want = comment(version, asset);
    if sig.trusted_comment().map_err(|e| e.to_string())? != want {
        return Err(format!("the trusted comment is not {want:?}"));
    }
    println!("verified {file}");
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
