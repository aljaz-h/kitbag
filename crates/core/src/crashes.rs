//! Blue screens, unexpected shutdowns and crashing programs.
//!
//! Reads event IDs and their properties, never the translated message text, so it works on
//! any Windows language. It does not open the dump files: the exact faulty driver needs a
//! debugger. It lists the dumps, explains the stop code and says what to try.

use crate::diag::{Finding, Severity, Table, ToolReport};
use crate::disk::Progress;
use crate::platform::json_items;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parsed {
    /// (time, stop code like "0xD1", dump file)
    pub bugchecks: Vec<(String, String, String)>,
    /// Kernel-Power 41: (time, bugcheck code in the event; 0 = lost power or froze)
    pub power: Vec<(String, u64)>,
    /// Event 6008: the previous shutdown was unexpected.
    pub unexpected: Vec<String>,
    /// (time, program, faulting module, exception code)
    pub apps: Vec<(String, String, String, String)>,
    /// (file, bytes, time)
    pub dumps: Vec<(String, u64, String)>,
    pub dumps_error: Option<String>,
}

/// Stop code, its name and a plain explanation. Codes are compared as numbers.
pub const STOP_CODES: &[(u64, &str, &str)] = &[
    (0x0A, "IRQL_NOT_LESS_OR_EQUAL", "A driver or faulty memory touched memory it should not. Update or roll back recently changed drivers and test the memory."),
    (0x1A, "MEMORY_MANAGEMENT", "A serious memory problem. Run the memory test (Stress test, Memory diagnostic) and reseat or replace the RAM."),
    (0x1E, "KMODE_EXCEPTION_NOT_HANDLED", "A driver crashed. Update drivers, starting with graphics, network and anything installed recently."),
    (0x24, "NTFS_FILE_SYSTEM", "The file system hit an error. Check the drive (SMART details, chkdsk) and back up."),
    (0x2E, "DATA_BUS_ERROR", "Memory or a bus reported a parity error. Test and reseat the RAM."),
    (0x3B, "SYSTEM_SERVICE_EXCEPTION", "A driver or system component failed, often graphics or antivirus. Update drivers and run sfc /scannow."),
    (0x3F, "NO_MORE_SYSTEM_PTES", "A driver is using up system memory. Update drivers, especially network and storage."),
    (0x4E, "PFN_LIST_CORRUPT", "Memory or a driver corrupted memory bookkeeping. Test the RAM and update drivers."),
    (0x50, "PAGE_FAULT_IN_NONPAGED_AREA", "Bad memory, or a driver or antivirus misbehaving. Test the RAM and update drivers."),
    (0x77, "KERNEL_STACK_INPAGE_ERROR", "Windows could not read data from the drive. Check the drive and its cable, and back up."),
    (0x7A, "KERNEL_DATA_INPAGE_ERROR", "Windows could not read data from the drive. Check the drive and its cable, and back up."),
    (0x7B, "INACCESSIBLE_BOOT_DEVICE", "Windows lost access to its drive at start-up: storage driver, SATA mode (AHCI/RAID) change, or a failing drive."),
    (0x7E, "SYSTEM_THREAD_EXCEPTION_NOT_HANDLED", "A driver crashed. Update drivers and boot in safe mode if it keeps happening."),
    (0x9F, "DRIVER_POWER_STATE_FAILURE", "A driver failed during sleep or wake. Update drivers and check power settings for USB and network adapters."),
    (0xBE, "ATTEMPTED_WRITE_TO_READONLY_MEMORY", "A driver wrote where it must not. Update or remove recent drivers."),
    (0xC2, "BAD_POOL_CALLER", "A driver misused memory. Update or remove recently installed drivers and software."),
    (0xC4, "DRIVER_VERIFIER_DETECTED_VIOLATION", "Driver Verifier caught a faulty driver. Turn Verifier off unless you are testing drivers."),
    (0xC5, "DRIVER_CORRUPTED_EXPOOL", "A driver corrupted memory. Update drivers and test the RAM."),
    (0xD1, "DRIVER_IRQL_NOT_LESS_OR_EQUAL", "A driver touched memory at the wrong time. Update drivers, mainly network, graphics and storage."),
    (0xEA, "THREAD_STUCK_IN_DEVICE_DRIVER", "The graphics driver hung. Clean-install the graphics driver and check temperatures."),
    (0xEF, "CRITICAL_PROCESS_DIED", "A vital Windows process stopped. Run sfc /scannow and DISM, check the drive, and check recent updates."),
    (0xF4, "CRITICAL_OBJECT_TERMINATION", "A vital process or the drive stopped responding. Check the drive and its cable first."),
    (0x101, "CLOCK_WATCHDOG_TIMEOUT", "A processor core stopped responding. Check temperature, BIOS and chipset updates, and overclock settings."),
    (0x109, "CRITICAL_STRUCTURE_CORRUPTION", "Kernel code or data was altered. Test the RAM and check for malware or faulty drivers."),
    (0x116, "VIDEO_TDR_FAILURE", "The graphics card stopped responding. Clean-install the graphics driver and check temperatures."),
    (0x117, "VIDEO_TDR_TIMEOUT_DETECTED", "The graphics card stopped responding. Clean-install the graphics driver and check temperatures."),
    (0x124, "WHEA_UNCORRECTABLE_ERROR", "A hardware error: processor, memory, drive or motherboard, often heat or an overclock. Run the Stress test and check temperatures."),
    (0x133, "DPC_WATCHDOG_VIOLATION", "A driver took too long, often a storage driver or SSD firmware. Update SSD firmware and storage drivers."),
    (0x139, "KERNEL_SECURITY_CHECK_FAILURE", "A driver or memory corrupted data. Update drivers and test the RAM."),
    (0x154, "UNEXPECTED_STORE_EXCEPTION", "The drive or its driver failed. Check SMART details and update the storage driver and SSD firmware."),
];

