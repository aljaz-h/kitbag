//! "Why is this PC slow?": gathers a handful of measurements and ranks the likely causes.
//!
//! The judging is a pure function over [`Facts`], so it is tested with made-up numbers;
//! measuring needs a live machine.

use crate::diag::{Finding, Severity, Table, ToolReport};
use crate::disk::Progress;
use crate::system::human_bytes;
use serde_json::Value;
use std::time::Duration;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub cores: usize,
    pub cpu_percent: Option<f32>,
    pub ram_total: u64,
    pub ram_used: u64,
    pub top_cpu: Vec<(String, f32)>,
    pub top_mem: Vec<(String, u64)>,
    /// Physical disk busy time, percent.
    pub disk_busy: Option<f32>,
    pub disk_queue: Option<f32>,
    /// "HDD", "SSD", "NVMe" ... of the drive Windows is installed on.
    pub system_disk_kind: Option<String>,
    pub system_disk_health: Option<String>,
    pub system_free_percent: Option<f32>,
    pub startup_count: Option<usize>,
    pub uptime_days: f32,
    /// Processor performance as a percent of base speed (below ~50 means slowed down).
    pub cpu_performance: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub power_saver: Option<bool>,
    pub pending_reboot: Option<bool>,
    pub pagefile_percent: Option<f32>,
}

fn pct(n: f32) -> String {
    format!("{n:.0}%")
}

