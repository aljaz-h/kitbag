//! Drive and battery trends: saves today's readings in this PC's folder and compares them with
//! the previous visit, because a number that is growing says more than a number that is high.

use crate::battery::{self, BatteryInfo};
use crate::diag::{Finding, Series, Table, ToolReport};
use crate::disk::Progress;
use crate::smart::{self, SmartDisk, Verdict};
use crate::store::{self, Entry};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct DriveRec {
    pub serial: String,
    pub model: String,
    pub hours: Option<u64>,
    pub reallocated: Option<u64>,
    pub pending: Option<u64>,
    pub uncorrectable: Option<u64>,
    /// NVMe wear estimate, percent.
    pub used: Option<u64>,
    pub media_errors: Option<u64>,
    pub temp: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct BatRec {
    pub design_mwh: Option<u64>,
    pub full_mwh: Option<u64>,
    pub health: Option<f64>,
    pub cycles: Option<u64>,
}

impl From<&SmartDisk> for DriveRec {
    fn from(d: &SmartDisk) -> Self {
        DriveRec { serial: d.serial.clone(), model: d.model.clone(), hours: d.power_on_hours, reallocated: d.reallocated_sectors, pending: d.pending_sectors, uncorrectable: d.uncorrectable_sectors, used: d.percentage_used, media_errors: d.media_errors, temp: d.temperature_c }
    }
}

impl From<&BatteryInfo> for BatRec {
    fn from(b: &BatteryInfo) -> Self {
        BatRec { design_mwh: b.design_mwh, full_mwh: b.full_mwh, health: b.health_percent, cycles: b.cycles }
    }
}

fn grew(prev: Option<u64>, now: Option<u64>) -> Option<u64> {
    match (prev, now) {
        (Some(p), Some(n)) if n > p => Some(n - p),
        _ => None,
    }
}

/// Compare one drive with its reading from the previous visit.
pub fn compare_drive(prev: &DriveRec, now: &DriveRec, since: &str) -> Vec<Finding> {
    let mut v = Vec::new();
    let name = if now.model.is_empty() { now.serial.clone() } else { now.model.clone() };
    let mut growth = |label: &str, p: Option<u64>, n: Option<u64>, what: &str| {
        if let Some(d) = grew(p, n) {
            v.push(
                Finding::bad(format!("{name}: {label} increased"), format!("{label} went from {} to {} since {since} (+{d}). {what}", p.unwrap_or(0), n.unwrap_or(0)))
                    .advice("A count that keeps growing means the drive is deteriorating. Back up now and plan to replace it.")
                    .page("DiskSmart")
                    .guide("disk-failing"),
            );
        }
    };
    growth("Reallocated sectors", prev.reallocated, now.reallocated, "The drive is replacing damaged areas.");
    growth("Pending sectors", prev.pending, now.pending, "Areas the drive cannot read reliably.");
    growth("Uncorrectable sectors", prev.uncorrectable, now.uncorrectable, "Data that could not be recovered.");
    growth("Media errors", prev.media_errors, now.media_errors, "The SSD reported data errors.");
    if let (Some(p), Some(n)) = (prev.used, now.used) {
        if n >= p + 5 {
            v.push(Finding::warn(format!("{name}: wear is climbing"), format!("Used life went from {p}% to {n}% since {since}.")).advice("Check what is writing so much (Processes & disk I/O) and plan a replacement before it reaches 100%.").page("SysProcs"));
        }
    }
    if v.is_empty() {
        let hours = match (prev.hours, now.hours) {
            (Some(p), Some(n)) if n >= p => format!(" ({} more hours powered on)", n - p),
            _ => String::new(),
        };
        v.push(Finding::ok(format!("{name}: no change"), format!("Error counts are unchanged since {since}{hours}.")));
    }
    v
}

pub fn compare_battery(prev: &BatRec, now: &BatRec, since: &str) -> Vec<Finding> {
    let mut v = Vec::new();
    match (prev.health, now.health) {
        (Some(p), Some(n)) if p - n >= 3.0 => v.push(
            Finding::warn("Battery capacity is falling", format!("Full-charge capacity went from {p:.0}% to {n:.0}% of new since {since}.")).advice("A fast fall points to a worn battery. Plan a replacement if the runtime is no longer enough.").page("SysBattery").guide("battery"),
        ),
        (Some(p), Some(n)) => v.push(Finding::ok("Battery capacity", format!("{n:.0}% of new, was {p:.0}% on {since}."))),
        _ => {}
    }
    if let Some(n) = now.health {
        if n < 60.0 {
            v.push(Finding::warn("Battery is worn", format!("It holds {n:.0}% of its original capacity.")).advice("Under about 60% most laptops give far less runtime. Consider a new battery.").page("SysBattery"));
        }
    }
    v
}

fn recs<T: for<'a> Deserialize<'a>>(entries: &[Entry]) -> Vec<(String, u64, Vec<T>)> {
    entries.iter().filter_map(|e| serde_json::from_value(e.data.clone()).ok().map(|d| (e.time.clone(), e.unix, d))).collect()
}

/// The pure part: record `now` against `dir` and judge it against the previous visit.
pub fn run_in(dir: &Path, drives: &[DriveRec], battery: Option<&BatRec>, unix: u64) -> (Vec<Finding>, Vec<Table>, Vec<Series>) {
    let mut findings = Vec::new();
    let mut tables = Vec::new();
    let mut series = Vec::new();

    let prev_entries = store::load_in(dir, "drives");
    let prev: Vec<(String, u64, Vec<DriveRec>)> = recs(&prev_entries);
    let last = prev.last();
    for d in drives {
        match last.and_then(|(t, _, list)| list.iter().find(|x| !d.serial.is_empty() && x.serial == d.serial).map(|x| (t, x))) {
            Some((since, p)) => findings.extend(compare_drive(p, d, since)),
            None => findings.push(Finding::info(format!("{}: first reading", if d.model.is_empty() { &d.serial } else { &d.model }), "Saved on this stick. Trends show from the next visit to this PC.")),
        }
    }
    // Do not log twice within an hour (opening the page repeatedly is not a new visit).
    if !drives.is_empty() && last.map(|(_, u, _)| unix.saturating_sub(*u) > 3600).unwrap_or(true) {
        let _ = store::append_in(dir, "drives", serde_json::to_value(drives).unwrap_or_default(), unix);
    }

    let mut t = Table::new("Drive readings over time", &["Visit", "Drive", "Hours on", "Reallocated", "Pending", "Wear used"]);
    for (time, _, list) in prev.iter().rev().take(6) {
        for d in list {
            t.rows.push(vec![time.clone(), d.model.clone(), opt(d.hours), opt(d.reallocated), opt(d.pending), d.used.map(|u| format!("{u}%")).unwrap_or_default()]);
        }
    }
    if !t.rows.is_empty() {
        tables.push(t);
    }

    if let Some(b) = battery {
        let bprev: Vec<(String, u64, BatRec)> = store::load_in(dir, "battery").iter().filter_map(|e| serde_json::from_value(e.data.clone()).ok().map(|d| (e.time.clone(), e.unix, d))).collect();
        match bprev.last() {
            Some((since, _, p)) => findings.extend(compare_battery(p, b, since)),
            None => findings.extend(compare_battery(&BatRec::default(), b, "")),
        }
        if bprev.is_empty() {
            findings.push(Finding::info("Battery: first reading", "Saved on this stick. Trends show from the next visit."));
        }
        if b.health.is_some() && bprev.last().map(|(_, u, _)| unix.saturating_sub(*u) > 3600).unwrap_or(true) {
            let _ = store::append_in(dir, "battery", serde_json::to_value(b).unwrap_or_default(), unix);
        }
        let mut values: Vec<f32> = bprev.iter().filter_map(|(_, _, r)| r.health.map(|h| h as f32)).collect();
        if let Some(h) = b.health {
            values.push(h as f32);
        }
        if values.len() >= 2 {
            series.push(Series { name: "Battery capacity".into(), unit: "% of new".into(), values, max: 100.0 });
        }
    }
    (findings, tables, series)
}

fn opt(v: Option<u64>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

pub fn report(_p: &Progress) -> Result<ToolReport, String> {
    let mut r = ToolReport::new("Drive & battery trends");
    let disks = smart::read_all();
    let mut drives = Vec::new();
    match &disks {
        Ok(list) => {
            for d in list {
                drives.push(DriveRec::from(d));
                if d.verdict == Verdict::Failing {
                    r.findings.push(Finding::bad(format!("{}: SMART says the drive is failing", d.model), "The drive's own health check failed.").advice("Back up now and replace the drive.").page("DiskSmart").guide("disk-failing"));
                }
            }
        }
        Err(e) => r.findings.push(Finding::unknown("Drive health", format!("{e} Drive trends need smartctl (smartmontools): put smartctl.exe next to Kitbag or in a tools folder beside it."))),
    }
    let battery_info = battery::read().ok().filter(|b| b.present);
    let bat = battery_info.as_ref().map(BatRec::from);
    let (f, t, s) = run_in(&store::machine_dir(), &drives, bat.as_ref(), crate::timefmt::now_unix());
    r.findings.extend(f);
    r.tables.extend(t);
    r.series.extend(s);
    r.notes.push(format!("Readings are saved in {}. Run this each time you work on the PC; it never sends anything anywhere.", store::machine_dir().display()));
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Severity;

    fn drive(realloc: u64, hours: u64) -> DriveRec {
        DriveRec { serial: "S1".into(), model: "Disk A".into(), hours: Some(hours), reallocated: Some(realloc), pending: Some(0), uncorrectable: Some(0), used: None, media_errors: None, temp: Some(35) }
    }

    #[test]
    fn growing_counts_are_a_problem() {
        let v = compare_drive(&drive(2, 1000), &drive(9, 1200), "2026-11-01");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].severity, Severity::Bad);
        assert!(v[0].detail.contains("+7"));
    }

    #[test]
    fn a_stable_nonzero_count_is_fine() {
        let v = compare_drive(&drive(5, 1000), &drive(5, 1100), "2026-11-01");
        assert_eq!(v[0].severity, Severity::Ok);
        assert!(v[0].detail.contains("100 more hours"));
    }

    #[test]
    fn nvme_wear_jump_warns() {
        let mut a = drive(0, 1);
        a.used = Some(10);
        let mut b = a.clone();
        b.used = Some(16);
        assert_eq!(compare_drive(&a, &b, "x")[0].severity, Severity::Warn);
    }

    #[test]
    fn battery_falling_and_worn() {
        let p = BatRec { health: Some(90.0), ..Default::default() };
        let n = BatRec { health: Some(55.0), ..Default::default() };
        let v = compare_battery(&p, &n, "2026-11-01");
        assert!(v.iter().any(|f| f.title == "Battery capacity is falling"));
        assert!(v.iter().any(|f| f.title == "Battery is worn"));
        assert_eq!(compare_battery(&BatRec { health: Some(80.0), ..Default::default() }, &BatRec { health: Some(79.0), ..Default::default() }, "x")[0].severity, Severity::Ok);
    }

    #[test]
    fn first_visit_saves_then_second_compares() {
        let dir = tempfile::tempdir().unwrap();
        let (f1, _, _) = run_in(dir.path(), &[drive(0, 100)], None, 1_796_200_000);
        assert!(f1.iter().any(|f| f.title.contains("first reading")));
        // Within an hour: nothing new is stored.
        let _ = run_in(dir.path(), &[drive(0, 100)], None, 1_796_200_100);
        assert_eq!(store::load_in(dir.path(), "drives").len(), 1);
        // A day later with more bad sectors.
        let (f2, t, _) = run_in(dir.path(), &[drive(4, 124)], None, 1_796_290_000);
        assert!(f2.iter().any(|f| f.severity == Severity::Bad));
        assert!(!t.is_empty());
        assert_eq!(store::load_in(dir.path(), "drives").len(), 2);
    }

    #[test]
    fn a_different_drive_is_a_first_reading() {
        let dir = tempfile::tempdir().unwrap();
        run_in(dir.path(), &[drive(0, 100)], None, 1_796_200_000);
        let mut other = drive(0, 5);
        other.serial = "S2".into();
        let (f, _, _) = run_in(dir.path(), &[other], None, 1_796_300_000);
        assert!(f[0].title.contains("first reading"));
    }

    #[test]
    fn battery_history_makes_a_graph() {
        let dir = tempfile::tempdir().unwrap();
        let b1 = BatRec { health: Some(88.0), design_mwh: Some(50000), full_mwh: Some(44000), cycles: Some(300) };
        run_in(dir.path(), &[], Some(&b1), 1_796_200_000);
        let b2 = BatRec { health: Some(85.0), ..b1.clone() };
        let (_, _, s) = run_in(dir.path(), &[], Some(&b2), 1_796_300_000);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].values, vec![88.0, 85.0]);
    }
}
