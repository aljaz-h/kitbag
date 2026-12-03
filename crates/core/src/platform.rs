//! Thin OS-specific helpers: running built-in Windows tools, opening Explorer,
//! drive health via PowerShell. Parsing is kept separate so it is testable anywhere.

use serde::Serialize;
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Run a program and capture its output. On Windows no console window flashes up.
pub fn run_capture(program: &str, args: &[&str]) -> Result<String, String> {
    let mut c = Command::new(program);
    c.args(args);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let out = c.output().map_err(|e| format!("{program}: {e}"))?;
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() && !err.trim().is_empty() {
        s.push('\n');
        s.push_str(err.trim());
    }
    Ok(s)
}

/// Who can access this path (icacls on Windows, `ls -ld` elsewhere).
pub fn permissions(path: &Path) -> Result<String, String> {
    let p = path.to_string_lossy().into_owned();
    #[cfg(windows)]
    {
        run_capture("icacls", &[&p])
    }
    #[cfg(not(windows))]
    {
        run_capture("ls", &["-ld", &p])
    }
}

/// Mapped network drives and their state (`net use`). Windows only.
pub fn mapped_drives() -> Result<String, String> {
    #[cfg(windows)]
    {
        run_capture("net", &["use"])
    }
    #[cfg(not(windows))]
    {
        Err("Mapped drives are a Windows feature.".into())
    }
}

/// Show a file or folder in the system file manager.
pub fn open_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        let mut c = Command::new("explorer");
        if path.is_file() {
            c.raw_arg(format!("/select,\"{}\"", path.display()));
        } else {
            c.arg(path);
        }
        let _ = c.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(path).spawn();
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let dir = if path.is_file() { path.parent().unwrap_or(path) } else { path };
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}

/// Open a web address in the default browser.
pub fn open_url(url: &str) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer").arg(url).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PhysicalDisk {
    pub name: String,
    pub media: String,
    pub bus: String,
    pub health: String,
    pub status: String,
    pub size_bytes: u64,
    pub temp_c: Option<i64>,
    pub wear_pct: Option<i64>,
    pub power_on_hours: Option<i64>,
    pub read_errors: Option<i64>,
    pub write_errors: Option<i64>,
    /// Plain-English warnings derived from the numbers above.
    pub warnings: Vec<String>,
}

#[cfg(windows)]
const HEALTH_SCRIPT: &str = r#"
$d = Get-PhysicalDisk | ForEach-Object {
  $r = $_ | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue
  [pscustomobject]@{
    Name=$_.FriendlyName; Media=[string]$_.MediaType; Bus=[string]$_.BusType
    Health=[string]$_.HealthStatus; Status=[string]$_.OperationalStatus
    SizeBytes=[int64]$_.Size; TempC=$r.Temperature; Wear=$r.Wear
    PowerOnHours=$r.PowerOnHours; ReadErrors=$r.ReadErrorsTotal; WriteErrors=$r.WriteErrorsTotal
  }
}
ConvertTo-Json -InputObject @($d) -Compress
"#;

/// Drive health from Windows Storage Management (no admin needed for basic health;
/// temperature/wear/hours may be blank without admin rights or on some USB bridges).
pub fn physical_disks() -> Result<Vec<PhysicalDisk>, String> {
    #[cfg(windows)]
    {
        let out = run_capture(
            "powershell",
            &["-NoProfile", "-NonInteractive", "-Command", HEALTH_SCRIPT],
        )?;
        parse_physical_disks(&out)
    }
    #[cfg(not(windows))]
    {
        Err("Drive health uses Windows storage APIs and is only available on Windows.".into())
    }
}