/// "0x000000d1", "0xD1" or "209" -> 0xD1.
pub fn parse_code(s: &str) -> Option<u64> {
    let t = s.trim();
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u64::from_str_radix(h, 16).ok()
    } else {
        t.parse().ok()
    }
}

pub fn describe_code(code: u64) -> Option<(&'static str, &'static str)> {
    STOP_CODES.iter().find(|(c, _, _)| *c == code).map(|(_, n, a)| (*n, *a))
}

fn tidy_time(s: &str) -> String {
    s.replace('T', " ")
}

pub fn parse(json: &str) -> Result<Parsed, String> {
    let t = json.trim().trim_start_matches('\u{feff}');
    if t.is_empty() {
        return Ok(Parsed::default());
    }
    let v: Value = serde_json::from_str(t).map_err(|e| format!("could not read the result: {e}"))?;
    let list = |k: &str| json_items(&v.get(k).map(|x| x.to_string()).unwrap_or_default()).unwrap_or_default();
    let s = |o: &Value, k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let mut p = Parsed::default();
    for b in list("Bugchecks") {
        p.bugchecks.push((tidy_time(&s(&b, "Time")), s(&b, "Code"), s(&b, "Dump")));
    }
    for b in list("Power") {
        let code = b.get("Code").and_then(|x| x.as_u64()).unwrap_or(0);
        p.power.push((tidy_time(&s(&b, "Time")), code));
    }
    for b in list("Unexpected") {
        p.unexpected.push(tidy_time(&s(&b, "Time")));
    }
    for b in list("Apps") {
        p.apps.push((tidy_time(&s(&b, "Time")), s(&b, "App"), s(&b, "Module"), s(&b, "Code")));
    }
    for b in list("Dumps") {
        p.dumps.push((s(&b, "Name"), b.get("Size").and_then(|x| x.as_u64()).unwrap_or(0), tidy_time(&s(&b, "Time"))));
    }
    let e = s(&v, "DumpsError");
    p.dumps_error = (!e.is_empty()).then_some(e);
    Ok(p)
}

