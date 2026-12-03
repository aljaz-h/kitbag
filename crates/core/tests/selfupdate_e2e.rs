//! End-to-end update tests against a local test server (needs `--features update-test`).
//! Real HTTP, real signatures, real files in a temporary program folder. Nothing touches the
//! real releases.

use kitbag_core::selfupdate::apply::Hooks;
use kitbag_core::selfupdate::download::Progress;
use kitbag_core::selfupdate::flow::{download_verified, install_portable};
use kitbag_core::selfupdate::{msi_asset, sig_asset, zip_asset, InstallKind};
use kitbag_core::update::Info;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Routes = Arc<Mutex<HashMap<String, (u16, Vec<u8>, u64)>>>; // path -> (status, body, ms between 8 KiB chunks)

fn serve() -> (String, Routes) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let routes: Routes = Arc::new(Mutex::new(HashMap::new()));
    let r2 = routes.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let routes = r2.clone();
            std::thread::spawn(move || {
                let mut s = s;
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (status, body, delay) = routes.lock().unwrap().get(&path).cloned().unwrap_or((404, b"nope".to_vec(), 0));
                let _ = write!(s, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                for chunk in body.chunks(8192) {
                    if s.write_all(chunk).is_err() {
                        return;
                    }
                    if delay > 0 {
                        std::thread::sleep(Duration::from_millis(delay));
                    }
                }
            });
        }
    });
    (base, routes)
}

struct Keys {
    pk: minisign::PublicKey,
    sk: minisign::SecretKey,
}
fn keys() -> Keys {
    let kp = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    Keys { pk: kp.pk, sk: kp.sk }
}
fn sign(k: &Keys, data: &[u8], version: &str, asset: &str) -> Vec<u8> {
    minisign::sign(Some(&k.pk), &k.sk, std::io::Cursor::new(data), Some(&format!("kitbag version={version} asset={asset}")), Some("t")).unwrap().to_string().into_bytes()
}
fn key_of(k: &Keys) -> minisign_verify::PublicKey {
    minisign_verify::PublicKey::decode(&k.pk.to_box().unwrap().to_string()).unwrap()
}
fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (n, d) in files {
        w.start_file(*n, o).unwrap();
        w.write_all(d).unwrap();
    }
    w.finish().unwrap().into_inner()
}
fn info_for(zip: &[u8], msi: &[u8]) -> Info {
    Info {
        version: "0.6.0".into(),
        page: String::new(),
        url: String::new(),
        sha256: format!("{:x}", Sha256::digest(zip)),
        size: zip.len() as u64,
        msi_sha256: format!("{:x}", Sha256::digest(msi)),
        msi_size: msi.len() as u64,
        notes: String::new(),
        published: String::new(),
    }
}
fn publish(routes: &Routes, k: &Keys, zip: &[u8], served: &[u8]) {
    let a = zip_asset("0.6.0");
    let mut r = routes.lock().unwrap();
    r.insert(format!("/{a}"), (200, served.to_vec(), 0));
    r.insert(format!("/{}", sig_asset(&a)), (200, sign(k, zip, "0.6.0", &a), 0));
}
fn old_app() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("kitbag.exe"), "OLD").unwrap();
    std::fs::write(d.path().join("kb.exe"), "OLDKB").unwrap();
    std::fs::write(d.path().join("kitbag-settings.json"), "MINE").unwrap();
    d
}
fn dl(info: &Info, key: &minisign_verify::PublicKey, p: &Progress) -> Result<kitbag_core::selfupdate::flow::Verified, String> {
    download_verified(info, InstallKind::Portable, "0.5.2", key, p)
}

