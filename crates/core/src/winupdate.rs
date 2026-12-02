//! Windows Update troubleshooter: service state, pending restarts, update policy and failed
//! updates with their error codes explained.
//!
//! Failures are read from the Windows Update client log by event id and property, so the
//! result does not depend on the Windows language.

use crate::diag::{Finding, Severity, Table, ToolReport};
use crate::disk::Progress;
use crate::platform::{json_items, jstr};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Service {
    pub name: String,
    pub running: bool,
    /// "Automatic", "Manual", "Disabled"
    pub start: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub services: Vec<Service>,
    pub pending_reboot: bool,
    pub wsus_server: Option<String>,
    pub use_wsus: bool,
    pub no_auto_update: bool,
    pub access_disabled: bool,
    /// (time, error code as shown by Windows, update title)
    pub failures: Vec<(String, String, String)>,
    /// Date of the last successful installation, "YYYY-MM-DD".
    pub last_success: Option<String>,
    pub free_gb: Option<f32>,
    /// Today as "YYYY-MM-DD" (passed in so tests are deterministic).
    pub today: String,
}

/// Error codes people actually meet, with the cause and what to try.
pub const ERRORS: &[(u32, &str, &str)] = &[
    (0x80070002, "a file is missing", "Reset the update components (One-click fixes), then run DISM and sfc."),
    (0x80070003, "a path was not found", "Reset the update components (One-click fixes), then run DISM and sfc."),
    (0x80070005, "access denied", "Security software or permissions block the update. Pause third-party antivirus, then retry; run sfc /scannow."),
    (0x8007000E, "out of memory or space", "Free disk space and restart, then retry."),
    (0x80070070, "not enough disk space", "Free space on the Windows drive (Cleanup assistant) and retry."),
    (0x80070422, "the Windows Update service is disabled", "Set the Windows Update service to Manual or Automatic and start it."),
    (0x80070643, "the installer failed", "Often a damaged .NET or Windows Installer. Restart, retry, and repair .NET from Settings if it repeats."),
    (0x80070BC2, "a restart is needed first", "Restart the PC, then check for updates again."),
    (0x80070BC9, "a restart is needed first", "Restart the PC, then check for updates again."),
    (0x800705B4, "a timeout", "Retry later. If it repeats, reset the update components."),
    (0x80072EE2, "the update server could not be reached", "Check the internet connection, proxy and DNS (Connection test)."),
    (0x80072EE7, "the update server name could not be resolved", "DNS problem: run the Connection test and check the DNS servers."),
    (0x80072EFD, "no connection to the update server", "Check the internet connection, proxy and firewall (Connection test)."),
    (0x80073712, "the component store is damaged", "Run DISM /RestoreHealth then sfc /scannow (One-click fixes), then retry."),
    (0x800F081F, "the source files were not found", "Run DISM /RestoreHealth with internet access, then retry."),
    (0x800F0922, "the update could not finish", "Often too little space in the system partition, or a VPN. Disconnect the VPN, free space, retry."),
    (0x80240034, "the update failed to download", "Reset the update components (One-click fixes) and retry."),
    (0x8024001E, "the service was shutting down", "Restart and retry."),
    (0x8024401C, "the update server timed out", "Check the internet connection, proxy and, on a company PC, the update server (WSUS)."),
    (0x8024402C, "the update server name could not be resolved", "Check DNS, proxy and, on a company PC, the update server (WSUS)."),
    (0x80246007, "the download has not started", "Make sure the Background Intelligent Transfer Service is running, then reset the update components."),
];

/// "0x80070002", "80070002" or a negative decimal -> the 32-bit code.
pub fn parse_hresult(s: &str) -> Option<u32> {
    let t = s.trim();
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u32::from_str_radix(h, 16).ok();
    }
    // Exactly eight hex digits without a prefix is how some tools print an HRESULT.
    if t.len() == 8 && t.chars().all(|c| c.is_ascii_hexdigit()) {
        return u32::from_str_radix(t, 16).ok();
    }
    t.parse::<i64>().ok().map(|n| n as u32)
}

pub fn explain(code: u32) -> Option<(&'static str, &'static str)> {
    ERRORS.iter().find(|(c, _, _)| *c == code).map(|(_, w, a)| (*w, *a))
}

/// Days from a fixed epoch for a "YYYY-MM-DD" date (proleptic Gregorian).
pub fn day_number(date: &str) -> Option<i64> {
    let mut it = date.get(..10)?.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe)
}