pub fn judge(p: &Parsed) -> Vec<Finding> {
    let mut v = Vec::new();

    // Blue screens, grouped by stop code.
    let mut by_code: BTreeMap<u64, Vec<&str>> = BTreeMap::new();
    let mut unparsed = 0;
    for (time, code, _) in &p.bugchecks {
        match parse_code(code) {
            Some(c) => by_code.entry(c).or_default().push(time),
            None => unparsed += 1,
        }
    }
    for (code, times) in &by_code {
        let (name, advice) = describe_code(*code).unwrap_or(("unknown stop code", "Look the code up on Microsoft's bug check reference, and check recent driver or hardware changes."));
        let last = times.iter().max().copied().unwrap_or("");
        let detail = format!("0x{code:X} {name}: {} time(s), last on {last}.", times.len());
        let mut f = Finding::new(if times.len() >= 2 { Severity::Bad } else { Severity::Warn }, format!("Blue screen {name}"), detail).advice(advice).guide("blue-screen");
        if times.len() >= 2 {
            f.detail.push_str(" The same error keeps coming back, so it is a real fault, not a one-off.");
        }
        v.push(f);
    }
    if unparsed > 0 {
        v.push(Finding::warn("Blue screens with unreadable codes", format!("{unparsed} blue screen(s) had a stop code that could not be read.")).guide("blue-screen"));
    }

    // Power loss or freeze without a blue screen.
    let lost = p.power.iter().filter(|(_, c)| *c == 0).count();
    if lost > 0 {
        let last = p.power.iter().filter(|(_, c)| *c == 0).map(|(t, _)| t.as_str()).max().unwrap_or("");
        v.push(
            Finding::new(if lost >= 3 { Severity::Bad } else { Severity::Warn }, "Lost power or froze without a blue screen", format!("{lost} time(s), last on {last}."))
                .advice("The PC switched off or was reset with no error recorded. Suspects: power supply, a loose power cable or battery, overheating, or failing hardware. Run the Stress test and check temperatures; on a desktop try another power cable or socket.")
                .page("SysTemps")
                .guide("blue-screen"),
        );
    }
    let only_unexpected = p.unexpected.len().saturating_sub(lost + p.bugchecks.len());
    if only_unexpected >= 2 {
        v.push(Finding::warn("Unexpected shutdowns", format!("{} unexpected shutdown(s) were recorded.", p.unexpected.len())).advice("Check that nobody switches the PC off with the power button, and look at the dates against power cuts."));
    }

    // Crashing programs.
    let mut apps: BTreeMap<(String, String), Vec<&str>> = BTreeMap::new();
    for (time, app, module, _) in &p.apps {
        apps.entry((app.clone(), module.clone())).or_default().push(time);
    }
    let mut ranked: Vec<_> = apps.iter().collect();
    ranked.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    for ((app, module), times) in ranked.into_iter().take(5).filter(|(_, t)| t.len() >= 3) {
        let advice = module_advice(module);
        v.push(Finding::warn(format!("{app} keeps crashing"), format!("{} crashes, faulting module {module}.", times.len())).advice(advice).guide("app-crashes"));
    }

    match &p.dumps_error {
        Some(e) => v.push(Finding::unknown("Crash dump files", e.clone())),
        None if !p.dumps.is_empty() => v.push(Finding::info("Crash dump files", format!("{} dump file(s) saved. A debugger such as WinDbg or BlueScreenView can name the faulty driver in them.", p.dumps.len()))),
        None => {}
    }

    if p.bugchecks.is_empty() && lost == 0 && p.unexpected.is_empty() {
        v.push(Finding::ok("Blue screens and unexpected shutdowns", "None recorded in the last 90 days."));
    }
    v
}

