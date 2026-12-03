//! The steps around downloading and installing, in the order the app and `kb update` use them.

use super::apply::{self, ApplyError, Hooks, StartOutcome};
use super::download::{self, Progress};
use super::{extract, verify, InstallKind};
use crate::update::{self, Info};
use minisign_verify::PublicKey;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Instant;

/// A downloaded file that has passed every check.
pub struct Verified {
    pub version: String,
    pub asset: String,
    pub data: Vec<u8>,
    pub sig: String,
}

fn hex_eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Download the release file for this kind of install and check size, SHA-256 and signature.
/// Nothing is written to disk; on any failure the bytes are simply dropped.
pub fn download_verified(info: &Info, kind: InstallKind, current: &str, key: &PublicKey, progress: &Progress) -> Result<Verified, String> {
    super::allowed()?;
    if update::compare(current, &info.version) != Some(Ordering::Less) {
        return Err(format!("Version {} is not newer than the one you have ({current}).", info.version));
    }
    let (asset, size, sha) = match kind {
        InstallKind::Portable => (super::zip_asset(&info.version), info.size, info.sha256.clone()),
        InstallKind::Msi => (super::msi_asset(&info.version), info.msi_size, info.msi_sha256.clone()),
    };
    if size == 0 || sha.is_empty() {
        return Err("The release does not list this file's size and checksum, so it cannot be verified. Nothing was installed.".into());
    }
    let sig_url = super::asset_url(&info.version, &super::sig_asset(&asset));
    let sig_bytes = download::fetch(&sig_url, 4096, &Progress::default()).map_err(|e| format!("Could not get the signature: {e}"))?;
    let sig = String::from_utf8(sig_bytes).map_err(|_| "The signature file is not text, so nothing was installed.".to_string())?;
    let data = download::fetch(&super::asset_url(&info.version, &asset), size, progress)?;
    if data.len() as u64 != size {
        return Err(format!("The download is {} bytes but the release says {size}. It was deleted and nothing was installed.", data.len()));
    }
    if !hex_eq(&format!("{:x}", Sha256::digest(&data)), &sha) {
        return Err("The download's checksum does not match the release. It was deleted and nothing was installed.".into());
    }
    verify::verify(key, &data, &sig, &info.version, &asset, current).map_err(|e| format!("The signature check failed: {e}. The download was deleted and nothing was installed."))?;
    Ok(Verified { version: info.version.clone(), asset, data, sig })
}

/// Unpack a verified zip and swap the files of a portable copy. Nothing changes on failure.
pub fn install_portable(app: &Path, exe_name: &str, v: &Verified, current: &str, hooks: Hooks) -> Result<(), ApplyError> {
    super::allowed().map_err(ApplyError::Failed)?;
    apply::check_writable(app)?;
    let newd = apply::stage_dir(app).join("new");
    let _ = std::fs::remove_dir_all(&newd);
    let result = (|| {
        let files = extract::extract_zip(&v.data, &newd).map_err(ApplyError::Failed)?;
        let items = apply::plan(app, exe_name, &files).map_err(ApplyError::Failed)?;
        let busy = apply::others_running(app);
        if !busy.is_empty() {
            return Err(ApplyError::InUse(apply::describe_running(app, &busy)));
        }
        apply::apply(app, current, &v.version, &items, hooks)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&newd);
        apply::cleanup(app);
    }
    result
}

/// The new version, started and being watched until it confirms it is up.
pub struct Launched {
    child: Child,
    pub to: String,
    pub app: std::path::PathBuf,
    started_at: Instant,
}

impl Launched {
    pub fn waited(&self) -> std::time::Duration {
        self.started_at.elapsed()
    }

