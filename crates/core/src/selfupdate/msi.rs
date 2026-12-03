//! Updating an installed copy (MSI): run the verified installer as administrator.
//!
//! The app downloads and verifies the installer, stores it in the user's folder, then starts
//! *itself* elevated in a helper mode (Windows shows its own admin prompt). The helper does not
//! trust the file the app left behind: it re-opens it so nobody can write to it, verifies the
//! signature again from memory, writes the verified bytes into a folder only administrators can
//! use, holds that copy open (no writers) and only then runs `msiexec` on it. Swapping the
//! file between "checked" and "installed" is therefore not possible.
//!
//! The installer replaces files that are in use by Kitbag, so Kitbag closes first; the helper
//! waits for it to exit and refuses to start while another Kitbag, `kb` or a bundled tool runs.

use super::flow::Verified;
use super::{msi_asset, verify};
use minisign_verify::PublicKey;
use std::fs::File;
use std::path::{Path, PathBuf};

pub const HELPER_FLAG: &str = "--install-update";

/// Where the app leaves the verified installer for the helper (user-writable on purpose; the
/// helper re-verifies, so this folder is not trusted).
pub fn handoff_dir(version: &str) -> PathBuf {
    crate::platform::user_data_dir().join("update").join(version)
}

/// Write the verified installer and its signature where the helper will look.
pub fn prepare(v: &Verified) -> Result<(PathBuf, PathBuf), String> {
    let dir = handoff_dir(&v.version);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let msi = dir.join(&v.asset);
    let sig = dir.join(super::sig_asset(&v.asset));
    std::fs::write(&msi, &v.data).map_err(|e| format!("could not save the installer: {e} (is the disk full?)"))?;
    std::fs::write(&sig, &v.sig).map_err(|e| format!("could not save the signature: {e}"))?;
    Ok((msi, sig))
}

fn quote(p: &Path) -> String {
    format!("\"{}\"", p.display().to_string().replace('"', ""))
}

/// Ask Windows for administrator rights and start the helper. The caller must then close Kitbag.
pub fn launch_elevated(msi: &Path, sig: &Path, version: &str) -> Result<(), String> {
    super::allowed()?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let args = format!("{HELPER_FLAG} {} {} {version} {}", quote(msi), quote(sig), std::process::id());
    crate::platform::run_elevated(&exe, &args)
}

#[derive(Debug, Clone, PartialEq)]
pub struct HelperArgs {
    pub msi: PathBuf,
    pub sig: PathBuf,
    pub version: String,
    pub parent_pid: u32,
}

pub fn parse_helper_args(args: &[String]) -> Option<HelperArgs> {
    let i = args.iter().position(|a| a == HELPER_FLAG)?;
    let rest = &args[i + 1..];
    if rest.len() < 4 {
        return None;
    }
    Some(HelperArgs { msi: rest[0].clone().into(), sig: rest[1].clone().into(), version: rest[2].clone(), parent_pid: rest[3].parse().ok()? })
}

/// Open `path` so that no one else can write to it or delete it while we hold it.
#[cfg(windows)]
fn open_locked(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).share_mode(1 /* FILE_SHARE_READ only */).open(path)
}
#[cfg(not(windows))]
fn open_locked(path: &Path) -> std::io::Result<File> {
    File::open(path)
}

/// Read the installer through a locked handle and verify it. Returns the bytes that were verified.
pub fn load_and_verify(msi: &Path, sig: &Path, version: &str, current: &str, key: &PublicKey) -> Result<(Vec<u8>, File), String> {
    use std::io::Read;
    let mut f = open_locked(msi).map_err(|e| format!("could not open the installer: {e}"))?;
    let mut data = Vec::new();
    f.read_to_end(&mut data).map_err(|e| format!("could not read the installer: {e}"))?;
    let sig_text = std::fs::read_to_string(sig).map_err(|e| format!("could not read the signature: {e}"))?;
    verify::verify(key, &data, &sig_text, version, &msi_asset(version), current)?;
    Ok((data, f))
}