/// What to try for a crashing program, from the module that faulted.
pub fn module_advice(module: &str) -> &'static str {
    let m = module.to_lowercase();
    if m.starts_with("nv") || m.starts_with("atig") || m.starts_with("amd") || m.contains("igd") || m.contains("ig9") {
        "The graphics driver is involved. Clean-install the latest graphics driver."
    } else if m == "ntdll.dll" || m == "kernelbase.dll" || m == "kernel32.dll" {
        "A system file is named, which usually means a bad add-in, damaged installation or faulty memory. Repair or reinstall the program, then run sfc /scannow."
    } else if m.ends_with(".sys") {
        "A driver is named. Update or remove it."
    } else if m.is_empty() || m == "unknown" {
        "No module was recorded. Update or repair the program."
    } else {
        "Update the program, repair or reinstall it, and disable add-ins or plug-ins that load into it."
    }
}

const SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
$st=(Get-Date).AddDays(-90)
function Ev($f){@(Get-WinEvent -FilterHashtable $f -MaxEvents 60)}
$bc=Ev @{LogName='System';ProviderName='Microsoft-Windows-WER-SystemErrorReporting';Id=1001;StartTime=$st}|ForEach-Object{[pscustomobject]@{Time=$_.TimeCreated.ToString('s');Code=[string]$_.Properties[0].Value;Dump=[string]$_.Properties[1].Value}}
$kp=Ev @{LogName='System';ProviderName='Microsoft-Windows-Kernel-Power';Id=41;StartTime=$st}|ForEach-Object{[pscustomobject]@{Time=$_.TimeCreated.ToString('s');Code=[uint64]$_.Properties[0].Value}}
$un=Ev @{LogName='System';Id=6008;StartTime=$st}|ForEach-Object{[pscustomobject]@{Time=$_.TimeCreated.ToString('s')}}
$ap=Ev @{LogName='Application';ProviderName='Application Error';Id=1000;StartTime=$st}|ForEach-Object{[pscustomobject]@{Time=$_.TimeCreated.ToString('s');App=[string]$_.Properties[0].Value;Module=[string]$_.Properties[3].Value;Code=[string]$_.Properties[6].Value}}
$dumps=@();$err=''
$dir=Join-Path $env:SystemRoot 'Minidump'
if(Test-Path $dir){try{$dumps=@(Get-ChildItem $dir -Filter *.dmp -ErrorAction Stop|Sort-Object LastWriteTime -Descending|Select-Object -First 30|ForEach-Object{[pscustomobject]@{Name=$_.Name;Size=$_.Length;Time=$_.LastWriteTime.ToString('s')}})}catch{$err='The minidump folder could not be read. Run Kitbag as administrator to list the dump files.'}}
[pscustomobject]@{Bugchecks=@($bc);Power=@($kp);Unexpected=@($un);Apps=@($ap);Dumps=@($dumps);DumpsError=$err}|ConvertTo-Json -Compress -Depth 4"#;

