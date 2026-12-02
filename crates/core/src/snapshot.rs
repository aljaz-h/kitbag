//! Before and after: save what a PC looks like, change something, save it again, and see
//! exactly what changed. Handy proof for the customer ("start-up programs went from 41 to
//! 12") and a safety net ("what did that installer change?").
//!
//! A snapshot is a small JSON file in this PC's folder (see `store`): a few numbers (free
//! space, error counts, start-up count ...) and several lists (installed programs, start-up
//! programs, drivers, Windows updates, devices with errors, stopped automatic services,
//! security checks, error sources). The comparison is a pure function of two snapshots.

use crate::diag::{Finding, Severity, Table, ToolReport};
use crate::healthreport::with_timeout;
use crate::{store, timefmt};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Metric {
    pub text: String,
    /// The value as a number, for metrics where a rise or fall means better or worse.
    pub num: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Snapshot {
    pub schema: u32,
    pub label: String,
    pub unix: u64,
    pub time: String,
    pub machine: String,
    pub metrics: BTreeMap<String, Metric>,
    /// list name -> (item key -> detail such as a version)
    pub lists: BTreeMap<String, BTreeMap<String, String>>,
    /// Parts that could not be read, so a missing list is not mistaken for an empty one.
    pub skipped: Vec<String>,
}

impl Snapshot {
    pub fn new(label: &str, unix: u64) -> Self {
        Snapshot {
            schema: SCHEMA,
            label: label.into(),
            unix,
            time: timefmt::display(unix),
            machine: store::hostname(),
            ..Default::default()
        }
    }
    pub fn text(&mut self, name: &str, value: impl Into<String>) {
        self.metrics.insert(
            name.into(),
            Metric {
                text: value.into(),
                num: None,
            },
        );
    }
    pub fn number(&mut self, name: &str, value: f64, text: impl Into<String>) {
        self.metrics.insert(
            name.into(),
            Metric {
                text: text.into(),
                num: Some(value),
            },
        );
    }
    pub fn list(&mut self, name: &str, items: impl IntoIterator<Item = (String, String)>) {
        self.lists.insert(name.into(), items.into_iter().collect());
    }
}

/// +1: a higher number is better, -1: lower is better.
fn direction(metric: &str) -> Option<i8> {
    match metric {
        "Free space on the Windows drive (GB)" | "Battery capacity (% of new)" => Some(1),
        "Start-up programs"
        | "Automatic services that are stopped"
        | "Error events in the last 24 hours"
        | "Devices with errors"
        | "Security checks needing attention"
        | "Memory in use (%)" => Some(-1),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListChange {
    pub name: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// (item, before, after)
    pub changed: Vec<(String, String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetricChange {
    pub name: String,
    pub before: String,
    pub after: String,
    /// Some(true) improved, Some(false) got worse, None neutral or unknown.
    pub better: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Diff {
    pub before: String,
    pub after: String,
    pub metrics: Vec<MetricChange>,
    pub lists: Vec<ListChange>,
    pub notes: Vec<String>,
}

pub fn diff(a: &Snapshot, b: &Snapshot) -> Diff {
    let mut d = Diff {
        before: format!("{} ({})", a.label, a.time),
        after: format!("{} ({})", b.label, b.time),
        ..Default::default()
    };
    if a.machine != b.machine {
        d.notes.push(format!(
            "These snapshots are from different PCs ({} and {}).",
            a.machine, b.machine
        ));
    }
    for (name, m) in &b.metrics {
        if let Some(prev) = a.metrics.get(name) {
            if prev.text != m.text {
                let better = match (prev.num, m.num, direction(name)) {
                    (Some(p), Some(n), Some(dir)) if (n - p).abs() > f64::EPSILON => {
                        Some((n - p) * dir as f64 > 0.0)
                    }
                    _ => None,
                };
                d.metrics.push(MetricChange {
                    name: name.clone(),
                    before: prev.text.clone(),
                    after: m.text.clone(),
                    better,
                });
            }
        }
    }
    for (name, after) in &b.lists {
        let skipped = a.skipped.contains(name) || b.skipped.contains(name);
        let Some(before) = a.lists.get(name) else {
            continue;
        };
        if skipped {
            d.notes.push(format!(
                "\"{name}\" could not be read in one of the snapshots, so it is not compared."
            ));
            continue;
        }
        let mut c = ListChange {
            name: name.clone(),
            added: vec![],
            removed: vec![],
            changed: vec![],
        };
        for (k, v) in after {
            match before.get(k) {
                None => c.added.push(if v.is_empty() {
                    k.clone()
                } else {
                    format!("{k} ({v})")
                }),
                Some(old) if old != v => c.changed.push((k.clone(), old.clone(), v.clone())),
                _ => {}
            }
        }
        for (k, v) in before {
            if !after.contains_key(k) {
                c.removed.push(if v.is_empty() {
                    k.clone()
                } else {
                    format!("{k} ({v})")
                });
            }
        }
        if !(c.added.is_empty() && c.removed.is_empty() && c.changed.is_empty()) {
            d.lists.push(c);
        }
    }
    d
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.metrics.is_empty() && self.lists.is_empty()
    }

    pub fn to_report(&self) -> ToolReport {
        let mut r = ToolReport::new("Before and after");
        r.notes = self.notes.clone();
        r.notes
            .push(format!("Before: {}. After: {}.", self.before, self.after));
        if self.is_empty() {
            r.summary = "Nothing changed between the two snapshots.".into();
            r.findings.push(Finding::info(
                "No changes",
                "Every number and list is the same.",
            ));
            return r;
        }
        for m in &self.metrics {
            let (sev, how) = match m.better {
                Some(true) => (Severity::Ok, "improved"),
                Some(false) => (Severity::Warn, "got worse"),
                None => (Severity::Info, "changed"),
            };
            r.findings.push(Finding::new(
                sev,
                format!("{} {how}", m.name),
                format!("{} -> {}", m.before, m.after),
            ));
        }
        for l in &self.lists {
            let mut parts = vec![];
            if !l.added.is_empty() {
                parts.push(format!("{} added", l.added.len()));
            }
            if !l.removed.is_empty() {
                parts.push(format!("{} removed", l.removed.len()));
            }
            if !l.changed.is_empty() {
                parts.push(format!("{} changed", l.changed.len()));
            }
            r.findings
                .push(Finding::info(l.name.clone(), parts.join(", ")));
            let mut t = Table::new(&l.name, &["Change", "Item", "Detail"]);
            for a in &l.added {
                t.rows.push(vec!["added".into(), a.clone(), String::new()]);
            }
            for a in &l.removed {
                t.rows
                    .push(vec!["removed".into(), a.clone(), String::new()]);
            }
            for (k, was, now) in &l.changed {
                t.rows
                    .push(vec!["changed".into(), k.clone(), format!("{was} -> {now}")]);
            }
            r.tables.push(t);
        }
        let better = self
            .metrics
            .iter()
            .filter(|m| m.better == Some(true))
            .count();
        let worse = self
            .metrics
            .iter()
            .filter(|m| m.better == Some(false))
            .count();
        r.summary = format!(
            "{} number(s) changed ({better} better, {worse} worse) and {} list(s) differ.",
            self.metrics.len(),
            self.lists.len()
        );
        r
    }
}

// ------------------------------------------------------------------ taking one

const EXTRA_SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
$hot=@(Get-HotFix|ForEach-Object{[string]$_.HotFixID})
[pscustomobject]@{Hotfixes=@($hot)}|ConvertTo-Json -Compress"#;

fn gb(bytes: u64) -> f64 {
    (bytes as f64 / 1_073_741_824.0 * 10.0).round() / 10.0
}

pub fn take(label: &str) -> Snapshot {
    let mut s = Snapshot::new(label, timefmt::now_unix());
    let t = 60;
    let programs = std::thread::spawn(move || with_timeout(t, crate::software::installed));
    let startup = std::thread::spawn(move || with_timeout(t, crate::startup::list));
    let services = std::thread::spawn(move || with_timeout(t, crate::services::list));
    let events = std::thread::spawn(move || with_timeout(t, || crate::eventlog::recent_errors(1)));
    let security = std::thread::spawn(move || with_timeout(t, crate::security::run));
    let devices = std::thread::spawn(move || with_timeout(t, crate::devices::scan));
    let hotfixes =
        std::thread::spawn(move || with_timeout(t, || crate::diag::ps_timeout(EXTRA_SCRIPT, 50)));
    let drivers = std::thread::spawn(move || {
        with_timeout(t, || {
            crate::diag::ps_timeout(crate::drivers::SCRIPT, 50)
                .and_then(|j| crate::drivers::parse(&j))
        })
    });
    let battery = std::thread::spawn(move || with_timeout(t, crate::battery::read));

    let sum = crate::system::summary();
    s.text("Operating system", sum.os.clone());
    if sum.ram_total_bytes > 0 {
        let pct = sum.ram_used_bytes as f64 * 100.0 / sum.ram_total_bytes as f64;
        s.number("Memory in use (%)", pct.round(), format!("{pct:.0}%"));
    }
    let sysdrive = std::env::var("SystemDrive").unwrap_or_else(|_| {
        if cfg!(windows) {
            "C:".into()
        } else {
            "/".into()
        }
    });
    if let Some(d) = sum.disks.iter().find(|d| {
        d.mount
            .trim_end_matches(['\\', '/'])
            .eq_ignore_ascii_case(sysdrive.trim_end_matches(['\\', '/']))
            || (!cfg!(windows) && d.mount == "/")
    }) {
        s.number(
            "Free space on the Windows drive (GB)",
            gb(d.free_bytes),
            format!("{:.1} GB", gb(d.free_bytes)),
        );
    }

    let skip = |s: &mut Snapshot, what: &str| s.skipped.push(what.to_string());
    match programs.join().ok().flatten() {
        Some(Ok(p)) => s.list(
            "Installed programs",
            p.into_iter().map(|x| (x.name, x.version)),
        ),
        _ => skip(&mut s, "Installed programs"),
    }
    match startup.join().ok().flatten() {
        Some(Ok(p)) => {
            s.number("Start-up programs", p.len() as f64, p.len().to_string());
            s.list(
                "Start-up programs",
                p.into_iter().map(|x| (x.name, x.command)),
            );
        }
        _ => skip(&mut s, "Start-up programs"),
    }
    match services.join().ok().flatten() {
        Some(Ok(v)) => {
            let stopped: Vec<(String, String)> = v
                .into_iter()
                .filter(|x| x.problem)
                .map(|x| (x.display_name, x.state))
                .collect();
            s.number(
                "Automatic services that are stopped",
                stopped.len() as f64,
                stopped.len().to_string(),
            );
            s.list("Automatic services that are stopped", stopped);
        }
        _ => skip(&mut s, "Automatic services that are stopped"),
    }
    match events.join().ok().flatten() {
        Some(Ok(v)) => {
            s.number(
                "Error events in the last 24 hours",
                v.len() as f64,
                v.len().to_string(),
            );
            s.list(
                "Error sources in the last 24 hours",
                crate::eventlog::group_events(&v).into_iter().map(|g| {
                    (
                        format!("{} #{}", g.provider, g.id),
                        format!("{} times", g.count),
                    )
                }),
            );
        }
        _ => skip(&mut s, "Error sources in the last 24 hours"),
    }
    match security.join().ok().flatten() {
        Some(Ok(v)) => {
            let bad = v
                .iter()
                .filter(|c| {
                    matches!(
                        c.status,
                        crate::security::Status::Bad | crate::security::Status::Warning
                    )
                })
                .count();
            s.number(
                "Security checks needing attention",
                bad as f64,
                bad.to_string(),
            );
            s.list(
                "Security checks",
                v.into_iter().map(|c| (c.name, format!("{:?}", c.status))),
            );
        }
        _ => skip(&mut s, "Security checks"),
    }
    match devices.join().ok().flatten() {
        Some(Ok(d)) => {
            s.number(
                "Devices with errors",
                d.problems.len() as f64,
                d.problems.len().to_string(),
            );
            s.list(
                "Devices with errors",
                d.problems
                    .into_iter()
                    .map(|p| (p.name, format!("code {}", p.code))),
            );
        }
        _ => skip(&mut s, "Devices with errors"),
    }
    match hotfixes.join().ok().flatten() {
        Some(Ok(j)) => {
            let ids =
                serde_json::from_str::<serde_json::Value>(j.trim().trim_start_matches('\u{feff}'))
                    .ok()
                    .and_then(|v| v.get("Hotfixes").cloned())
                    .map(|h| match h {
                        serde_json::Value::Array(a) => a
                            .into_iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect::<Vec<_>>(),
                        serde_json::Value::String(x) => vec![x],
                        _ => vec![],
                    });
            match ids {
                Some(ids) => s.list(
                    "Windows updates installed",
                    ids.into_iter().map(|i| (i, String::new())),
                ),
                None => skip(&mut s, "Windows updates installed"),
            }
        }
        _ => skip(&mut s, "Windows updates installed"),
    }
    match drivers.join().ok().flatten() {
        Some(Ok(d)) => s.list(
            "Drivers",
            d.into_iter()
                .filter(|x| !x.is_inbox())
                .map(|x| (x.device, x.version)),
        ),
        _ => skip(&mut s, "Drivers"),
    }
    if let Some(Ok(b)) = battery.join().ok().flatten() {
        if let (true, Some(h)) = (b.present, b.health_percent) {
            s.number("Battery capacity (% of new)", h.round(), format!("{h:.0}%"));
        }
    }
    if cfg!(windows) {
        if let Ok(cfg) = crate::diag::ps_timeout(crate::connect::SCRIPT, 30)
            .and_then(|j| crate::connect::parse_config(&j))
        {
            if let Some(ip) = cfg.ip {
                s.text("IP address", ip);
            }
            if let Some(g) = cfg.gateway {
                s.text("Router", g);
            }
            if !cfg.dns_servers.is_empty() {
                s.text("DNS servers", cfg.dns_servers.join(", "));
            }
        }
    }
    s
}

// ------------------------------------------------------------------ saving

pub fn save_in(dir: &Path, s: &Snapshot) -> Result<PathBuf, String> {
    store::save_snapshot_in(
        dir,
        &s.label,
        &serde_json::to_string_pretty(s).map_err(|e| e.to_string())?,
        s.unix,
    )
}

pub fn load(path: &Path) -> Result<Snapshot, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let s: Snapshot = serde_json::from_str(&text)
        .map_err(|e| format!("{} is not a Kitbag snapshot: {e}", path.display()))?;
    if s.schema != SCHEMA {
        return Err(format!(
            "{} was made by a different version of Kitbag (format {}).",
            path.display(),
            s.schema
        ));
    }
    Ok(s)
}

/// Saved snapshots of this PC, newest first, as (label, time, path).
pub fn list_in(dir: &Path) -> Vec<(String, String, PathBuf)> {
    store::list_snapshots_in(dir)
        .into_iter()
        .filter_map(|p| load(&p).ok().map(|s| (s.label, s.time, p)))
        .collect()
}

pub fn save(s: &Snapshot) -> Result<PathBuf, String> {
    let path = save_in(&store::machine_dir(), s)?;
    crate::audit::record(
        "snapshot",
        &format!("saved snapshot \"{}\"", s.label),
        "saved",
    );
    Ok(path)
}

pub fn list() -> Vec<(String, String, PathBuf)> {
    list_in(&store::machine_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(label: &str, unix: u64) -> Snapshot {
        Snapshot::new(label, unix)
    }

    #[test]
    fn identical_snapshots_have_no_diff() {
        let mut a = snap("a", 1_796_200_000);
        a.number("Start-up programs", 12.0, "12");
        a.list(
            "Installed programs",
            [("Chrome".to_string(), "1".to_string())],
        );
        let d = diff(&a, &a.clone());
        assert!(d.is_empty());
        assert_eq!(
            d.to_report().summary,
            "Nothing changed between the two snapshots."
        );
    }

    #[test]
    fn numbers_get_better_or_worse_by_direction() {
        let mut a = snap("before", 1_796_200_000);
        a.number("Start-up programs", 41.0, "41");
        a.number("Free space on the Windows drive (GB)", 10.0, "10.0 GB");
        a.number("Devices with errors", 0.0, "0");
        a.text("Router", "10.0.0.1");
        let mut b = snap("after", 1_796_300_000);
        b.machine = a.machine.clone();
        b.number("Start-up programs", 12.0, "12");
        b.number("Free space on the Windows drive (GB)", 8.0, "8.0 GB");
        b.number("Devices with errors", 2.0, "2");
        b.text("Router", "10.0.0.254");
        let d = diff(&a, &b);
        let get = |n: &str| d.metrics.iter().find(|m| m.name == n).unwrap();
        assert_eq!(get("Start-up programs").better, Some(true));
        assert_eq!(
            get("Free space on the Windows drive (GB)").better,
            Some(false)
        );
        assert_eq!(get("Devices with errors").better, Some(false));
        assert_eq!(get("Router").better, None);
        let r = d.to_report();
        assert!(r.summary.contains("1 better, 2 worse"));
    }

    #[test]
    fn lists_show_added_removed_and_changed() {
        let mut a = snap("a", 1);
        a.list(
            "Installed programs",
            [
                ("Chrome".into(), "1".into()),
                ("OldTool".into(), "3".into()),
                ("Zoom".into(), "5.1".into()),
            ],
        );
        let mut b = snap("b", 2);
        b.list(
            "Installed programs",
            [
                ("Chrome".into(), "1".into()),
                ("NewTool".into(), "2".into()),
                ("Zoom".into(), "5.2".into()),
            ],
        );
        let d = diff(&a, &b);
        let l = &d.lists[0];
        assert_eq!(l.added, vec!["NewTool (2)"]);
        assert_eq!(l.removed, vec!["OldTool (3)"]);
        assert_eq!(
            l.changed,
            vec![("Zoom".to_string(), "5.1".to_string(), "5.2".to_string())]
        );
        let r = d.to_report();
        assert_eq!(r.tables[0].rows.len(), 3);
    }

    #[test]
    fn an_unreadable_list_is_not_reported_as_everything_removed() {
        let mut a = snap("a", 1);
        a.list("Drivers", [("GPU".into(), "1".into())]);
        let mut b = snap("b", 2);
        b.list("Drivers", std::iter::empty());
        b.skipped.push("Drivers".into());
        let d = diff(&a, &b);
        assert!(d.lists.is_empty());
        assert!(d.notes.iter().any(|n| n.contains("could not be read")));
    }

    #[test]
    fn different_machines_are_flagged() {
        let a = snap("a", 1);
        let mut b = snap("b", 2);
        b.machine = "OTHER-PC".into();
        assert!(diff(&a, &b)
            .notes
            .iter()
            .any(|n| n.contains("different PCs")));
    }

    #[test]
    fn save_load_list_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = snap("before repair", 1_796_200_000);
        s.number("Start-up programs", 3.0, "3");
        let path = save_in(dir.path(), &s).unwrap();
        assert_eq!(load(&path).unwrap(), s);
        let l = list_in(dir.path());
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].0, "before repair");
        std::fs::write(dir.path().join("snapshots").join("zz-bad.json"), "not json").unwrap();
        assert_eq!(list_in(dir.path()).len(), 1, "bad files are skipped");
        std::fs::write(&path, r#"{"schema":99,"label":"x","unix":0,"time":"","machine":"","metrics":{},"lists":{},"skipped":[]}"#).unwrap();
        assert!(load(&path).unwrap_err().contains("different version"));
    }
}