#[cfg(windows)]
fn secure_dir() -> Result<PathBuf, String> {
    use rand::Rng;
    let dir = crate::platform::program_data_dir().join(format!("update-{:016x}", rand::thread_rng().gen::<u64>()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    // Only SYSTEM and Administrators may use it; inherited rights (which include Users) are removed.
    let r = std::process::Command::new("icacls")
        .arg(&dir)
        .args(["/inheritance:r", "/grant:r", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F"])
        .output()
        .map_err(|e| format!("could not lock the folder down: {e}"))?;
    if !r.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("could not restrict the installer folder to administrators".into());
    }
    Ok(dir)
}

/// The elevated helper. Returns the process exit code.
pub fn run_helper(a: &HelperArgs, current: &str) -> i32 {
    match helper(a, current) {
        Ok(msg) => {
            crate::platform::message_box("Kitbag update", &msg);
            0
        }
        Err(e) => {
            crate::platform::message_box("Kitbag update", &format!("Kitbag was not updated.\n\n{e}"));
            1
        }
    }
}

#[cfg(not(windows))]
fn helper(_a: &HelperArgs, _current: &str) -> Result<String, String> {
    Err("Installing updates with the installer is only available on Windows.".into())
}

#[cfg(windows)]
fn helper(a: &HelperArgs, current: &str) -> Result<String, String> {
    use super::apply;
    use std::io::Write;
    use std::time::{Duration, Instant};
    super::allowed()?;
    if !crate::repair::is_admin() {
        return Err("This step needs administrator rights.".into());
    }
    let key = verify::builtin_key()?;
    // 1. Kitbag (the window that started us) must be closed.
    let t0 = Instant::now();
    loop {
        let pid = sysinfo::Pid::from_u32(a.parent_pid);
        let mut sys = sysinfo::System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
        if sys.process(pid).is_none() {
            break;
        }
        if t0.elapsed() > Duration::from_secs(60) {
            return Err("Kitbag did not close. Close it and update again.".into());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let app = apply::app_dir_for(&std::env::current_exe().map_err(|e| e.to_string())?).ok_or("could not find the program folder")?;
    let busy = apply::others_running(&app);
    if !busy.is_empty() {
        return Err(format!("Close these first, then update again: {}.", apply::describe_running(&app, &busy).join(", ")));
    }
    // 2. Verify through a locked handle, then copy the verified bytes somewhere only admins can reach.
    let (data, _user_copy) = load_and_verify(&a.msi, &a.sig, &a.version, current, &key)?;
    let dir = secure_dir()?;
    let secured = dir.join(msi_asset(&a.version));
    let log = dir.join("install.log");
    {
        let mut f = std::fs::File::create(&secured).map_err(|e| e.to_string())?;
        f.write_all(&data).map_err(|e| format!("could not write the installer: {e}"))?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    // 3. Hold the secured copy so it cannot change, check it is still what was verified, install.
    let hold = open_locked(&secured).map_err(|e| e.to_string())?;
    let again = std::fs::read(&secured).map_err(|e| e.to_string())?;
    if again != data {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("The installer changed after it was checked, so it was not run.".into());
    }
    let status = std::process::Command::new("msiexec").arg("/i").arg(&secured).args(["/passive", "/norestart", "/l*v"]).arg(&log).status();
    drop(hold);
    let outcome = match status {
        Ok(s) if s.success() || s.code() == Some(3010) => Ok(format!("Kitbag {} is installed. Start Kitbag again from the Start menu.{}", a.version, if s.code() == Some(3010) { " Windows asks for a restart to finish." } else { "" })),
        Ok(s) => Err(format!("The installer stopped with code {}. The previous version stays installed unless Windows says otherwise. Log: {}", s.code().unwrap_or(-1), log.display())),
        Err(e) => Err(format!("Could not run the installer: {e}")),
    };
    if outcome.is_ok() {
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(a.msi.parent().unwrap_or(Path::new("")));
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfupdate::verify::testkit;

    #[test]
    fn helper_arguments_parse_and_reject_junk() {
        let a: Vec<String> = ["kitbag.exe", HELPER_FLAG, "C:\\x y\\a.msi", "C:\\x y\\a.msi.minisig", "0.6.0", "123"].iter().map(|s| s.to_string()).collect();
        let h = parse_helper_args(&a).unwrap();
        assert_eq!(h.version, "0.6.0");
        assert_eq!(h.parent_pid, 123);
        assert!(parse_helper_args(&a[..4]).is_none());
        assert!(parse_helper_args(&["kitbag.exe".to_string()]).is_none());
    }

    #[test]
    fn installer_is_verified_from_the_bytes_that_will_be_installed() {
        let k = testkit::keys();
        let key = testkit::verify_key(&k);
        let d = tempfile::tempdir().unwrap();
        let (msi, sig) = (d.path().join("kitbag-0.6.0-x64.msi"), d.path().join("kitbag-0.6.0-x64.msi.minisig"));
        std::fs::write(&msi, b"MSI-BYTES").unwrap();
        std::fs::write(&sig, testkit::sign(&k, b"MSI-BYTES", "kitbag version=0.6.0 asset=kitbag-0.6.0-x64.msi")).unwrap();
        let (bytes, _f) = load_and_verify(&msi, &sig, "0.6.0", "0.5.2", &key).unwrap();
        assert_eq!(bytes, b"MSI-BYTES");
        // While the helper holds the file, it cannot be swapped at all (Windows: deny-write sharing).
        #[cfg(windows)]
        assert!(std::fs::write(&msi, b"EVIL").is_err(), "the held installer must not be writable");
        drop(_f);
        // Swapped for something else between download and install: refused.
        std::fs::write(&msi, b"EVIL").unwrap();
        assert!(load_and_verify(&msi, &sig, "0.6.0", "0.5.2", &key).is_err());
        // A zip-signed file cannot be used as the installer.
        std::fs::write(&msi, b"MSI-BYTES").unwrap();
        std::fs::write(&sig, testkit::sign(&k, b"MSI-BYTES", "kitbag version=0.6.0 asset=kitbag-0.6.0-windows-x64.zip")).unwrap();
        assert!(load_and_verify(&msi, &sig, "0.6.0", "0.5.2", &key).is_err());
    }

    #[test]
    fn handoff_writes_both_files() {
        let v = Verified { version: "9.9.9-test".into(), asset: "kitbag-9.9.9-test-x64.msi".into(), data: b"x".to_vec(), sig: "s".into() };
        let (m, s) = prepare(&v).unwrap();
        assert_eq!(std::fs::read(&m).unwrap(), b"x");
        assert!(s.to_string_lossy().ends_with(".minisig"));
        let _ = std::fs::remove_dir_all(handoff_dir("9.9.9-test"));
    }
}
