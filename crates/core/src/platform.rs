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