pub fn judge(f: &Facts) -> Vec<Finding> {
    let mut v = Vec::new();

    match f.cpu_percent {
        Some(c) => {
            let who = f.top_cpu.first().map(|(n, p)| format!(" The busiest program is {n} ({}).", pct(*p))).unwrap_or_default();
            if c >= 85.0 {
                v.push(Finding::bad("Processor is maxed out", format!("Average use {}.{who}", pct(c))).advice("Close or restart the busiest program. If it is a program you do not recognise, run the Running program check. If nothing stands out, look for malware or a runaway update.").page("SysProcs"));
            } else if c >= 60.0 {
                v.push(Finding::warn("Processor is busy", format!("Average use {}.{who}", pct(c))).advice("Check whether the busy program is needed right now.").page("SysProcs"));
            } else {
                v.push(Finding::ok("Processor", format!("Average use {}.", pct(c))));
            }
        }
        None => v.push(Finding::unknown("Processor", "could not be measured")),
    }

    if f.ram_total > 0 {
        let used = f.ram_used as f32 * 100.0 / f.ram_total as f32;
        let who = f.top_mem.first().map(|(n, b)| format!(" The biggest user is {n} ({}).", human_bytes(*b))).unwrap_or_default();
        let detail = format!("{} of {} in use ({}).{who}", human_bytes(f.ram_used), human_bytes(f.ram_total), pct(used));
        if used >= 90.0 {
            v.push(Finding::bad("Memory is almost full", detail).advice("Close programs and browser tabs, restart the biggest memory user, or add more memory. Windows becomes very slow when it has to swap to disk.").page("SysProcs"));
        } else if used >= 80.0 {
            v.push(Finding::warn("Memory is getting full", detail).advice("Close programs you are not using. If this is normal for the way the PC is used, more memory would help."));
        } else {
            v.push(Finding::ok("Memory", detail));
        }
    }

    if let Some(p) = f.pagefile_percent {
        if p >= 80.0 {
            v.push(Finding::warn("Page file almost full", format!("{} of the page file is used.", pct(p))).advice("Let Windows manage the page file size, and free memory by closing programs."));
        }
    }

    if let Some(b) = f.disk_busy {
        let q = f.disk_queue.map(|q| format!(", queue {q:.1}")).unwrap_or_default();
        let detail = format!("Disk busy {}{q}.", pct(b));
        if b >= 90.0 {
            let hdd = f.system_disk_kind.as_deref() == Some("HDD");
            let mut fnd = Finding::bad("Disk is the bottleneck", detail).page("SysProcs").advice(if hdd {
                "A hard disk at this load makes everything wait. Check which programs are writing (Processes & disk I/O), pause antivirus scans and updates, and plan to move to an SSD."
            } else {
                "Check which programs are reading or writing (Processes & disk I/O) and whether the drive is failing (SMART details)."
            });
            fnd.guide = Some("slow-pc");
            v.push(fnd);
        } else if b >= 60.0 {
            v.push(Finding::warn("Disk is busy", detail).advice("Look at Processes & disk I/O to see who is using it.").page("SysProcs"));
        } else {
            v.push(Finding::ok("Disk activity", detail));
        }
    }

    match f.system_disk_kind.as_deref() {
        Some("HDD") => v.push(Finding::warn("Windows is on a hard disk", "Hard disks are far slower than SSDs.").advice("Replacing it with an SSD is the biggest speed-up available for most older PCs.")),
        Some(k) if !k.is_empty() => v.push(Finding::ok("Drive type", format!("Windows is on a {k}."))),
        _ => {}
    }

    if let Some(h) = &f.system_disk_health {
        if !h.eq_ignore_ascii_case("Healthy") && !h.is_empty() {
            v.push(Finding::bad("Drive reports a problem", format!("Windows reports the drive as {h}.")).advice("Back up now, then check SMART details. A failing drive often shows up as random slowness first.").page("DiskSmart"));
        }
    }

    if let Some(fr) = f.system_free_percent {
        let d = format!("{} free on the Windows drive.", pct(fr));
        if fr < 10.0 {
            v.push(Finding::bad("Windows drive is nearly full", d).advice("Free space with the Cleanup assistant or the Space analyzer. Windows needs room for updates and the page file.").page("DiskCleanup"));
        } else if fr < 20.0 {
            v.push(Finding::warn("Windows drive is getting full", d).advice("Run the Cleanup assistant before it becomes a problem.").page("DiskCleanup"));
        } else {
            v.push(Finding::ok("Free space", d));
        }
    }

    if let Some(n) = f.startup_count {
        if n >= 25 {
            v.push(Finding::warn("Many programs start with Windows", format!("{n} start-up entries.")).advice("Disable the ones you do not need. They slow down start-up and use memory all day.").page("SysStartup"));
        } else {
            v.push(Finding::ok("Start-up programs", format!("{n} entries.")));
        }
    }

    if f.uptime_days >= 14.0 {
        v.push(Finding::warn("Not restarted for a long time", format!("Up for {:.0} days.", f.uptime_days)).advice("Restart. This clears memory leaks and finishes pending updates; it is the most effective first step.").guide("slow-pc"));
    }

    match (f.cpu_temp, f.cpu_performance) {
        (Some(t), Some(p)) if t >= 85.0 && p < 60.0 => v.push(Finding::bad("Processor is overheating and slowing itself down", format!("{t:.0} °C, running at {} of normal speed.", pct(p))).advice("Clean the fans and vents, check the fan spins, and replace dried-out thermal paste. On a laptop, use it on a hard surface.").page("SysTemps")),
        (Some(t), _) if t >= 90.0 => v.push(Finding::bad("Processor is very hot", format!("{t:.0} °C.")).advice("Clean the fans and vents and check cooling.").page("SysTemps")),
        (Some(t), _) if t >= 80.0 => v.push(Finding::warn("Processor is hot", format!("{t:.0} °C.")).advice("Check dust and airflow.").page("SysTemps")),
        (Some(t), _) => v.push(Finding::ok("Temperature", format!("Processor at {t:.0} °C."))),
        _ => {}
    }

    if f.power_saver == Some(true) {
        v.push(Finding::warn("Power saver plan is active", "Windows limits processor speed on this plan.").advice("Switch to Balanced or High performance in Power Options (a laptop on battery will last less)."));
    }

    if f.pending_reboot == Some(true) {
        v.push(Finding::warn("A restart is waiting", "Windows has changes that need a restart to finish.").advice("Restart the PC.").page("Support"));
    }

    v
}

/// Read the values the script returns. Anything missing stays `None`.
pub fn apply_script_output(json: &str, f: &mut Facts) -> Result<(), String> {
    let t = json.trim().trim_start_matches('\u{feff}');
    if t.is_empty() {
        return Ok(());
    }
    let v: Value = serde_json::from_str(t).map_err(|e| format!("could not read the result: {e}"))?;
    let num = |k: &str| v.get(k).and_then(|x| x.as_f64()).map(|x| x as f32);
    let text = |k: &str| v.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
    f.disk_busy = num("DiskBusy");
    f.disk_queue = num("DiskQueue");
    f.cpu_performance = num("CpuPerf");
    f.system_disk_kind = text("DiskKind").map(|k| match k.as_str() {
        "Unspecified" | "Unknown" => String::new(),
        _ => k,
    });
    f.system_disk_health = text("DiskHealth");
    f.power_saver = v.get("Saver").and_then(|x| x.as_bool());
    f.pending_reboot = v.get("Pending").and_then(|x| x.as_bool());
    f.pagefile_percent = match (num("PageUsed"), num("PageSize")) {
        (Some(u), Some(s)) if s > 0.0 => Some(u * 100.0 / s),
        _ => None,
    };
    Ok(())
}

const SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
$d=Get-CimInstance Win32_PerfFormattedData_PerfDisk_PhysicalDisk -Filter "Name='_Total'"
$cp=Get-CimInstance Win32_PerfFormattedData_Counters_ProcessorInformation -Filter "Name='_Total'"
$pd=$null
try{$pd=Get-Partition -DriveLetter $env:SystemDrive.Substring(0,1)|Get-Disk|Get-PhysicalDisk}catch{}
$kind=''
if($pd){$kind=[string]$pd.MediaType; if($pd.BusType -eq 'NVMe'){$kind='NVMe'}}
$plan=(powercfg /getactivescheme 2>$null) -join ' '
$saver=$plan -match 'a1841308-3541-4fab-bc81-f71556f20b4a'
$pend=(Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending') -or (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired') -or [bool](Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -Name PendingFileRenameOperations)
$pf=Get-CimInstance Win32_PageFileUsage|Select-Object -First 1
[pscustomobject]@{DiskBusy=$d.PercentDiskTime;DiskQueue=$d.CurrentDiskQueueLength;CpuPerf=$cp.PercentProcessorPerformance;DiskKind=$kind;DiskHealth=[string]$pd.HealthStatus;Saver=[bool]$saver;Pending=[bool]$pend;PageUsed=$pf.CurrentUsage;PageSize=$pf.AllocatedBaseSize}|ConvertTo-Json -Compress"#;

/// Average processor load and the busiest programs over about three seconds.
fn sample_load(p: &Progress) -> (f32, usize, Vec<(String, f32)>, Vec<(String, u64)>, u64, u64) {
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cpu().with_memory());
    let mut total = 0.0f32;
    let mut n = 0;
    for _ in 0..6 {
        if p.is_cancelled() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
        sys.refresh_cpu_all();
        total += sys.global_cpu_usage();
        n += 1;
    }
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cpu().with_memory());
    let cores = sys.cpus().len().max(1);
    let mut cpu: Vec<(String, f32)> = sys.processes().values().map(|p| (p.name().to_string_lossy().into_owned(), p.cpu_usage() / cores as f32)).collect();
    cpu.sort_by(|a, b| b.1.total_cmp(&a.1));
    cpu.truncate(8);
    let mut mem: Vec<(String, u64)> = sys.processes().values().map(|p| (p.name().to_string_lossy().into_owned(), p.memory())).collect();
    mem.sort_by(|a, b| b.1.cmp(&a.1));
    mem.truncate(8);
    (if n > 0 { total / n as f32 } else { 0.0 }, cores, cpu, mem, sys.total_memory(), sys.used_memory())
}

