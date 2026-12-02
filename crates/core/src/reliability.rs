//! Reliability history: the data behind Windows' Reliability Monitor, shown as a day-by-day
//! list of what failed and what was installed, so you can see what changed before a problem.

use crate::diag::{Finding, Table, ToolReport};
use crate::disk::Progress;
use crate::platform::{json_items, jstr};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Failure,
    Install,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// "2026-11-20 09:15"
    pub time: String,
    pub source: String,
    pub id: u64,
    pub product: String,
    pub kind: Kind,
}

impl Record {
    pub fn day(&self) -> &str {
        self.time.get(..10).unwrap_or(&self.time)
    }
}

/// What a record means, from its source and event id (never from its translated text).
pub fn classify(source: &str, id: u64) -> Kind {
    match (source, id) {
        ("Application Error", 1000)
        | ("Application Hang", 1002)
        | ("Windows Error Reporting", 1001)
        | ("Microsoft-Windows-WER-SystemErrorReporting", 1001)
        | ("Microsoft-Windows-Kernel-Power", 41)
        | ("EventLog", 6008)
        | ("MsiInstaller", 11708)
        | ("MsiInstaller", 11729)
        | ("Microsoft-Windows-WindowsUpdateClient", 20) => Kind::Failure,
        ("MsiInstaller", 11707) | ("MsiInstaller", 11724) | ("MsiInstaller", 1033) | ("Microsoft-Windows-WindowsUpdateClient", 19) => Kind::Install,
        _ => Kind::Other,
    }
}

pub fn parse(json: &str) -> Result<Vec<Record>, String> {
    let mut v: Vec<Record> = json_items(json)?
        .iter()
        .map(|r| {
            let source = jstr(r, "Source");
            let id = r.get("Id").and_then(|x| x.as_u64()).unwrap_or(0);
            Record { time: jstr(r, "Time").replace('T', " ").chars().take(16).collect(), kind: classify(&source, id), source, id, product: jstr(r, "Product") }
        })
        .filter(|r| !r.time.is_empty())
        .collect();
    v.sort_by(|a, b| b.time.cmp(&a.time));
    Ok(v)
}

fn day_number(day: &str) -> Option<i64> {
    let mut it = day.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    // days since a fixed point; exact enough to compare a few days apart
    Some(y * 372 + (m - 1) * 31 + d)
}

pub fn judge(records: &[Record]) -> Vec<Finding> {
    let mut v = Vec::new();
    let fails: Vec<&Record> = records.iter().filter(|r| r.kind == Kind::Failure).collect();
    let installs: Vec<&Record> = records.iter().filter(|r| r.kind == Kind::Install).collect();

    let mut by_product: BTreeMap<&str, Vec<&Record>> = BTreeMap::new();
    for r in &fails {
        if !r.product.is_empty() {
            by_product.entry(r.product.as_str()).or_default().push(r);
        }
    }
    let mut ranked: Vec<_> = by_product.iter().filter(|(_, l)| l.len() >= 2).collect();
    ranked.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    for (product, list) in ranked.into_iter().take(5) {
        let first = list.iter().map(|r| r.day()).min().unwrap_or("");
        let fnum = day_number(first);
        let culprit = installs.iter().filter(|i| i.product != **product).filter(|i| matches!((day_number(i.day()), fnum), (Some(a), Some(b)) if a <= b && b - a <= 3)).max_by_key(|i| i.time.clone());
        let mut detail = format!("{} failures, the first on {first}.", list.len());
        let mut f = Finding::warn(format!("{product} keeps failing"), String::new());
        if let Some(c) = culprit {
            detail.push_str(&format!(" The first one came within three days of \"{}\" being installed or updated on {}.", c.product, c.day()));
            f = f.advice(format!("If the timing fits, undo or update \"{}\" and see if the failures stop.", c.product));
        } else {
            f = f.advice("Update or repair this program. If it is a Windows component, run sfc /scannow.");
        }
        f.detail = detail;
        v.push(f);
    }

    let mut per_day: BTreeMap<&str, usize> = BTreeMap::new();
    for r in &fails {
        *per_day.entry(r.day()).or_default() += 1;
    }
    if let Some((day, n)) = per_day.iter().max_by_key(|(_, n)| **n) {
        if *n >= 5 {
            v.push(Finding::warn("A bad day", format!("{n} failures on {day}.")).advice("Look at what was installed or changed on that day and the day before."));
        }
    }

    if fails.is_empty() {
        v.push(Finding::ok("Failures", "None recorded in the period."));
    } else if v.is_empty() {
        v.push(Finding::info("Failures", format!("{} failure(s) recorded, no pattern.", fails.len())));
    }
    if !installs.is_empty() {
        v.push(Finding::info("Installs and updates", format!("{} recorded, the latest on {}.", installs.len(), installs.iter().map(|r| r.day()).max().unwrap_or(""))));
    }
    v
}