pub fn parse_physical_disks(json: &str) -> Result<Vec<PhysicalDisk>, String> {
    let v: serde_json::Value =
        serde_json::from_str(json.trim()).map_err(|e| format!("could not parse drive data: {e}"))?;
    let items: Vec<&serde_json::Value> = match &v {
        serde_json::Value::Array(a) => a.iter().collect(),
        serde_json::Value::Null => vec![],
        other => vec![other],
    };
    let s = |x: &serde_json::Value, k: &str| x.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let n = |x: &serde_json::Value, k: &str| x.get(k).and_then(|v| v.as_i64());
    let mut out = Vec::new();
    for x in items {
        let mut d = PhysicalDisk {
            name: s(x, "Name"),
            media: s(x, "Media"),
            bus: s(x, "Bus"),
            health: s(x, "Health"),
            status: s(x, "Status"),
            size_bytes: n(x, "SizeBytes").unwrap_or(0).max(0) as u64,
            temp_c: n(x, "TempC").filter(|t| *t > 0),
            wear_pct: n(x, "Wear"),
            power_on_hours: n(x, "PowerOnHours"),
            read_errors: n(x, "ReadErrors"),
            write_errors: n(x, "WriteErrors"),
            warnings: vec![],
        };
        if !d.health.is_empty() && !d.health.eq_ignore_ascii_case("healthy") {
            d.warnings.push(format!("Health reported as {} - back up data and investigate", d.health));
        }
        if let Some(w) = d.wear_pct {
            if w >= 80 {
                d.warnings.push(format!("SSD wear at {w}% - plan a replacement"));
            }
        }
        if let Some(t) = d.temp_c {
            if t >= 60 {
                d.warnings.push(format!("Running hot ({t} C) - check airflow"));
            }
        }
        if d.read_errors.unwrap_or(0) > 0 || d.write_errors.unwrap_or(0) > 0 {
            d.warnings.push("Read/write errors recorded by the drive".into());
        }
        out.push(d);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_array_and_single_object() {
        let arr = r#"[{"Name":"Samsung SSD","Media":"SSD","Bus":"NVMe","Health":"Healthy","Status":"OK","SizeBytes":500107862016,"TempC":41,"Wear":3,"PowerOnHours":1200,"ReadErrors":0,"WriteErrors":0}]"#;
        let v = parse_physical_disks(arr).unwrap();
        assert_eq!(v.len(), 1);
        assert!(v[0].warnings.is_empty());
        assert_eq!(v[0].temp_c, Some(41));

        let single = r#"{"Name":"Old HDD","Media":"HDD","Bus":"SATA","Health":"Warning","Status":"OK","SizeBytes":1000,"TempC":null,"Wear":85,"PowerOnHours":null,"ReadErrors":2,"WriteErrors":null}"#;
        let v = parse_physical_disks(single).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].warnings.len(), 3); // health, wear, errors
        assert_eq!(v[0].temp_c, None);
    }

    #[test]
    fn empty_and_garbage() {
        assert!(parse_physical_disks("[]").unwrap().is_empty());
        assert!(parse_physical_disks("not json").is_err());
    }
}

/// Run a PowerShell snippet and return its text output. Windows only.
pub fn powershell(script: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        run_capture("powershell", &["-NoProfile", "-NonInteractive", "-Command", script])
    }
    #[cfg(not(windows))]
    {
        let _ = script;
        Err("This tool uses Windows features and is only available on Windows.".into())
    }
}

/// PowerShell's `ConvertTo-Json` gives a bare object for one item, an array for many and
/// nothing for none; normalise all three to a list.
pub fn json_items(text: &str) -> Result<Vec<serde_json::Value>, String> {
    let t = text.trim().trim_start_matches('\u{feff}');
    if t.is_empty() {
        return Ok(vec![]);
    }
    match serde_json::from_str::<serde_json::Value>(t).map_err(|e| format!("could not read the result: {e}"))? {
        serde_json::Value::Array(a) => Ok(a),
        serde_json::Value::Null => Ok(vec![]),
        other => Ok(vec![other]),
    }
}

pub(crate) fn jstr(v: &serde_json::Value, k: &str) -> String {
    match v.get(k) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        // PowerShell serialises "nothing" as {} in some cases; never show that to the user.
        Some(serde_json::Value::Object(_)) | Some(serde_json::Value::Array(_)) => String::new(),
        Some(o) => o.to_string(),
    }
}

// ---------------------------------------------------------------- install mode and folders

/// The folder the program runs from.
pub fn exe_dir() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// True when installed by the MSI (it drops a `kitbag.installed` marker beside the program).
/// An installed copy lives in Program Files, so its data goes to the user profile instead
/// of beside the exe; otherwise elevated and normal runs would write to different places.
pub fn installed() -> bool {
    exe_dir().map(|d| d.join("kitbag.installed").exists()).unwrap_or(false)
}

