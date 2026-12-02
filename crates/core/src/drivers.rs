//! Driver check: unsigned drivers, old drivers in the classes that matter, recently changed
//! drivers, and devices Windows flags with an error.

use crate::diag::{Finding, Severity, Table, ToolReport};
use crate::disk::Progress;
use crate::platform::{json_items, jstr};
use crate::winupdate::day_number;

#[derive(Debug, Clone, PartialEq)]
pub struct Driver {
    pub device: String,
    pub class: String,
    pub maker: String,
    pub version: String,
    /// "YYYY-MM-DD" or empty.
    pub date: String,
    pub signed: bool,
}

impl Driver {
    /// Drivers that ship with Windows keep their original, old date on purpose.
    pub fn is_inbox(&self) -> bool {
        let m = self.maker.to_lowercase();
        m.starts_with("microsoft") || m.contains("(standard ")
    }
}

pub fn parse(json: &str) -> Result<Vec<Driver>, String> {
    Ok(json_items(json)?
        .iter()
        .map(|d| Driver {
            device: jstr(d, "Device"),
            class: jstr(d, "Class").to_uppercase(),
            maker: jstr(d, "Maker"),
            version: jstr(d, "Version"),
            date: jstr(d, "Date").chars().take(10).collect(),
            signed: d.get("Signed").and_then(|x| x.as_bool()).unwrap_or(true),
        })
        .filter(|d| !d.device.is_empty())
        .collect())
}

const IMPORTANT: &[&str] = &["DISPLAY", "NET", "BLUETOOTH", "HDC", "SCSIADAPTER", "MEDIA"];

fn age_days(d: &Driver, today: &str) -> Option<i64> {
    Some(day_number(today)? - day_number(&d.date)?)
}

fn names(list: &[&Driver], max: usize) -> String {
    let mut n: Vec<String> = list.iter().take(max).map(|d| d.device.clone()).collect();
    if list.len() > max {
        n.push(format!("and {} more", list.len() - max));
    }
    n.join(", ")
}

pub fn judge(drivers: &[Driver], today: &str) -> Vec<Finding> {
    let mut v = Vec::new();

    let unsigned: Vec<&Driver> = drivers.iter().filter(|d| !d.signed).collect();
    if !unsigned.is_empty() {
        v.push(
            Finding::warn("Unsigned drivers", format!("{} driver(s) are not digitally signed: {}.", unsigned.len(), names(&unsigned, 6)))
                .advice("Unsigned drivers can cause crashes and are a way for malware to load. Replace them with the maker's signed version.")
                .guide("blue-screen"),
        );
    }

    let old: Vec<&Driver> = drivers.iter().filter(|d| !d.is_inbox() && IMPORTANT.contains(&d.class.as_str()) && age_days(d, today).map(|a| a > 4 * 365).unwrap_or(false)).collect();
    if !old.is_empty() {
        v.push(
            Finding::warn("Old drivers for important devices", format!("{} graphics, network, storage or sound driver(s) are over 4 years old: {}.", old.len(), names(&old, 6)))
                .advice("Check the PC or card maker's support page for newer drivers. Old graphics and network drivers are common causes of crashes and dropouts. If the PC works well, an old driver is not by itself a fault.")
                .page("SysDevices"),
        );
    }

    let mut recent: Vec<&Driver> = drivers.iter().filter(|d| !d.is_inbox() && age_days(d, today).map(|a| (0..=14).contains(&a)).unwrap_or(false)).collect();
    recent.sort_by(|a, b| b.date.cmp(&a.date));
    if !recent.is_empty() {
        v.push(Finding::info("Drivers dated in the last two weeks", format!("{}.", names(&recent, 6))).advice("If a problem started recently, a new driver is a prime suspect: roll it back in Device Manager and see if the problem stops."));
    }

    if unsigned.is_empty() && old.is_empty() {
        v.push(Finding::ok("Driver age and signing", "No unsigned drivers, and no old graphics, network or storage drivers."));
    }
    v
}

pub(crate) const SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
@(Get-CimInstance Win32_PnPSignedDriver|Where-Object{$_.DeviceName}|ForEach-Object{[pscustomobject]@{Device=[string]$_.DeviceName;Class=[string]$_.DeviceClass;Maker=[string]$_.Manufacturer;Version=[string]$_.DriverVersion;Date=$(if($_.DriverDate){$_.DriverDate.ToString('yyyy-MM-dd')}else{''});Signed=[bool]$_.IsSigned}})|ConvertTo-Json -Compress"#;