    /// Non-blocking. `None` while still waiting.
    pub fn poll(&mut self) -> Option<StartOutcome> {
        let marker = apply::stage_dir(&self.app).join("started");
        let confirmed = |to: &str| std::fs::read_to_string(&marker).map(|s| s.trim() == to).unwrap_or(false);
        if confirmed(&self.to) {
            return Some(StartOutcome::Started);
        }
        if let Ok(Some(status)) = self.child.try_wait() {
            return Some(if confirmed(&self.to) { StartOutcome::Started } else { StartOutcome::Exited(status.code()) });
        }
        if self.started_at.elapsed() >= apply::START_WAIT {
            return Some(StartOutcome::TimedOut);
        }
        None
    }

    /// The new version failed (or the user gave up waiting): stop it and put the old files back.
    pub fn restore_previous(mut self) -> Result<(), String> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        apply::rollback(&self.app)
    }
}

/// Start the freshly installed program. The caller keeps running until `poll` says `Started`.
pub fn launch_new(app: &Path, exe_name: &str, to: &str) -> Result<Launched, String> {
    let exe = app.join(exe_name);
    let child = Command::new(&exe).arg("--after-update").spawn().map_err(|e| format!("Could not start the new version: {e}"))?;
    Ok(Launched { child, to: to.to_string(), app: app.to_path_buf(), started_at: Instant::now() })
}

/// Call at every start (`gui` = the window program, which is the one that confirms an update).
/// Returns a message worth showing, if anything happened.
pub fn startup(version: &str, gui: bool) -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let app = apply::app_dir_for(&exe)?;
    startup_in(&app, running_from_backup(&exe), version, gui)
}

fn running_from_backup(exe: &Path) -> bool {
    apply::running_from_backup(exe)
}

pub fn startup_in(app: &Path, from_backup: bool, version: &str, gui: bool) -> Option<String> {
    if !apply::stage_dir(app).exists() {
        return None;
    }
    let journal = apply::load(app);
    // Only the window program confirms a new version: a stray `kb` run proves nothing about it.
    if let Some(j) = &journal {
        if j.state == apply::State::Applied && !from_backup && !gui {
            return None;
        }
    }
    match apply::recover(app, version, from_backup) {
        apply::Recovery::RolledBack(m) | apply::Recovery::Problem(m) => Some(m),
        apply::Recovery::Confirmed(v) => Some(format!("Kitbag was updated to version {v}.")),
        apply::Recovery::Nothing => {
            apply::cleanup(app);
            None
        }
    }
}