/// Per-user data folder: `%LOCALAPPDATA%\Kitbag` (or `~/.local/share/kitbag`).
pub fn user_data_dir() -> std::path::PathBuf {
    #[cfg(windows)]
    {
        if let Ok(a) = std::env::var("LOCALAPPDATA") {
            return std::path::PathBuf::from(a).join("Kitbag");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(h) = std::env::var("HOME") {
            return std::path::PathBuf::from(h).join(".local").join("share").join("kitbag");
        }
    }
    std::env::temp_dir().join("kitbag")
}

/// Machine-wide data folder: `%ProgramData%\Kitbag`.
pub fn program_data_dir() -> std::path::PathBuf {
    #[cfg(windows)]
    {
        if let Ok(a) = std::env::var("ProgramData") {
            return std::path::PathBuf::from(a).join("Kitbag");
        }
    }
    user_data_dir()
}

/// The first of `candidates` that can be created and written to.
pub fn first_writable(candidates: &[std::path::PathBuf]) -> Option<std::path::PathBuf> {
    for c in candidates {
        if std::fs::create_dir_all(c).is_ok() {
            let probe = c.join(".write-test");
            if std::fs::write(&probe, b"").is_ok() {
                let _ = std::fs::remove_file(&probe);
                return Some(c.clone());
            }
        }
    }
    None
}

// ---------------------------------------------------------------- registry (read only)

#[derive(Debug, Clone, PartialEq)]
pub enum RegValue {
    Dword(u32),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    LocalMachine,
    CurrentUser,
}

/// Read one registry value. `None` on other systems, or when it does not exist.
pub fn reg_value(hive: Hive, key: &str, name: &str) -> Option<RegValue> {
    #[cfg(windows)]
    {
        winreg::get(hive, key, name)
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, key, name);
        None
    }
}

#[cfg(windows)]
mod winreg {
    use super::{Hive, RegValue};
    use std::ffi::c_void;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(hkey: isize, subkey: *const u16, value: *const u16, flags: u32, ty: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn get(hive: Hive, key: &str, name: &str) -> Option<RegValue> {
        let root: isize = match hive {
            Hive::LocalMachine => 0x8000_0002u32 as i32 as isize,
            Hive::CurrentUser => 0x8000_0001u32 as i32 as isize,
        };
        let (k, n) = (wide(key), wide(name));
        // REG_SZ | REG_EXPAND_SZ | REG_DWORD; 64-bit view so the answer does not depend on how we were built.
        let flags: u32 = 0x2 | 0x4 | 0x10 | 0x0001_0000; // RRF_SUBKEY_WOW6464KEY
        let mut ty: u32 = 0;
        let mut size: u32 = 0;
        unsafe {
            if RegGetValueW(root, k.as_ptr(), n.as_ptr(), flags, &mut ty, std::ptr::null_mut(), &mut size) != 0 {
                return None;
            }
            let mut buf = vec![0u8; size as usize + 2];
            let mut size2 = size;
            if RegGetValueW(root, k.as_ptr(), n.as_ptr(), flags, &mut ty, buf.as_mut_ptr() as *mut c_void, &mut size2) != 0 {
                return None;
            }
            if ty == 4 {
                let v = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
                return Some(RegValue::Dword(v));
            }
            let units: Vec<u16> = buf[..size2 as usize].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
            Some(RegValue::Text(String::from_utf16_lossy(&units)))
        }
    }
}

/// Start this program again with administrator rights (shows the Windows UAC prompt).
/// `Ok` means the new copy was started; the caller should then close this one.
pub fn restart_elevated() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    run_elevated(&exe, "")
}

/// Start `exe` with `args` (one command-line string) as administrator. Windows shows its own
/// UAC prompt; `Ok` only means the prompt was accepted and the program was started.
pub fn run_elevated(exe: &Path, args: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(hwnd: *mut c_void, verb: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
        }
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let verb = wide("runas");
        let file = wide(&exe.display().to_string());
        let params = wide(args);
        let p = if args.is_empty() { std::ptr::null() } else { params.as_ptr() };
        let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), p, std::ptr::null(), 1) };
        if r > 32 {
            Ok(())
        } else {
            Err("Windows did not start the elevated copy (the prompt was probably cancelled). Kitbag keeps running as it was.".into())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (exe, args);
        Err("Restarting with administrator rights is only available on Windows.".into())
    }
}

/// A simple Windows message box (for the helper that runs without a window of its own).
pub fn message_box(title: &str, text: &str) {
    // Unattended runs (CI, scripts) can ask for the text on stderr instead of a dialog.
    if std::env::var_os("KITBAG_NO_DIALOG").is_some() {
        eprintln!("{title}: {text}");
        return;
    }
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide(title).as_ptr(), 0x40) };
    }
    #[cfg(not(windows))]
    eprintln!("{title}: {text}");
}