pub fn report(p: &Progress) -> Result<ToolReport, String> {
    let (cpu, cores, top_cpu, top_mem, ram_total, ram_used) = sample_load(p);
    let mut f = Facts { cores, cpu_percent: Some(cpu), ram_total, ram_used, top_cpu, top_mem, uptime_days: System::uptime() as f32 / 86_400.0, ..Default::default() };
    let sum = crate::system::summary();
    let system_drive = std::env::var("SystemDrive").unwrap_or_else(|_| if cfg!(windows) { "C:".into() } else { "/".into() });
    f.system_free_percent = sum
        .disks
        .iter()
        .find(|d| d.mount.trim_end_matches(['\\', '/']).eq_ignore_ascii_case(system_drive.trim_end_matches(['\\', '/'])) || (!cfg!(windows) && d.mount == "/"))
        .filter(|d| d.total_bytes > 0)
        .map(|d| d.free_bytes as f32 * 100.0 / d.total_bytes as f32);
    f.startup_count = crate::startup::list().ok().map(|v| v.len());
    f.cpu_temp = crate::temps::read().of(crate::temps::Kind::Cpu).iter().map(|r| r.celsius).reduce(f32::max);

    let mut notes = vec![];
    if cfg!(windows) {
        match crate::diag::ps_timeout(SCRIPT, 40).and_then(|j| apply_script_output(&j, &mut f)) {
            Ok(()) => {}
            Err(e) => notes.push(format!("Disk, power and restart checks were skipped: {e}")),
        }
    } else {
        notes.push("Disk, power and restart checks only run on Windows.".into());
    }

    let mut r = ToolReport::new("Why is this PC slow?");
    r.findings = judge(&f);
    let culprits = r.findings.iter().filter(|x| x.severity <= Severity::Warn).count();
    if culprits == 0 {
        r.summary = "No obvious cause found right now. If it is only slow at certain moments, run this again while the problem is happening.".into();
    }
    let mut t = Table::new("Busiest programs (processor)", &["Program", "Processor"]);
    t.rows = f.top_cpu.iter().filter(|(_, c)| *c >= 0.1).map(|(n, c)| vec![n.clone(), format!("{c:.1}%")]).collect();
    if !t.rows.is_empty() {
        r.tables.push(t);
    }
    let mut m = Table::new("Biggest programs (memory)", &["Program", "Memory"]);
    m.rows = f.top_mem.iter().map(|(n, b)| vec![n.clone(), human_bytes(*b)]).collect();
    r.tables.push(m);
    r.notes = notes;
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(f: &[Finding], s: Severity) -> Vec<String> {
        f.iter().filter(|x| x.severity == s).map(|x| x.title.clone()).collect()
    }

    #[test]
    fn healthy_machine_has_no_problems() {
        let f = Facts {
            cpu_percent: Some(12.0),
            ram_total: 16 << 30,
            ram_used: 6 << 30,
            disk_busy: Some(5.0),
            system_free_percent: Some(55.0),
            startup_count: Some(8),
            uptime_days: 2.0,
            cpu_temp: Some(48.0),
            system_disk_kind: Some("SSD".into()),
            ..Default::default()
        };
        let v = judge(&f);
        assert!(titles(&v, Severity::Bad).is_empty());
        assert!(titles(&v, Severity::Warn).is_empty());
    }

    #[test]
    fn names_the_busiest_program() {
        let f = Facts { cpu_percent: Some(97.0), top_cpu: vec![("miner.exe".into(), 88.0)], ..Default::default() };
        let v = judge(&f);
        let bad = v.iter().find(|x| x.severity == Severity::Bad).unwrap();
        assert!(bad.detail.contains("miner.exe"));
    }

    #[test]
    fn hard_disk_under_load_is_flagged_with_ssd_advice() {
        let f = Facts { disk_busy: Some(100.0), system_disk_kind: Some("HDD".into()), ..Default::default() };
        let v = judge(&f);
        assert!(v.iter().any(|x| x.title == "Disk is the bottleneck" && x.advice.as_deref().unwrap().contains("SSD")));
        assert!(v.iter().any(|x| x.title == "Windows is on a hard disk"));
    }

    #[test]
    fn throttling_needs_heat_and_low_speed() {
        let hot_slow = Facts { cpu_temp: Some(95.0), cpu_performance: Some(40.0), ..Default::default() };
        assert!(judge(&hot_slow).iter().any(|x| x.title.contains("slowing itself")));
        let cool_slow = Facts { cpu_temp: Some(50.0), cpu_performance: Some(40.0), ..Default::default() };
        assert!(!judge(&cool_slow).iter().any(|x| x.severity <= Severity::Warn));
    }

    #[test]
    fn small_signals_are_warnings() {
        let f = Facts { uptime_days: 30.0, power_saver: Some(true), pending_reboot: Some(true), startup_count: Some(40), ..Default::default() };
        let w = titles(&judge(&f), Severity::Warn);
        assert!(w.contains(&"Not restarted for a long time".to_string()));
        assert!(w.contains(&"Power saver plan is active".to_string()));
        assert!(w.contains(&"A restart is waiting".to_string()));
        assert!(w.contains(&"Many programs start with Windows".to_string()));
    }

    #[test]
    fn script_output_is_read_and_partial_is_fine() {
        let mut f = Facts::default();
        apply_script_output(r#"{"DiskBusy":42,"DiskQueue":1.5,"CpuPerf":88,"DiskKind":"Unspecified","DiskHealth":"Warning","Saver":true,"Pending":false,"PageUsed":900,"PageSize":1000}"#, &mut f).unwrap();
        assert_eq!(f.disk_busy, Some(42.0));
        assert_eq!(f.system_disk_kind.as_deref(), Some(""));
        assert_eq!(f.pagefile_percent, Some(90.0));
        assert_eq!(f.pending_reboot, Some(false));
        let mut g = Facts::default();
        apply_script_output(r#"{"DiskBusy":null}"#, &mut g).unwrap();
        assert_eq!(g.disk_busy, None);
        assert!(apply_script_output("not json", &mut g).is_err());
        assert!(apply_script_output("", &mut g).is_ok());
        assert!(judge(&Facts { system_disk_health: Some("Warning".into()), ..Default::default() }).iter().any(|x| x.title == "Drive reports a problem"));
    }
}