#[test]
fn update_scenarios() {
    let (base, routes) = serve();
    std::env::set_var("KITBAG_UPDATE_TEST_BASE", &base);
    let k = keys();
    let key = key_of(&k);
    let zip = make_zip(&[("kitbag.exe", b"NEW"), ("kb.exe", b"NEWKB")]);
    let info = info_for(&zip, b"msi");

    // 1. A good update downloads, verifies and installs.
    publish(&routes, &k, &zip, &zip);
    let v = dl(&info, &key, &Progress::default()).expect("good update");
    let app = old_app();
    install_portable(app.path(), "kitbag.exe", &v, "0.5.2", Hooks::default()).unwrap();
    assert_eq!(std::fs::read_to_string(app.path().join("kitbag.exe")).unwrap(), "NEW");
    assert_eq!(std::fs::read_to_string(app.path().join("kitbag-settings.json")).unwrap(), "MINE");

    // 2. A corrupted download (same size, one byte changed) is rejected by the checksum.
    let mut bad = zip.clone();
    let mid = bad.len() / 2;
    bad[mid] ^= 0xff;
    publish(&routes, &k, &zip, &bad);
    let e = dl(&info, &key, &Progress::default()).err().unwrap();
    assert!(e.contains("checksum"), "{e}");

    // 3. A truncated download is rejected by the size check.
    publish(&routes, &k, &zip, &zip[..zip.len() - 10]);
    let e = dl(&info, &key, &Progress::default()).err().unwrap();
    assert!(e.contains("bytes"), "{e}");

    // 4. Right bytes, signed by someone else: rejected (checksum in the feed is not enough).
    let other = keys();
    publish(&routes, &other, &zip, &zip);
    let e = dl(&info, &key, &Progress::default()).err().unwrap();
    assert!(e.contains("signature"), "{e}");

    // 5. An old genuinely signed build offered as the new version: rejected.
    {
        let a = zip_asset("0.6.0");
        let mut r = routes.lock().unwrap();
        r.insert(format!("/{a}"), (200, zip.clone(), 0));
        r.insert(format!("/{}", sig_asset(&a)), (200, sign(&k, &zip, "0.5.9", &zip_asset("0.5.9")), 0));
    }
    let e = dl(&info, &key, &Progress::default()).err().unwrap();
    assert!(e.contains("0.5.9"), "{e}");

    // 6. Missing signature file: no fallback, nothing installed.
    publish(&routes, &k, &zip, &zip);
    routes.lock().unwrap().remove(&format!("/{}", sig_asset(&zip_asset("0.6.0"))));
    let e = dl(&info, &key, &Progress::default()).err().unwrap();
    assert!(e.contains("signature"), "{e}");

    // 7. Missing asset (404).
    routes.lock().unwrap().remove(&format!("/{}", zip_asset("0.6.0")));
    publish(&routes, &k, &zip, &zip);
    routes.lock().unwrap().remove(&format!("/{}", zip_asset("0.6.0")));
    let e = dl(&info, &key, &Progress::default()).err().unwrap();
    assert!(e.contains("not part of the release"), "{e}");

    // 8. Cancel while downloading.
    let big = make_zip(&[("kitbag.exe", &vec![7u8; 600_000]), ("kb.exe", b"x")]);
    let big_info = info_for(&big, b"msi");
    {
        let a = zip_asset("0.6.0");
        let mut r = routes.lock().unwrap();
        r.insert(format!("/{a}"), (200, big.clone(), 40)); // slow: 40 ms per 8 KiB
        r.insert(format!("/{}", sig_asset(&a)), (200, sign(&k, &big, "0.6.0", &a), 0));
    }
    let p = Progress::new();
    let p2 = p.clone();
    let key2 = key_of(&k);
    let h = std::thread::spawn(move || dl(&big_info, &key2, &p2));
    std::thread::sleep(Duration::from_millis(400));
    assert!(p.done.load(Ordering::Relaxed) > 0, "download should have started");
    p.cancel();
    let e = h.join().unwrap().err().unwrap();
    assert_eq!(e, "Cancelled.");

    // 9. The installer asset is checked the same way (and a zip signature cannot stand in for it).
    let msi = b"fake msi bytes".to_vec();
    let minfo = info_for(&zip, &msi);
    {
        let a = msi_asset("0.6.0");
        let mut r = routes.lock().unwrap();
        r.insert(format!("/{a}"), (200, msi.clone(), 0));
        r.insert(format!("/{}", sig_asset(&a)), (200, sign(&k, &msi, "0.6.0", &zip_asset("0.6.0")), 0));
    }
    let e = download_verified(&minfo, InstallKind::Msi, "0.5.2", &key, &Progress::default()).err().unwrap();
    assert!(e.contains("signature"), "{e}");
    {
        let a = msi_asset("0.6.0");
        routes.lock().unwrap().insert(format!("/{}", sig_asset(&a)), (200, sign(&k, &msi, "0.6.0", &a), 0));
    }
    assert!(download_verified(&minfo, InstallKind::Msi, "0.5.2", &key, &Progress::default()).is_ok());
}

#[test]
fn a_read_only_folder_is_reported_and_nothing_changes() {
    // Occupying the staging path with a file makes the folder unusable, whoever runs the test.
    let app = old_app();
    std::fs::write(app.path().join(".kitbag-update"), "blocker").unwrap();
    let v = kitbag_core::selfupdate::flow::Verified { version: "0.6.0".into(), asset: zip_asset("0.6.0"), data: make_zip(&[("kitbag.exe", b"NEW")]), sig: String::new() };
    let e = install_portable(app.path(), "kitbag.exe", &v, "0.5.2", Hooks::default()).unwrap_err();
    assert!(e.to_string().contains("administrator"), "{e}");
    assert_eq!(std::fs::read_to_string(app.path().join("kitbag.exe")).unwrap(), "OLD");
}
