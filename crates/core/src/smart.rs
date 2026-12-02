//! Drive health from S.M.A.R.T. data, read with `smartctl` (smartmontools, GPL-2.0-or-later).
//!
//! Kitbag does not link smartmontools; it runs `smartctl` if it can find it (next to
//! kitbag, in a `tools` folder next to kitbag, in the usual install folder, or on PATH).
//! Set `KITBAG_SMARTCTL` to point at a specific copy.

use crate::platform::run_capture;
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Verdict {
    Good,
    Warning,
    Failing,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct SmartDisk {
    pub device: String,
    pub model: String,
    pub serial: String,
    pub capacity_bytes: Option<u64>,
    pub passed: Option<bool>,
    pub temperature_c: Option<i64>,
    pub power_on_hours: Option<u64>,
    pub reallocated_sectors: Option<u64>,
    pub pending_sectors: Option<u64>,
    pub uncorrectable_sectors: Option<u64>,
    /// NVMe: wear estimate, 0-100 (can exceed 100).
    pub percentage_used: Option<u64>,
    pub media_errors: Option<u64>,
    pub verdict: Verdict,
    pub notes: Vec<String>,
}

/// Where is smartctl? `None` when it is not installed.
pub fn find_smartctl() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("KITBAG_SMARTCTL") {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    let name = if cfg!(windows) { "smartctl.exe" } else { "smartctl" };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(name));
            candidates.push(dir.join("tools").join(name));
        }
    }
    #[cfg(windows)]
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(pf) = std::env::var(var) {
            candidates.push(PathBuf::from(pf).join("smartmontools").join("bin").join(name));
        }
    }
    if let Some(found) = candidates.into_iter().find(|c| c.is_file()) {
        return Some(found);
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let c = dir.join(name);
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

fn attr_raw(v: &Value, id: u64) -> Option<u64> {
    v["ata_smart_attributes"]["table"]
        .as_array()?
        .iter()
        .find(|a| a["id"].as_u64() == Some(id))
        .and_then(|a| a["raw"]["value"].as_u64())
}

/// Turn one `smartctl -a -j` document into a summary with a plain-language verdict.
pub fn parse_smart_json(device: &str, json: &str) -> Option<SmartDisk> {
    let v: Value = serde_json::from_str(json).ok()?;
    let model = v["model_name"].as_str().unwrap_or("").to_string();
    if model.is_empty() && v["smart_status"].is_null() {
        return None; // smartctl could not talk to this device
    }
    let nvme = &v["nvme_smart_health_information_log"];
    let mut d = SmartDisk {
        device: device.to_string(),
        model,
        serial: v["serial_number"].as_str().unwrap_or("").to_string(),
        capacity_bytes: v["user_capacity"]["bytes"].as_u64(),
        passed: v["smart_status"]["passed"].as_bool(),
        temperature_c: v["temperature"]["current"].as_i64().or_else(|| nvme["temperature"].as_i64()),
        power_on_hours: v["power_on_time"]["hours"].as_u64(),
        reallocated_sectors: attr_raw(&v, 5),
        pending_sectors: attr_raw(&v, 197),
        uncorrectable_sectors: attr_raw(&v, 198),
        percentage_used: nvme["percentage_used"].as_u64(),
        media_errors: nvme["media_errors"].as_u64(),
        verdict: Verdict::Unknown,
        notes: vec![],
    };
    let mut failing = d.passed == Some(false);
    if failing {
        d.notes.push("The drive reports that it is failing its own health check. Back up now and replace it.".into());
    }
    if nvme["critical_warning"].as_u64().unwrap_or(0) != 0 {
        failing = true;
        d.notes.push("The NVMe drive has raised a critical warning.".into());
    }
    let mut warn = false;
    let mut flag = |cond: bool, d: &mut SmartDisk, msg: String| {
        if cond {
            warn = true;
            d.notes.push(msg);
        }
    };
    if let Some(n) = d.reallocated_sectors.filter(|n| *n > 0) {
        flag(true, &mut d, format!("{n} sector(s) have been remapped: the surface is wearing out."));
    }
    if let Some(n) = d.pending_sectors.filter(|n| *n > 0) {
        flag(true, &mut d, format!("{n} sector(s) are waiting to be remapped (unreadable right now)."));
    }
    if let Some(n) = d.uncorrectable_sectors.filter(|n| *n > 0) {
        flag(true, &mut d, format!("{n} uncorrectable read error(s) recorded."));
    }
    if let Some(n) = d.media_errors.filter(|n| *n > 0) {
        flag(true, &mut d, format!("{n} media/data-integrity error(s) recorded."));
    }
    if let Some(n) = d.percentage_used.filter(|n| *n >= 90) {
        flag(true, &mut d, format!("{n}% of the rated write endurance is used."));
    }
    if let Some(t) = d.temperature_c.filter(|t| *t >= 60) {
        flag(true, &mut d, format!("Running hot at {t} C."));
    }
    d.verdict = if failing {
        Verdict::Failing
    } else if warn {
        Verdict::Warning
    } else if d.passed == Some(true) {
        Verdict::Good
    } else {
        Verdict::Unknown
    };
    if d.verdict == Verdict::Good {
        d.notes.push("No problems reported.".into());
    }
    Some(d)
}

/// Scan for drives and read each one's health. Windows usually needs "Run as administrator".
pub fn read_all() -> Result<Vec<SmartDisk>, String> {
    let exe = find_smartctl().ok_or_else(|| {
        "smartctl was not found. Install smartmontools (smartmontools.org) or place smartctl.exe next to kitbag.".to_string()
    })?;
    let exe = exe.to_string_lossy().into_owned();
    let scan = run_capture(&exe, &["--scan", "-j"])?;
    let scan: Value = serde_json::from_str(&scan).map_err(|_| "smartctl --scan gave unexpected output".to_string())?;
    let devices = scan["devices"].as_array().cloned().unwrap_or_default();
    if devices.is_empty() {
        return Err("smartctl found no drives. On Windows, run kitbag as administrator.".into());
    }
    let mut out = Vec::new();
    for dev in devices {
        let name = dev["name"].as_str().unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let mut args: Vec<&str> = vec!["-a", "-j"];
        let ty = dev["type"].as_str().unwrap_or("").to_string();
        if !ty.is_empty() {
            args.push("-d");
            args.push(&ty);
        }
        args.push(&name);
        if let Some(d) = run_capture(&exe, &args).ok().and_then(|j| parse_smart_json(&name, &j)) {
            out.push(d);
        }
    }
    if out.is_empty() {
        return Err("No drive answered. On Windows, run kitbag as administrator.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HDD_BAD: &str = r#"{"model_name":"WDC WD10","serial_number":"X1","user_capacity":{"bytes":1000204886016},
      "smart_status":{"passed":true},"temperature":{"current":41},"power_on_time":{"hours":31000},
      "ata_smart_attributes":{"table":[{"id":5,"raw":{"value":12}},{"id":197,"raw":{"value":3}},{"id":198,"raw":{"value":0}}]}}"#;
    const NVME_OK: &str = r#"{"model_name":"Samsung 980","serial_number":"S9","smart_status":{"passed":true},
      "nvme_smart_health_information_log":{"critical_warning":0,"temperature":38,"percentage_used":4,"media_errors":0}}"#;
    const FAILED: &str = r#"{"model_name":"Old","smart_status":{"passed":false}}"#;

    #[test]
    fn remapped_sectors_warn() {
        let d = parse_smart_json("/dev/sda", HDD_BAD).unwrap();
        assert_eq!(d.verdict, Verdict::Warning);
        assert_eq!(d.reallocated_sectors, Some(12));
        assert_eq!(d.pending_sectors, Some(3));
        assert_eq!(d.power_on_hours, Some(31000));
        assert!(d.notes.iter().any(|n| n.contains("remapped")));
    }

    #[test]
    fn healthy_nvme_is_good() {
        let d = parse_smart_json("/dev/nvme0", NVME_OK).unwrap();
        assert_eq!(d.verdict, Verdict::Good);
        assert_eq!(d.temperature_c, Some(38));
        assert_eq!(d.percentage_used, Some(4));
    }

    #[test]
    fn failed_self_check_is_failing() {
        assert_eq!(parse_smart_json("x", FAILED).unwrap().verdict, Verdict::Failing);
    }

    #[test]
    fn garbage_is_none() {
        assert!(parse_smart_json("x", "not json").is_none());
        assert!(parse_smart_json("x", "{}").is_none());
    }

    #[test]
    fn end_to_end_with_a_stand_in_smartctl() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir = tempfile::tempdir().unwrap();
            let script = dir.path().join("smartctl");
            let body = format!(
                "#!/bin/sh\nif [ \"$1\" = \"--scan\" ]; then echo '{{\"devices\":[{{\"name\":\"/dev/sda\",\"type\":\"sat\"}}]}}'; else cat <<'EOF'\n{NVME_OK}\nEOF\nfi\n"
            );
            std::fs::write(&script, body).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::env::set_var("KITBAG_SMARTCTL", &script);
            let r = read_all().unwrap();
            std::env::remove_var("KITBAG_SMARTCTL");
            assert_eq!(r.len(), 1);
            assert_eq!(r[0].model, "Samsung 980");
        }
    }
}