pub fn report(_p: &Progress) -> Result<ToolReport, String> {
    if !cfg!(windows) {
        return crate::diag::windows_only();
    }
    let parsed = parse(&crate::diag::ps_timeout(SCRIPT, 60)?)?;
    let mut r = ToolReport::new("Crashes & blue screens");
    r.findings = judge(&parsed);
    if !parsed.dumps.is_empty() {
        let mut t = Table::new("Crash dump files", &["File", "Size", "Date"]);
        t.rows = parsed.dumps.iter().map(|(n, s, d)| vec![n.clone(), crate::system::human_bytes(*s), d.clone()]).collect();
        r.tables.push(t);
    }
    if !parsed.bugchecks.is_empty() {
        let mut t = Table::new("Blue screens", &["Date", "Stop code", "Meaning"]);
        t.rows = parsed
            .bugchecks
            .iter()
            .map(|(d, c, _)| vec![d.clone(), c.clone(), parse_code(c).and_then(describe_code).map(|(n, _)| n.to_string()).unwrap_or_default()])
            .collect();
        r.tables.push(t);
    }
    r.notes.push("Looks back 90 days. The Windows event log only keeps what its size limit allows, so very busy PCs may show less.".into());
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_codes_parse_in_every_shape() {
        assert_eq!(parse_code("0x000000d1"), Some(0xD1));
        assert_eq!(parse_code("0xD1"), Some(0xD1));
        assert_eq!(parse_code("209"), Some(209));
        assert_eq!(parse_code("0x00000124"), Some(0x124));
        assert_eq!(parse_code("nonsense"), None);
        assert_eq!(describe_code(0x124).unwrap().0, "WHEA_UNCORRECTABLE_ERROR");
        assert!(describe_code(0xDEAD).is_none());
    }

    #[test]
    fn stop_code_table_has_no_duplicates() {
        let mut codes: Vec<u64> = STOP_CODES.iter().map(|c| c.0).collect();
        codes.sort();
        let n = codes.len();
        codes.dedup();
        assert_eq!(codes.len(), n);
    }

    const SAMPLE: &str = r#"{"Bugchecks":[{"Time":"2026-11-20T09:00:00","Code":"0x000000d1","Dump":"C:\\Windows\\MEMORY.DMP"},{"Time":"2026-11-25T10:00:00","Code":"0x000000d1","Dump":""},{"Time":"2026-11-26T10:00:00","Code":"0x00000124","Dump":""}],
        "Power":[{"Time":"2026-11-27T10:00:00","Code":0},{"Time":"2026-11-28T10:00:00","Code":209}],
        "Unexpected":[{"Time":"2026-11-27T10:00:00"}],
        "Apps":[{"Time":"a","App":"outlook.exe","Module":"mso.dll","Code":"c0000005"},{"Time":"b","App":"outlook.exe","Module":"mso.dll","Code":"c0000005"},{"Time":"c","App":"outlook.exe","Module":"mso.dll","Code":"c0000005"},{"Time":"d","App":"calc.exe","Module":"x.dll","Code":"1"}],
        "Dumps":{"Name":"112026-1.dmp","Size":2000000,"Time":"2026-11-26T10:00:00"},"DumpsError":""}"#;

    #[test]
    fn parses_events_and_a_single_dump() {
        let p = parse(SAMPLE).unwrap();
        assert_eq!(p.bugchecks.len(), 3);
        assert_eq!(p.power.len(), 2);
        assert_eq!(p.dumps.len(), 1);
        assert_eq!(p.dumps[0].1, 2_000_000);
        assert!(p.bugchecks[0].0.contains("2026-11-20 09:00"));
    }

    #[test]
    fn repeated_code_is_a_problem_and_single_is_a_warning() {
        let v = judge(&parse(SAMPLE).unwrap());
        let d1 = v.iter().find(|f| f.title.contains("DRIVER_IRQL")).unwrap();
        assert_eq!(d1.severity, Severity::Bad);
        assert!(d1.detail.contains("2 time"));
        let whea = v.iter().find(|f| f.title.contains("WHEA")).unwrap();
        assert_eq!(whea.severity, Severity::Warn);
        assert!(v.iter().any(|f| f.title.starts_with("Lost power")));
        // Kernel-Power 41 with a bugcheck code is the blue screen again, not a power loss.
        assert_eq!(v.iter().find(|f| f.title.starts_with("Lost power")).unwrap().detail.starts_with("1 time"), true);
        assert!(v.iter().any(|f| f.title == "outlook.exe keeps crashing"));
        assert!(!v.iter().any(|f| f.title.starts_with("calc.exe")));
    }

    #[test]
    fn clean_machine_says_so() {
        let v = judge(&Parsed::default());
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].severity, Severity::Ok);
    }

    #[test]
    fn unreadable_dump_folder_is_unknown_not_clean() {
        let p = parse(r#"{"Bugchecks":[],"DumpsError":"needs admin"}"#).unwrap();
        let v = judge(&p);
        assert!(v.iter().any(|f| f.severity == Severity::Unknown));
    }

    #[test]
    fn module_hints() {
        assert!(module_advice("nvwgf2umx.dll").contains("graphics"));
        assert!(module_advice("ntdll.dll").contains("sfc"));
        assert!(module_advice("foo.sys").contains("driver"));
        assert!(module_advice("").contains("repair"));
    }

    #[test]
    fn garbage_is_an_error_and_empty_is_fine() {
        assert!(parse("not json").is_err());
        assert_eq!(parse("").unwrap(), Parsed::default());
    }
}