pub fn parse(json: &str) -> Result<Facts, String> {
    let t = json.trim().trim_start_matches('\u{feff}');
    if t.is_empty() {
        return Ok(Facts::default());
    }
    let v: Value = serde_json::from_str(t).map_err(|e| format!("could not read the result: {e}"))?;
    let items = |k: &str| json_items(&v.get(k).map(|x| x.to_string()).unwrap_or_default()).unwrap_or_default();
    let mut f = Facts::default();
    for s in items("Services") {
        f.services.push(Service { name: jstr(&s, "Name"), running: jstr(&s, "Status").eq_ignore_ascii_case("Running"), start: jstr(&s, "Start") });
    }
    f.pending_reboot = v.get("Pending").and_then(|x| x.as_bool()).unwrap_or(false);
    if let Some(p) = v.get("Policy") {
        let s = jstr(p, "WUServer");
        f.wsus_server = (!s.is_empty()).then_some(s);
        let flag = |k: &str| p.get(k).and_then(|x| x.as_u64()).unwrap_or(0) == 1;
        f.use_wsus = flag("UseWUServer");
        f.no_auto_update = flag("NoAutoUpdate");
        f.access_disabled = flag("Disabled");
    }
    for x in items("Failures") {
        f.failures.push((jstr(&x, "Time").replace('T', " "), jstr(&x, "Code"), jstr(&x, "Title")));
    }
    let ok = jstr(&v, "LastOk");
    f.last_success = (!ok.is_empty()).then(|| ok.get(..10).unwrap_or(&ok).to_string());
    Ok(f)
}

pub fn judge(f: &Facts) -> Vec<Finding> {
    let mut v = Vec::new();

    for (name, label, must_run) in [("wuauserv", "Windows Update", false), ("bits", "Background Intelligent Transfer", false), ("cryptsvc", "Cryptographic Services", true), ("UsoSvc", "Update Orchestrator", false), ("TrustedInstaller", "Windows Modules Installer", false)] {
        match f.services.iter().find(|s| s.name.eq_ignore_ascii_case(name)) {
            None => v.push(Finding::unknown(format!("{label} service"), "could not be read")),
            Some(s) if s.start.eq_ignore_ascii_case("Disabled") => v.push(
                Finding::bad(format!("{label} service is disabled"), format!("The {name} service is set to Disabled, so updates cannot work."))
                    .advice(format!("Set the {label} service to Manual (or Automatic) in Services, then retry. Check whether a tweaking tool or policy disabled it.")),
            ),
            Some(s) if must_run && !s.running => v.push(Finding::warn(format!("{label} service is not running"), format!("{name} should always run.")).advice("Start the service, or restart the PC.")),
            Some(_) => {}
        }
    }

    if f.pending_reboot {
        v.push(Finding::warn("A restart is waiting", "Windows has changes that need a restart. Updates often fail or hang until this is done.").advice("Restart the PC, then check for updates again."));
    }

    if f.access_disabled {
        v.push(Finding::warn("Update access is blocked by policy", "A policy stops users from using Windows Update.").advice("This is set by an administrator; do not work around it. Ask the IT department."));
    }
    if f.no_auto_update {
        v.push(Finding::info("Automatic updates are off", "A policy turns off automatic updating on this PC."));
    }
    if f.use_wsus {
        v.push(Finding::info("Updates come from the company update server", format!("{}. Errors starting 0x8024401 or 0x8024402 can mean the PC cannot reach it.", f.wsus_server.as_deref().unwrap_or("an internal server"))));
    }

    // Failures grouped by code.
    let mut by_code: BTreeMap<String, Vec<&(String, String, String)>> = BTreeMap::new();
    for x in &f.failures {
        let key = parse_hresult(&x.1).map(|c| format!("0x{c:08X}")).unwrap_or_else(|| x.1.clone());
        by_code.entry(key).or_default().push(x);
    }
    for (code, list) in &by_code {
        let known = parse_hresult(code).and_then(explain);
        let last = list.iter().map(|x| x.0.as_str()).max().unwrap_or("");
        let title = list.first().map(|x| x.2.as_str()).unwrap_or("");
        let what = known.map(|(w, _)| format!(" ({w})")).unwrap_or_default();
        let detail = format!("{code}{what}: {} failure(s), last on {last}. Example: {title}", list.len());
        let mut fnd = Finding::new(if list.len() >= 2 { Severity::Bad } else { Severity::Warn }, format!("Update failed with {code}"), detail).page("FixIt").guide("update-fails");
        fnd = fnd.advice(known.map(|(_, a)| a).unwrap_or("Search the error code on Microsoft's site. Resetting the update components (One-click fixes) fixes many unknown errors."));
        v.push(fnd);
    }

    match (&f.last_success, day_number(&f.today)) {
        (Some(d), Some(today)) => {
            if let Some(n) = day_number(d).map(|x| today - x) {
                if n > 60 {
                    v.push(Finding::warn("No update installed for a long time", format!("The last successful update was on {d} ({n} days ago).")).advice("Check for updates, and look at the failures above."));
                } else {
                    v.push(Finding::ok("Last successful update", format!("{d} ({n} days ago).")));
                }
            }
        }
        (None, _) => v.push(Finding::unknown("Last successful update", "no installation is recorded in the update log (it may have been cleared)")),
        _ => {}
    }

    if let Some(gb) = f.free_gb {
        if gb < 10.0 {
            v.push(Finding::warn("Little free space for updates", format!("{gb:.1} GB free on the Windows drive. Large updates need about 10 GB.")).advice("Free space with the Cleanup assistant.").page("DiskCleanup"));
        }
    }
    v
}

const SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
$svc=@('wuauserv','bits','cryptsvc','UsoSvc','TrustedInstaller')|ForEach-Object{$s=Get-Service $_;if($s){[pscustomobject]@{Name=$s.Name;Status=[string]$s.Status;Start=[string]$s.StartType}}}
$pend=(Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending') -or (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired')
$wu=Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate'
$au=Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU'
$pol=[pscustomobject]@{WUServer=[string]$wu.WUServer;UseWUServer=[uint64]$au.UseWUServer;NoAutoUpdate=[uint64]$au.NoAutoUpdate;Disabled=[uint64]$wu.DisableWindowsUpdateAccess}
$st=(Get-Date).AddDays(-45)
$fail=@(Get-WinEvent -FilterHashtable @{LogName='Microsoft-Windows-WindowsUpdateClient/Operational';Id=20,31;StartTime=$st} -MaxEvents 40|ForEach-Object{[pscustomobject]@{Time=$_.TimeCreated.ToString('s');Code=[string]$_.Properties[0].Value;Title=[string]$_.Properties[1].Value}})
$ok=@(Get-WinEvent -FilterHashtable @{LogName='Microsoft-Windows-WindowsUpdateClient/Operational';Id=19} -MaxEvents 1)
$okt='';if($ok.Count -gt 0){$okt=$ok[0].TimeCreated.ToString('s')}
[pscustomobject]@{Services=@($svc);Pending=[bool]$pend;Policy=$pol;Failures=@($fail);LastOk=$okt}|ConvertTo-Json -Compress -Depth 4"#;