/// `kb update --recover`: undo an update that did not finish or did not start, by hand.
pub fn manual_recover(app: &Path) -> Result<String, String> {
    match apply::load(app) {
        None => {
            apply::cleanup(app);
            Ok("Nothing to recover: no update is in progress.".into())
        }
        Some(j) if j.state == apply::State::Confirmed => {
            apply::cleanup(app);
            Ok("The last update was completed; leftover files were removed.".into())
        }
        Some(j) => apply::rollback(app).map(|_| format!("Version {} was rolled back; the previous files are in place again.", j.to)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfupdate::extract::testzip::make;
    use crate::selfupdate::verify::testkit;
    use std::fs;

    fn app_with_old() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("kitbag.exe"), "OLD").unwrap();
        fs::write(d.path().join("kb.exe"), "OLDKB").unwrap();
        fs::write(d.path().join("kitbag-settings.json"), "MINE").unwrap();
        d
    }

    fn verified(zip: Vec<u8>) -> Verified {
        Verified { version: "0.6.0".into(), asset: super::super::zip_asset("0.6.0"), data: zip, sig: String::new() }
    }

    #[test]
    fn install_swaps_files_then_the_new_version_confirms_and_cleans_up() {
        let d = app_with_old();
        let a = d.path();
        let v = verified(make(&[("kitbag.exe", b"NEW"), ("kb.exe", b"NEWKB")]));
        install_portable(a, "kitbag.exe", &v, "0.5.2", Hooks::default()).unwrap();
        assert_eq!(fs::read_to_string(a.join("kitbag.exe")).unwrap(), "NEW");
        // A stray `kb` start does not confirm; the window program does.
        assert_eq!(startup_in(a, false, "0.6.0", false), None);
        assert!(startup_in(a, false, "0.6.0", true).unwrap().contains("updated to version 0.6.0"));
        assert_eq!(startup_in(a, false, "0.6.0", true), None);
        assert!(!apply::stage_dir(a).exists());
        assert_eq!(fs::read_to_string(a.join("kitbag-settings.json")).unwrap(), "MINE");
    }

    #[test]
    fn a_bad_zip_changes_nothing_and_leaves_no_temp_files() {
        let d = app_with_old();
        let a = d.path();
        let v = verified(b"not a zip".to_vec());
        assert!(install_portable(a, "kitbag.exe", &v, "0.5.2", Hooks::default()).is_err());
        assert_eq!(fs::read_to_string(a.join("kitbag.exe")).unwrap(), "OLD");
        assert!(!apply::stage_dir(a).join("new").exists());
        let v = verified(make(&[("readme.txt", b"no program in here")]));
        assert!(install_portable(a, "kitbag.exe", &v, "0.5.2", Hooks::default()).is_err());
        assert_eq!(fs::read_to_string(a.join("kitbag.exe")).unwrap(), "OLD");
    }

    #[test]
    fn a_failed_replace_rolls_back_and_reports() {
        let d = app_with_old();
        let a = d.path();
        let v = verified(make(&[("kitbag.exe", b"NEW"), ("kb.exe", b"NEWKB")]));
        let e = install_portable(a, "kitbag.exe", &v, "0.5.2", Hooks { fail_at: Some(3), kill_at: None }).unwrap_err();
        assert!(e.to_string().contains("restored"), "{e}");
        assert_eq!(fs::read_to_string(a.join("kitbag.exe")).unwrap(), "OLD");
        assert_eq!(fs::read_to_string(a.join("kb.exe")).unwrap(), "OLDKB");
    }

    #[test]
    fn startup_after_an_interrupted_update_restores_the_old_files() {
        let d = app_with_old();
        let a = d.path();
        let v = verified(make(&[("kitbag.exe", b"NEW"), ("kb.exe", b"NEWKB")]));
        let _ = install_portable(a, "kitbag.exe", &v, "0.5.2", Hooks { fail_at: None, kill_at: Some(3) });
        let m = startup_in(a, false, "0.5.2", false).unwrap();
        assert!(m.contains("interrupted"), "{m}");
        assert_eq!(fs::read_to_string(a.join("kitbag.exe")).unwrap(), "OLD");
    }

    #[test]
    fn manual_recover_restores_an_unconfirmed_update() {
        let d = app_with_old();
        let a = d.path();
        let v = verified(make(&[("kitbag.exe", b"NEW"), ("kb.exe", b"NEWKB")]));
        install_portable(a, "kitbag.exe", &v, "0.5.2", Hooks::default()).unwrap();
        assert!(manual_recover(a).unwrap().contains("rolled back"));
        assert_eq!(fs::read_to_string(a.join("kitbag.exe")).unwrap(), "OLD");
        assert!(manual_recover(a).unwrap().contains("Nothing to recover"));
    }

    #[test]
    fn nothing_is_offered_when_the_feed_lacks_size_or_checksum() {
        let keys = testkit::keys();
        let key = testkit::verify_key(&keys);
        let info = Info { version: "0.6.0".into(), page: String::new(), url: String::new(), sha256: String::new(), size: 0, msi_sha256: String::new(), msi_size: 0, notes: String::new(), published: String::new() };
        let e = download_verified(&info, InstallKind::Portable, "0.5.2", &key, &Progress::default()).err().unwrap();
        assert!(e.contains("cannot be verified"), "{e}");
        let e = download_verified(&info, InstallKind::Portable, "0.6.0", &key, &Progress::default()).err().unwrap();
        assert!(e.contains("not newer"), "{e}");
    }
}