pub fn report(_p: &Progress) -> Result<ToolReport, String> {
    if !cfg!(windows) {
        return crate::diag::windows_only();
    }
    let drivers = parse(&crate::diag::ps_timeout(SCRIPT, 60)?)?;
    let today = crate::timefmt::today_iso();
    let mut r = ToolReport::new("Driver check");
    r.findings = judge(&drivers, &today);

    // Devices Windows flags with an error.
    match crate::devices::scan() {
        Ok(d) => {
            for p in &d.problems {
                r.findings.push(Finding::bad(format!("Device problem: {}", p.name), format!("{} (error code {}): {}", p.class, p.code, p.explanation)).advice("Install the maker's driver, or remove the device in Device Manager if it is not needed.").page("SysDevices"));
            }
            if d.problems.is_empty() {
                r.findings.push(Finding::ok("Devices", "No device reports an error."));
            }
        }
        Err(e) => r.findings.push(Finding::unknown("Devices with errors", e)),
    }

    let mut third: Vec<&Driver> = drivers.iter().filter(|d| !d.is_inbox() && !d.date.is_empty()).collect();
    third.sort_by(|a, b| a.date.cmp(&b.date));
    let mut t = Table::new("Oldest drivers (not made by Microsoft)", &["Device", "Maker", "Version", "Date", "Signed"]);
    t.rows = third.iter().take(20).map(|d| vec![d.device.clone(), d.maker.clone(), d.version.clone(), d.date.clone(), if d.signed { "yes".into() } else { "NO".into() }]).collect();
    r.tables.push(t);
    r.notes.push("Driver dates show when the maker built the driver, not when it was installed. Drivers that come with Windows are left out of the age checks.".into());
    let _ = Severity::Ok;
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(device: &str, class: &str, maker: &str, date: &str, signed: bool) -> Driver {
        Driver { device: device.into(), class: class.into(), maker: maker.into(), version: "1".into(), date: date.into(), signed }
    }

    #[test]
    fn flags_unsigned_and_old_but_not_inbox() {
        let list = vec![
            d("Old Wi-Fi", "NET", "Acme", "2016-01-01", true),
            d("Fresh GPU", "DISPLAY", "Nvidia", "2026-11-25", true),
            d("Shady", "USB", "Unknown", "2024-01-01", false),
            d("Generic", "NET", "Microsoft", "2006-06-21", true),
            d("Old mouse", "MOUSE", "Acme", "2010-01-01", true),
        ];
        let v = judge(&list, "2026-12-02");
        let old = v.iter().find(|f| f.title.starts_with("Old drivers")).unwrap();
        assert!(old.detail.contains("Old Wi-Fi"));
        assert!(!old.detail.contains("Generic"), "inbox drivers are exempt");
        assert!(!old.detail.contains("Old mouse"), "only important classes count");
        assert!(v.iter().any(|f| f.title == "Unsigned drivers" && f.detail.contains("Shady")));
        assert!(v.iter().any(|f| f.title.starts_with("Drivers dated in the last") && f.detail.contains("Fresh GPU")));
        assert!(!v.iter().any(|f| f.severity == Severity::Ok));
    }

    #[test]
    fn clean_machine() {
        let v = judge(&[d("GPU", "DISPLAY", "Nvidia", "2025-10-01", true)], "2026-12-02");
        assert!(v.iter().any(|f| f.severity == Severity::Ok));
    }

    #[test]
    fn missing_dates_do_not_crash() {
        let v = judge(&[d("X", "NET", "Acme", "", true)], "2026-12-02");
        assert!(v.iter().any(|f| f.severity == Severity::Ok));
    }

    #[test]
    fn parses_single_and_empty() {
        let one = parse(r#"{"Device":"A","Class":"net","Maker":"M","Version":"1.0","Date":"2020-01-02","Signed":false}"#).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].class, "NET");
        assert!(!one[0].signed);
        assert!(parse("").unwrap().is_empty());
        assert!(parse("x").is_err());
    }

    #[test]
    fn long_lists_are_shortened() {
        let list: Vec<Driver> = (0..9).map(|i| d(&format!("dev{i}"), "NET", "Acme", "2010-01-01", true)).collect();
        let v = judge(&list, "2026-12-02");
        assert!(v.iter().any(|f| f.detail.contains("and 3 more")));
    }
}