pub fn report(_p: &Progress) -> Result<ToolReport, String> {
    if !cfg!(windows) {
        return crate::diag::windows_only();
    }
    let mut f = parse(&crate::diag::ps_timeout(SCRIPT, 60)?)?;
    f.today = crate::timefmt::today_iso();
    let sysdrive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    f.free_gb = crate::system::summary().disks.iter().find(|d| d.mount.trim_end_matches(['\\', '/']).eq_ignore_ascii_case(&sysdrive)).map(|d| d.free_bytes as f32 / 1_073_741_824.0);
    let mut r = ToolReport::new("Windows Update troubleshooter");
    r.findings = judge(&f);
    let mut t = Table::new("Update services", &["Service", "State", "Start type"]);
    t.rows = f.services.iter().map(|s| vec![s.name.clone(), if s.running { "running".into() } else { "stopped".into() }, s.start.clone()]).collect();
    r.tables.push(t);
    if !f.failures.is_empty() {
        let mut t = Table::new("Recent failures", &["Date", "Error", "Update"]);
        t.rows = f.failures.iter().map(|(d, c, u)| vec![d.clone(), c.clone(), u.clone()]).collect();
        r.tables.push(t);
    }
    r.notes.push("Stopped is normal for the Windows Update and Windows Modules Installer services: Windows starts them when needed. The fix for most unexplained failures is \"Reset Windows Update components\" on the One-click fixes page.".into());
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hresults_in_every_shape() {
        assert_eq!(parse_hresult("0x80070002"), Some(0x80070002));
        assert_eq!(parse_hresult("80073712"), Some(0x80073712));
        assert_eq!(parse_hresult("-2147024894"), Some(0x80070002));
        assert_eq!(parse_hresult("junk"), None);
        assert!(explain(0x80070002).is_some());
        assert!(explain(1).is_none());
    }

    #[test]
    fn error_table_has_no_duplicates() {
        let mut c: Vec<u32> = ERRORS.iter().map(|e| e.0).collect();
        c.sort();
        let n = c.len();
        c.dedup();
        assert_eq!(c.len(), n);
    }

    #[test]
    fn day_arithmetic() {
        assert_eq!(day_number("2026-12-02").unwrap() - day_number("2026-11-02").unwrap(), 30);
        assert_eq!(day_number("2027-01-01").unwrap() - day_number("2026-12-31").unwrap(), 1);
        assert_eq!(day_number("2028-03-01").unwrap() - day_number("2028-02-28").unwrap(), 2); // leap year
        assert_eq!(day_number("bad"), None);
    }

    const SAMPLE: &str = r#"{"Services":[{"Name":"wuauserv","Status":"Stopped","Start":"Manual"},{"Name":"bits","Status":"Stopped","Start":"Disabled"},{"Name":"cryptsvc","Status":"Running","Start":"Automatic"},{"Name":"UsoSvc","Status":"Running","Start":"Automatic"},{"Name":"TrustedInstaller","Status":"Stopped","Start":"Manual"}],
      "Pending":true,"Policy":{"WUServer":"http://wsus.corp","UseWUServer":1,"NoAutoUpdate":0,"Disabled":0},
      "Failures":[{"Time":"2026-11-20T09:00:00","Code":"0x80073712","Title":"2026-11 Cumulative Update"},{"Time":"2026-11-25T09:00:00","Code":"-2146889710","Title":"2026-11 Cumulative Update"},{"Time":"2026-11-26T09:00:00","Code":"0x80070002","Title":"Other"}],
      "LastOk":"2026-09-01T10:00:00"}"#;

    #[test]
    fn flags_disabled_service_failures_and_age() {
        let mut f = parse(SAMPLE).unwrap();
        f.today = "2026-12-02".into();
        let v = judge(&f);
        assert!(v.iter().any(|x| x.title.contains("Background Intelligent Transfer") && x.severity == Severity::Bad));
        assert!(!v.iter().any(|x| x.title.contains("Windows Update service")), "stopped-on-demand is normal");
        assert!(v.iter().any(|x| x.title == "A restart is waiting"));
        assert!(v.iter().any(|x| x.title == "Update failed with 0x80073712" && x.advice.as_deref().unwrap().contains("DISM")));
        assert!(v.iter().any(|x| x.title == "Update failed with 0x80070002" && x.severity == Severity::Warn));
        assert!(v.iter().any(|x| x.title == "No update installed for a long time"));
        assert!(v.iter().any(|x| x.title.starts_with("Updates come from")));
    }

    #[test]
    fn repeated_code_across_formats_is_grouped() {
        // 0x80073712 shown once as hex and once as the negative decimal of the same number.
        let f = Facts { failures: vec![("a".into(), "0x80073712".into(), "u".into()), ("b".into(), "-2147010798".into(), "u".into())], today: "2026-12-02".into(), ..Default::default() };
        let v = judge(&f);
        let g = v.iter().find(|x| x.title == "Update failed with 0x80073712").unwrap();
        assert_eq!(g.severity, Severity::Bad);
    }

    #[test]
    fn healthy_system() {
        let mut f = parse(r#"{"Services":[{"Name":"cryptsvc","Status":"Running","Start":"Automatic"}],"Pending":false,"Policy":{},"Failures":[],"LastOk":"2026-11-28T10:00:00"}"#).unwrap();
        f.today = "2026-12-02".into();
        let v = judge(&f);
        assert!(v.iter().all(|x| x.severity >= Severity::Unknown), "{v:?}");
        assert!(v.iter().any(|x| x.title == "Last successful update" && x.severity == Severity::Ok));
    }

    #[test]
    fn missing_history_is_unknown() {
        let mut f = parse(r#"{"Services":[],"Pending":false,"Policy":{},"Failures":[],"LastOk":""}"#).unwrap();
        f.today = "2026-12-02".into();
        assert!(judge(&f).iter().any(|x| x.title == "Last successful update" && x.severity == Severity::Unknown));
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(parse("nope").is_err());
        assert_eq!(parse("").unwrap(), Facts::default());
    }
}
