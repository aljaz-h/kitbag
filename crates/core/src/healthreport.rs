//! The full health check: one pass over storage, memory, security, updates, battery, startup
//! programs, services and recent errors, boiled down to traffic lights. The Home screen, the
//! "Full health check" page and the CLI all read this same structure.

use crate::battery::{BatteryInfo, Condition};
use crate::disk::{Level, VolumeInfo};
use crate::eventlog::{group_events, EventItem};
use crate::security::{SecurityCheck, Status};
use crate::services::ServiceInfo;
use crate::startup::StartupItem;
use crate::system::{human_bytes, human_duration, SystemSummary};
use serde::Serialize;
use std::sync::mpsc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum Health {
    Good,
    Unknown,
    Warning,
    Bad,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthItem {
    pub name: String,
    pub status: Health,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthSection {
    /// "storage", "memory", "security", "updates", "battery", "startup", "services", "events"
    pub id: String,
    pub title: String,
    pub status: Health,
    pub summary: String,
    pub items: Vec<HealthItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthReport {
    pub generated_unix: u64,
    pub hostname: String,
    pub sections: Vec<HealthSection>,
    pub overall: Health,
    pub headline: String,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn item(name: &str, status: Health, detail: impl Into<String>) -> HealthItem {
    HealthItem { name: name.into(), status, detail: detail.into() }
}

fn section(id: &str, title: &str, summary: impl Into<String>, items: Vec<HealthItem>) -> HealthSection {
    let status = items.iter().map(|i| i.status).max().unwrap_or(Health::Unknown);
    HealthSection { id: id.into(), title: title.into(), status, summary: summary.into(), items }
}

fn unavailable(id: &str, title: &str, why: &str) -> HealthSection {
    HealthSection { id: id.into(), title: title.into(), status: Health::Unknown, summary: why.into(), items: vec![] }
}

pub fn storage(vols: &[VolumeInfo]) -> HealthSection {
    let items: Vec<HealthItem> = vols
        .iter()
        .map(|v| {
            let status = match v.level {
                Level::Ok => Health::Good,
                Level::Warn => Health::Warning,
                Level::Critical => Health::Bad,
            };
            item(&v.mount, status, format!("{} free of {} ({:.0}%)", human_bytes(v.free_bytes), human_bytes(v.total_bytes), v.percent_free))
        })
        .collect();
    let low: Vec<&HealthItem> = items.iter().filter(|i| i.status != Health::Good).collect();
    let summary = match low.len() {
        0 => format!("All {} drives have healthy free space.", items.len()),
        1 => format!("{} is running low on space.", low[0].name),
        n => format!("{n} drives are running low on space."),
    };
    section("storage", "Storage", summary, items)
}

pub fn memory(s: &SystemSummary) -> HealthSection {
    let pct = if s.ram_total_bytes > 0 { s.ram_used_bytes as f64 / s.ram_total_bytes as f64 * 100.0 } else { 0.0 };
    let mem_status = if pct > 92.0 { Health::Bad } else if pct > 80.0 { Health::Warning } else { Health::Good };
    let days = s.uptime_secs / 86_400;
    let up_status = if days >= 30 { Health::Warning } else { Health::Good };
    let items = vec![
        item("Memory in use", mem_status, format!("{:.0}% ({} of {})", pct, human_bytes(s.ram_used_bytes), human_bytes(s.ram_total_bytes))),
        item(
            "Time since restart",
            up_status,
            if days >= 30 { format!("{} - a restart clears stuck processes and finishes updates.", human_duration(s.uptime_secs)) } else { human_duration(s.uptime_secs) },
        ),
    ];
    let summary = match (mem_status, up_status) {
        (Health::Good, Health::Good) => "Memory use is normal and the PC was restarted recently.".to_string(),
        (Health::Good, _) => format!("Memory is fine, but the PC has not been restarted for {days} days."),
        _ => format!("Memory is {pct:.0}% full."),
    };
    section("memory", "Memory", summary, items)
}

fn map_status(s: Status) -> Health {
    match s {
        Status::Good => Health::Good,
        Status::Warning => Health::Warning,
        Status::Bad => Health::Bad,
        Status::Unknown => Health::Unknown,
    }
}

/// Security and updates share one data source; split them by check name.
pub fn security_and_updates(checks: &[SecurityCheck]) -> (HealthSection, HealthSection) {
    let is_update = |c: &SecurityCheck| c.name == "Windows updates" || c.name == "Pending restart";
    let to_items = |pred: &dyn Fn(&SecurityCheck) -> bool| -> Vec<HealthItem> {
        checks.iter().filter(|c| pred(c)).map(|c| item(&c.name, map_status(c.status), c.detail.clone())).collect()
    };
    let sec_items = to_items(&|c| !is_update(c));
    let upd_items = to_items(&|c| is_update(c));
    let say = |items: &[HealthItem], ok: &str, one: &str, many: &str| -> String {
        let bad = items.iter().filter(|i| i.status == Health::Bad || i.status == Health::Warning).count();
        let unk = items.iter().filter(|i| i.status == Health::Unknown).count();
        if bad > 0 {
            format!("{} attention.", plural(bad, &format!("{one} needs"), &format!("{many} need")))
        } else if unk > 0 {
            format!("{} be checked (try running as administrator).", plural(unk, "item could not", "items could not"))
        } else {
            ok.to_string()
        }
    };
    let s1 = say(&sec_items, "Antivirus, firewall and system protection look good.", "security check", "security checks");
    let s2 = say(&upd_items, "Windows is up to date and nothing is waiting for a restart.", "update check", "update checks");
    (section("security", "Security", s1, sec_items), section("updates", "Updates & restart", s2, upd_items))
}

pub fn battery(b: &BatteryInfo) -> Option<HealthSection> {
    if !b.present {
        return None;
    }
    let status = match b.condition {
        Condition::Good => Health::Good,
        Condition::Fair => Health::Warning,
        Condition::Worn => Health::Bad,
        Condition::Unknown => Health::Unknown,
    };
    let detail = match b.health_percent {
        Some(h) => format!("{h:.0}% of original capacity. {}", b.advice),
        None => b.advice.clone(),
    };
    Some(section("battery", "Battery", detail.clone(), vec![item("Battery health", status, detail)]))
}

pub fn startup(items_in: &[StartupItem]) -> HealthSection {
    let missing: Vec<&StartupItem> = items_in.iter().filter(|s| s.target_missing).collect();
    let many = items_in.len() > 25;
    let mut items = vec![item(
        "Programs that start with Windows",
        if many { Health::Warning } else { Health::Good },
        format!("{} programs{}", items_in.len(), if many { " - a lot; each one slows start-up." } else { "." }),
    )];
    if !missing.is_empty() {
        items.push(item(
            "Leftover start-up entries",
            Health::Warning,
            format!("{} point at programs that no longer exist: {}", missing.len(), missing.iter().take(3).map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ")),
        ));
    }
    let summary = if !missing.is_empty() {
        format!("{} from removed programs.", plural(missing.len(), "start-up entry is a leftover", "start-up entries are leftovers"))
    } else if many {
        format!("{} programs start with Windows, which is a lot.", items_in.len())
    } else {
        format!("{} start-up programs, nothing unusual.", items_in.len())
    };
    section("startup", "Start-up programs", summary, items)
}

pub fn services(list: &[ServiceInfo]) -> HealthSection {
    let problems: Vec<&ServiceInfo> = list.iter().filter(|s| s.problem).collect();
    let items: Vec<HealthItem> = problems
        .iter()
        .take(8)
        .map(|s| item(&s.display_name, Health::Warning, format!("{} - set to start automatically but not running", s.name)))
        .collect();
    if problems.is_empty() {
        return section("services", "Services", "All automatic services are running.", vec![item("Automatic services", Health::Good, "All running.")]);
    }
    section("services", "Services", format!("{} running.", plural(problems.len(), "automatic service is not", "automatic services are not")), items)
}

pub fn events(list: &[EventItem], days: u32) -> HealthSection {
    let critical = list.iter().filter(|e| e.level.eq_ignore_ascii_case("critical")).count();
    let status = if critical > 0 { Health::Bad } else if list.len() > 25 { Health::Warning } else { Health::Good };
    let mut items = vec![item("Errors in the last days", status, format!("{} errors ({} critical) in the last {} days.", list.len(), critical, days))];
    for g in group_events(list).into_iter().take(3) {
        items.push(item(
            &format!("{} (event {})", g.provider, g.id),
            if g.level.eq_ignore_ascii_case("critical") { Health::Bad } else { Health::Warning },
            format!("{}x. {}", g.count, g.explanation.clone().unwrap_or_else(|| g.sample.clone())),
        ));
    }
    let summary = if list.is_empty() {
        format!("No errors in the system logs in the last {days} days.")
    } else if critical > 0 {
        format!("{critical} critical errors in the last {days} days.")
    } else {
        format!("{} in the last {days} days.", plural(list.len(), "error", "errors"))
    };
    section("events", "Recent errors", summary, items)
}

/// Combine sections into the overall verdict.
pub fn finish(hostname: String, generated_unix: u64, sections: Vec<HealthSection>) -> HealthReport {
    let bad = sections.iter().filter(|s| s.status == Health::Bad).count();
    let warn = sections.iter().filter(|s| s.status == Health::Warning).count();
    let overall = if bad > 0 { Health::Bad } else if warn > 0 { Health::Warning } else { Health::Good };
    let headline = match (bad, warn) {
        (0, 0) => "Everything we could check looks healthy.".to_string(),
        (0, w) => format!("{w} area{} could use attention.", if w == 1 { "" } else { "s" }),
        (b, 0) => format!("{b} area{} need{} attention now.", if b == 1 { "" } else { "s" }, if b == 1 { "s" } else { "" }),
        (b, w) => format!("{b} urgent and {w} minor issue{}.", if b + w == 1 { "" } else { "s" }),
    };
    HealthReport { generated_unix, hostname, sections, overall, headline }
}

impl HealthReport {
    /// Every item that is not green, worst first, with the section it came from.
    pub fn attention(&self) -> Vec<(&HealthSection, &HealthItem)> {
        let mut v: Vec<(&HealthSection, &HealthItem)> = self
            .sections
            .iter()
            .flat_map(|s| s.items.iter().filter(|i| i.status == Health::Bad || i.status == Health::Warning).map(move |i| (s, i)))
            .collect();
        v.sort_by(|a, b| b.1.status.cmp(&a.1.status));
        v
    }

    pub fn section(&self, id: &str) -> Option<&HealthSection> {
        self.sections.iter().find(|s| s.id == id)
    }

    pub fn to_text(&self) -> String {
        let mark = |h: Health| match h {
            Health::Good => "[ OK ]",
            Health::Warning => "[WARN]",
            Health::Bad => "[FAIL]",
            Health::Unknown => "[ ?? ]",
        };
        let mut s = format!("Health check for {}\n{}\n\n", self.hostname, self.headline);
        for sec in &self.sections {
            s.push_str(&format!("{} {} - {}\n", mark(sec.status), sec.title, sec.summary));
            for i in &sec.items {
                s.push_str(&format!("        {} {}: {}\n", mark(i.status), i.name, i.detail));
            }
            s.push('\n');
        }
        s
    }
}

/// Run `f` on its own thread and give up after `secs`, so one hung PowerShell cannot stall everything.
pub(crate) fn with_timeout<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(secs)).ok()
}

/// Collect everything (in parallel, each check limited to 30 s) and build the report.
/// Leaves out the slow checks: winget updates, SMART and the LAN scan.
pub fn run() -> HealthReport {
    let t = 30;
    let sec = std::thread::spawn(move || with_timeout(t, crate::security::run));
    let bat = std::thread::spawn(move || with_timeout(t, crate::battery::read));
    let sta = std::thread::spawn(move || with_timeout(t, crate::startup::list));
    let svc = std::thread::spawn(move || with_timeout(t, crate::services::list));
    let evt = std::thread::spawn(move || with_timeout(t, || crate::eventlog::recent_errors(7)));
    let summary = crate::system::summary();
    let vols = crate::disk::volumes();

    let mut sections = vec![storage(&vols), memory(&summary)];
    match sec.join().ok().flatten() {
        Some(Ok(checks)) => {
            let (a, b) = security_and_updates(&checks);
            sections.push(a);
            sections.push(b);
        }
        Some(Err(e)) => {
            sections.push(unavailable("security", "Security", &e));
            sections.push(unavailable("updates", "Updates & restart", &e));
        }
        None => {
            sections.push(unavailable("security", "Security", "The security check took too long."));
            sections.push(unavailable("updates", "Updates & restart", "The update check took too long."));
        }
    }
    if let Some(Ok(b)) = bat.join().ok().flatten() {
        if let Some(s) = battery(&b) {
            sections.push(s);
        }
    }
    match sta.join().ok().flatten() {
        Some(Ok(l)) => sections.push(startup(&l)),
        Some(Err(e)) => sections.push(unavailable("startup", "Start-up programs", &e)),
        None => sections.push(unavailable("startup", "Start-up programs", "Took too long.")),
    }
    match svc.join().ok().flatten() {
        Some(Ok(l)) => sections.push(services(&l)),
        Some(Err(e)) => sections.push(unavailable("services", "Services", &e)),
        None => sections.push(unavailable("services", "Services", "Took too long.")),
    }
    match evt.join().ok().flatten() {
        Some(Ok(l)) => sections.push(events(&l, 7)),
        Some(Err(e)) => sections.push(unavailable("events", "Recent errors", &e)),
        None => sections.push(unavailable("events", "Recent errors", "Took too long.")),
    }
    finish(summary.hostname.clone(), crate::timefmt::now_unix(), sections)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vol(mount: &str, pct: f32, level: Level) -> VolumeInfo {
        VolumeInfo { name: mount.into(), mount: mount.into(), fs: "NTFS".into(), kind: "SSD".into(), removable: false, total_bytes: 500_000_000_000, free_bytes: (5e9 * pct as f64) as u64, percent_free: pct, level }
    }

    fn chk(name: &str, s: Status) -> SecurityCheck {
        SecurityCheck { name: name.into(), status: s, detail: format!("{name} detail") }
    }

    fn summary(used_pct: u64, days: u64) -> SystemSummary {
        SystemSummary { hostname: "pc".into(), os: "w".into(), kernel: "k".into(), uptime_secs: days * 86_400, cpu_brand: "c".into(), cpu_cores: 4, ram_total_bytes: 100, ram_used_bytes: used_pct, disks: vec![] }
    }

    #[test]
    fn storage_flags_low_drives() {
        let s = storage(&[vol("C:", 40.0, Level::Ok), vol("D:", 3.0, Level::Critical)]);
        assert_eq!(s.status, Health::Bad);
        assert!(s.summary.contains("D:"));
        assert_eq!(storage(&[vol("C:", 40.0, Level::Ok)]).status, Health::Good);
    }

    #[test]
    fn memory_and_uptime() {
        assert_eq!(memory(&summary(50, 2)).status, Health::Good);
        assert_eq!(memory(&summary(85, 2)).status, Health::Warning);
        assert_eq!(memory(&summary(95, 2)).status, Health::Bad);
        let m = memory(&summary(50, 45));
        assert_eq!(m.status, Health::Warning);
        assert!(m.summary.contains("45 days"));
    }

    #[test]
    fn security_and_updates_are_split() {
        let (sec, upd) = security_and_updates(&[
            chk("Antivirus", Status::Good),
            chk("Firewall", Status::Bad),
            chk("Windows updates", Status::Warning),
            chk("Pending restart", Status::Good),
        ]);
        assert_eq!(sec.items.len(), 1 + 1);
        assert_eq!(sec.status, Health::Bad);
        assert_eq!(upd.items.len(), 2);
        assert_eq!(upd.status, Health::Warning);
    }

    #[test]
    fn unknown_does_not_hide_a_real_problem_or_fake_a_good() {
        let (sec, _) = security_and_updates(&[chk("Antivirus", Status::Unknown), chk("Firewall", Status::Good)]);
        assert_eq!(sec.status, Health::Unknown);
        let (sec, _) = security_and_updates(&[chk("Antivirus", Status::Unknown), chk("Firewall", Status::Bad)]);
        assert_eq!(sec.status, Health::Bad);
    }

    #[test]
    fn battery_section_only_when_present() {
        let mut b = BatteryInfo { present: false, name: String::new(), charge_percent: None, status: String::new(), design_mwh: None, full_mwh: None, cycles: None, health_percent: None, condition: Condition::Unknown, advice: String::new() };
        assert!(battery(&b).is_none());
        b.present = true;
        b.condition = Condition::Worn;
        b.health_percent = Some(41.0);
        assert_eq!(battery(&b).unwrap().status, Health::Bad);
    }

    #[test]
    fn startup_services_events() {
        let leftover = StartupItem { name: "OldApp".into(), command: "x".into(), location: "l".into(), user: "u".into(), scope: "s".into(), target_missing: true };
        assert_eq!(startup(&[leftover]).status, Health::Warning);
        let svc = ServiceInfo { name: "foo".into(), display_name: "Foo".into(), state: "Stopped".into(), start_mode: "Auto".into(), account: "x".into(), problem: true };
        assert_eq!(services(&[svc]).status, Health::Warning);
        assert_eq!(services(&[]).status, Health::Good);
        let e = EventItem { time: "t".into(), log: "System".into(), provider: "Disk".into(), id: 7, level: "Critical".into(), message: "bad".into() };
        assert_eq!(events(&[e], 7).status, Health::Bad);
        assert_eq!(events(&[], 7).status, Health::Good);
    }

    #[test]
    fn overall_headline_and_attention_order() {
        let r = finish(
            "pc".into(),
            0,
            vec![storage(&[vol("C:", 8.0, Level::Warn)]), memory(&summary(50, 1)), security_and_updates(&[chk("Firewall", Status::Bad)]).0],
        );
        assert_eq!(r.overall, Health::Bad);
        assert!(r.headline.contains("urgent"));
        let a = r.attention();
        assert_eq!(a[0].1.status, Health::Bad);
        assert_eq!(a[1].1.status, Health::Warning);
        assert!(r.to_text().contains("[FAIL] Security"));
        let all_good = finish("pc".into(), 0, vec![memory(&summary(10, 1))]);
        assert_eq!(all_good.overall, Health::Good);
    }

    #[test]
    fn grammar_is_right_for_one_and_many() {
        let (one, _) = security_and_updates(&[chk("Firewall", Status::Bad)]);
        assert_eq!(one.summary, "1 security check needs attention.");
        let (many, _) = security_and_updates(&[chk("Firewall", Status::Bad), chk("Antivirus", Status::Warning)]);
        assert_eq!(many.summary, "2 security checks need attention.");
        let e = EventItem { time: "t".into(), log: "System".into(), provider: "Disk".into(), id: 7, level: "Error".into(), message: "bad".into() };
        assert_eq!(events(&[e], 7).summary, "1 error in the last 7 days.");
    }

    #[test]
    fn run_returns_sections_even_off_windows() {
        let r = run();
        assert!(r.section("storage").is_some());
        assert!(r.section("memory").is_some());
        assert!(r.section("security").is_some());
    }
}
