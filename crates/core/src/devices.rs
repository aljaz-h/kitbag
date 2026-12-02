//! Devices that Windows reports a problem with (the yellow "!" in Device Manager),
//! plus the oldest installed drivers.

use crate::platform::{json_items, jstr, powershell};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct ProblemDevice {
    pub name: String,
    pub class: String,
    pub code: u32,
    pub explanation: String,
    pub device_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OldDriver {
    pub device: String,
    pub version: String,
    pub date: String,
    pub maker: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DevicesReport {
    pub problems: Vec<ProblemDevice>,
    pub oldest_drivers: Vec<OldDriver>,
}

const SCRIPT: &str = r#"$p=@(Get-CimInstance Win32_PnPEntity -ErrorAction SilentlyContinue|Where-Object{$_.ConfigManagerErrorCode -ne 0}|ForEach-Object{[pscustomobject]@{Name=$_.Name;Class=$_.PNPClass;Code=[int]$_.ConfigManagerErrorCode;Id=$_.DeviceID}})
$d=@(Get-CimInstance Win32_PnPSignedDriver -ErrorAction SilentlyContinue|Where-Object{$_.DriverDate -and $_.DeviceName}|Sort-Object DriverDate|Select-Object -First 15|ForEach-Object{[pscustomobject]@{Device=$_.DeviceName;Version=$_.DriverVersion;Date=$_.DriverDate.ToString('yyyy-MM-dd');Maker=$_.Manufacturer}})
[pscustomobject]@{Problems=$p;Drivers=$d}|ConvertTo-Json -Depth 4 -Compress"#;

/// Device Manager error codes in plain language.
pub fn explain_code(code: u32) -> &'static str {
    match code {
        1 => "The device is not configured correctly. Reinstall its driver.",
        3 => "The driver may be corrupted, or the PC is low on memory.",
        10 => "The device cannot start. The driver may be missing, damaged or incompatible.",
        12 => "The device cannot find free resources. Another device may conflict with it.",
        14 => "The device will not work until the PC is restarted.",
        18 => "Reinstall the driver for this device.",
        19 => "Windows cannot read the device's settings (registry damaged).",
        21 => "Windows is removing this device.",
        22 => "The device is disabled. Enable it in Device Manager if it should work.",
        24 => "The device is missing, not working properly, or has no drivers installed.",
        28 => "No driver is installed for this device. Install one from the PC or device maker.",
        29 => "The device is turned off in the firmware (BIOS/UEFI).",
        31 => "The device is not working properly: Windows cannot load the driver it needs.",
        32 => "The driver for this device is disabled.",
        33 => "Windows cannot determine which resources the device needs.",
        34 => "The device needs manual configuration.",
        35 => "The PC's firmware does not provide enough information to set this device up.",
        36 => "The device is asking for an interrupt that is already in use.",
        37 => "Windows cannot initialise the driver.",
        38 => "Windows cannot load the driver because a previous instance is still in memory. Restart.",
        39 => "The driver is corrupted or missing.",
        40 => "The device's registry information is missing or wrong.",
        41 => "The driver loaded but Windows cannot find the device (loose or failed hardware).",
        42 => "A duplicate device already exists on the system.",
        43 => "Windows stopped this device because it reported problems. Often failing hardware or a bad driver.",
        44 => "An application or service shut this device down.",
        45 => "The device is not connected right now.",
        47 => "The device was prepared for safe removal and has not been re-plugged.",
        48 => "The driver is blocked from starting because it is known to have problems.",
        49 => "The registry is too large, so new devices cannot be added.",
        52 => "Windows cannot verify the driver's digital signature.",
        _ => "Windows reports a problem with this device. Check its driver.",
    }
}

fn list_of(v: &Value, k: &str) -> Vec<Value> {
    match v.get(k) {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Null) | None => vec![],
        Some(o) => vec![o.clone()],
    }
}

pub fn parse_devices(json: &str) -> Result<DevicesReport, String> {
    let items = json_items(json)?;
    let v = items.first().ok_or("no device data")?;
    let problems = list_of(v, "Problems")
        .iter()
        .map(|p| {
            let code = p["Code"].as_u64().unwrap_or(0) as u32;
            let id = jstr(p, "Id");
            let mut name = jstr(p, "Name");
            if name.trim().is_empty() {
                name = if id.is_empty() { "Unnamed device".into() } else { format!("Unnamed device ({id})") };
            }
            let mut class = jstr(p, "Class");
            if class.is_empty() {
                class = "unknown type".into();
            }
            ProblemDevice { name, class, code, explanation: explain_code(code).into(), device_id: id }
        })
        .collect();
    let oldest_drivers = list_of(v, "Drivers")
        .iter()
        .map(|d| OldDriver { device: jstr(d, "Device"), version: jstr(d, "Version"), date: jstr(d, "Date"), maker: jstr(d, "Maker") })
        .collect();
    Ok(DevicesReport { problems, oldest_drivers })
}

pub fn scan() -> Result<DevicesReport, String> {
    parse_devices(&powershell(SCRIPT)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_problems_and_drivers() {
        let j = r#"{"Problems":{"Name":"Unknown device","Class":"Unknown","Code":28,"Id":"USB\\VID_1"},
          "Drivers":[{"Device":"Old NIC","Version":"1.0","Date":"2012-03-04","Maker":"Acme"}]}"#;
        let r = parse_devices(j).unwrap();
        assert_eq!(r.problems.len(), 1);
        assert_eq!(r.problems[0].code, 28);
        assert!(r.problems[0].explanation.contains("No driver"));
        assert_eq!(r.oldest_drivers[0].date, "2012-03-04");
    }

    #[test]
    fn unnamed_device_and_empty_object_fields() {
        let r = parse_devices(r#"{"Problems":[{"Name":{},"Class":{},"Code":28,"Id":"ROOT\\X"}],"Drivers":[]}"#).unwrap();
        assert!(r.problems[0].name.starts_with("Unnamed device"));
        assert_eq!(r.problems[0].class, "unknown type");
    }

    #[test]
    fn no_problems_is_empty_not_error() {
        let r = parse_devices(r#"{"Problems":[],"Drivers":[]}"#).unwrap();
        assert!(r.problems.is_empty());
    }

    #[test]
    fn unknown_codes_still_explain() {
        assert!(explain_code(999).contains("problem"));
    }
}