pub fn day_table(records: &[Record]) -> Table {
    let mut t = Table::new("Day by day (newest first)", &["Day", "Failed", "Installed or updated", "What"]);
    let mut days: BTreeMap<&str, (usize, usize, Vec<String>)> = BTreeMap::new();
    for r in records.iter().filter(|r| r.kind != Kind::Other) {
        let e = days.entry(r.day()).or_default();
        match r.kind {
            Kind::Failure => e.0 += 1,
            _ => e.1 += 1,
        }
        if !r.product.is_empty() && !e.2.contains(&r.product) && e.2.len() < 4 {
            e.2.push(r.product.clone());
        }
    }
    for (day, (f, i, what)) in days.iter().rev() {
        t.rows.push(vec![day.to_string(), f.to_string(), i.to_string(), what.join(", ")]);
    }
    t
}

const SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
$st=(Get-Date).AddDays(-30)
@(Get-CimInstance Win32_ReliabilityRecords|Where-Object{$_.TimeGenerated -gt $st}|Sort-Object TimeGenerated -Descending|Select-Object -First 400|ForEach-Object{[pscustomobject]@{Time=$_.TimeGenerated.ToString('s');Source=[string]$_.SourceName;Id=[uint64]$_.EventIdentifier;Product=[string]$_.ProductName}})|ConvertTo-Json -Compress"#;

pub fn report(_p: &Progress) -> Result<ToolReport, String> {
    if !cfg!(windows) {
        return crate::diag::windows_only();
    }
    let records = parse(&crate::diag::ps_timeout(SCRIPT, 60)?)?;
    let mut r = ToolReport::new("Reliability history");
    if records.is_empty() {
        r.findings.push(Finding::unknown("Reliability records", "Windows returned none. The reliability data is switched off on some PCs (the RAC task) or the history is new."));
        return Ok(r);
    }
    r.findings = judge(&records);
    r.tables.push(day_table(&records));
    r.notes.push("Covers the last 30 days of the data Windows keeps for Reliability Monitor.".into());
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Severity;

    fn rec(time: &str, source: &str, id: u64, product: &str) -> Record {
        Record { time: time.into(), source: source.into(), id, product: product.into(), kind: classify(source, id) }
    }

    #[test]
    fn classifies_by_source_and_id() {
        assert_eq!(classify("Application Error", 1000), Kind::Failure);
        assert_eq!(classify("MsiInstaller", 11707), Kind::Install);
        assert_eq!(classify("Microsoft-Windows-WindowsUpdateClient", 20), Kind::Failure);
        assert_eq!(classify("Something", 1), Kind::Other);
    }

    #[test]
    fn links_a_failure_to_a_recent_install() {
        let rs = vec![
            rec("2026-11-18 10:00", "MsiInstaller", 11707, "Acme Printer Suite"),
            rec("2026-11-19 09:00", "Application Error", 1000, "outlook.exe"),
            rec("2026-11-20 09:00", "Application Error", 1000, "outlook.exe"),
        ];
        let v = judge(&rs);
        let f = v.iter().find(|f| f.title == "outlook.exe keeps failing").unwrap();
        assert_eq!(f.severity, Severity::Warn);
        assert!(f.detail.contains("Acme Printer Suite"));
        assert!(f.advice.as_deref().unwrap().contains("Acme Printer Suite"));
    }

    #[test]
    fn an_install_after_the_failure_is_not_blamed() {
        let rs = vec![
            rec("2026-11-10 10:00", "Application Error", 1000, "a.exe"),
            rec("2026-11-11 10:00", "Application Error", 1000, "a.exe"),
            rec("2026-11-15 10:00", "MsiInstaller", 11707, "Later Thing"),
        ];
        let v = judge(&rs);
        assert!(!v.iter().any(|f| f.detail.contains("Later Thing") && f.title.contains("keeps failing")));
    }

    #[test]
    fn no_failures_is_ok() {
        let v = judge(&[rec("2026-11-10 10:00", "MsiInstaller", 11707, "X")]);
        assert!(v.iter().any(|f| f.severity == Severity::Ok));
    }

    #[test]
    fn parses_and_builds_day_table() {
        let j = r#"[{"Time":"2026-11-20T09:15:02","Source":"Application Error","Id":1000,"Product":"a.exe"},{"Time":"2026-11-20T10:00:00","Source":"MsiInstaller","Id":11707,"Product":"Tool"},{"Time":"2026-11-19T10:00:00","Source":"Other","Id":5,"Product":""}]"#;
        let recs = parse(j).unwrap();
        assert_eq!(recs[0].time, "2026-11-20 10:00");
        let t = day_table(&recs);
        assert_eq!(t.rows.len(), 1);
        assert_eq!(t.rows[0][1], "1");
        assert_eq!(t.rows[0][2], "1");
        assert!(parse("[]").unwrap().is_empty());
        assert!(parse("garbage").is_err());
    }
}
