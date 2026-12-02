//! The shared shape of troubleshooting tools.
//!
//! Every tool in the registry returns a [`ToolReport`]: findings with a severity, what was
//! seen and what to try next, optional tables and graphs. One renderer in the window and one
//! `kb diag <tool>` command in the terminal show all of them, so a new tool only needs a
//! module that produces a report plus one line in [`TOOLS`].

use crate::disk::Progress;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Severity {
    /// Worst first, so sorting ascending puts problems on top.
    Bad,
    Warn,
    /// Could not be measured (not an error: say why in the detail).
    Unknown,
    Info,
    Ok,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Bad => "PROBLEM",
            Severity::Warn => "CHECK",
            Severity::Unknown => "UNKNOWN",
            Severity::Info => "INFO",
            Severity::Ok => "OK",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub severity: Severity,
    pub title: String,
    /// What was seen.
    pub detail: String,
    /// What to try next, in plain words.
    pub advice: Option<String>,
    /// Id of a built-in help guide (see `help`).
    pub guide: Option<&'static str>,
    /// Id of a Kitbag page that helps with this (`Page` name, e.g. "FixIt").
    pub page: Option<&'static str>,
}

impl Finding {
    pub fn new(severity: Severity, title: impl Into<String>, detail: impl Into<String>) -> Self {
        Finding { severity, title: title.into(), detail: detail.into(), advice: None, guide: None, page: None }
    }
    pub fn ok(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(Severity::Ok, title, detail)
    }
    pub fn info(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(Severity::Info, title, detail)
    }
    pub fn warn(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(Severity::Warn, title, detail)
    }
    pub fn bad(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(Severity::Bad, title, detail)
    }
    pub fn unknown(title: impl Into<String>, why: impl Into<String>) -> Self {
        Self::new(Severity::Unknown, title, why)
    }
    pub fn advice(mut self, text: impl Into<String>) -> Self {
        self.advice = Some(text.into());
        self
    }
    pub fn guide(mut self, id: &'static str) -> Self {
        self.guide = Some(id);
        self
    }
    pub fn page(mut self, id: &'static str) -> Self {
        self.page = Some(id);
        self
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Table {
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn new(title: &str, columns: &[&str]) -> Self {
        Table { title: title.into(), columns: columns.iter().map(|c| c.to_string()).collect(), rows: vec![] }
    }
}

/// A line graph: one value per sample.
#[derive(Debug, Clone, Serialize)]
pub struct Series {
    pub name: String,
    pub unit: String,
    pub values: Vec<f32>,
    /// Top of the scale (0 = choose from the data).
    pub max: f32,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ToolReport {
    pub title: String,
    /// One or two sentences: the answer.
    pub summary: String,
    pub findings: Vec<Finding>,
    pub tables: Vec<Table>,
    pub series: Vec<Series>,
    /// Limits of this check that the reader should know about.
    pub notes: Vec<String>,
}

impl ToolReport {
    pub fn new(title: &str) -> Self {
        ToolReport { title: title.into(), ..Default::default() }
    }

    pub fn worst(&self) -> Severity {
        self.findings.iter().map(|f| f.severity).min().unwrap_or(Severity::Ok)
    }

    pub fn count(&self, s: Severity) -> usize {
        self.findings.iter().filter(|f| f.severity == s).count()
    }

    /// Problems first, then things to check, keeping the original order inside each group.
    pub fn sort(&mut self) {
        self.findings.sort_by_key(|f| f.severity);
    }

    /// Fill in a summary from the findings when the tool did not write one.
    pub fn finish(mut self) -> Self {
        self.sort();
        if self.summary.is_empty() {
            let (b, w, u) = (self.count(Severity::Bad), self.count(Severity::Warn), self.count(Severity::Unknown));
            self.summary = if b + w == 0 {
                if u > 0 {
                    format!("Nothing wrong found, but {u} thing(s) could not be checked.")
                } else {
                    "Nothing wrong found.".to_string()
                }
            } else {
                let mut parts = vec![];
                if b > 0 {
                    parts.push(format!("{b} problem(s)"));
                }
                if w > 0 {
                    parts.push(format!("{w} to check"));
                }
                format!("Found {}.", parts.join(" and "))
            };
        }
        self
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("{}\n{}\n", self.title, self.summary);
        for f in &self.findings {
            s.push_str(&format!("\n[{}] {}", f.severity.label(), f.title));
            if !f.detail.is_empty() {
                s.push_str(&format!(": {}", f.detail));
            }
            if let Some(a) = &f.advice {
                s.push_str(&format!("\n    Next: {a}"));
            }
        }
        for t in &self.tables {
            s.push_str(&format!("\n\n{}\n{}\n", t.title, t.columns.join(" | ")));
            for r in &t.rows {
                s.push_str(&r.join(" | "));
                s.push('\n');
            }
        }
        for g in &self.series {
            if let (Some(min), Some(max)) = (g.values.iter().cloned().reduce(f32::min), g.values.iter().cloned().reduce(f32::max)) {
                let avg = g.values.iter().sum::<f32>() / g.values.len() as f32;
                s.push_str(&format!("\n{}: min {min:.1}, avg {avg:.1}, max {max:.1} {} over {} samples", g.name, g.unit, g.values.len()));
            }
        }
        for n in &self.notes {
            s.push_str(&format!("\nNote: {n}"));
        }
        s.push('\n');
        s
    }
}

pub struct Tool {
    pub id: &'static str,
    pub title: &'static str,
    pub blurb: &'static str,
    /// Gives fuller answers (or needs) administrator rights.
    pub admin: bool,
    /// Takes more than about 20 seconds.
    pub slow: bool,
    /// Contacts the internet, so it only runs when asked and obeys the "no network lookups" policy.
    pub network: bool,
    pub run: fn(&Progress) -> Result<ToolReport, String>,
}

/// Every troubleshooting tool, in the order they are listed.
pub const TOOLS: &[Tool] = &[
    Tool { id: "slow", title: "Why is this PC slow?", blurb: "Looks at processor, memory, disk, start-up load, heat and drive health together and ranks the likely causes.", admin: false, slow: true, network: false, run: crate::slow::report },
    Tool { id: "crashes", title: "Crashes & blue screens", blurb: "Blue screens, unexpected shutdowns and crashed programs, with the stop code explained and what to try.", admin: true, slow: false, network: false, run: crate::crashes::report },
    Tool { id: "reliability", title: "Reliability history", blurb: "What failed or was installed, day by day, so you can see what changed before the problem started.", admin: false, slow: false, network: false, run: crate::reliability::report },
    Tool { id: "winupdate", title: "Windows Update troubleshooter", blurb: "Update services, failed updates with their error codes, pending restarts and update settings.", admin: true, slow: false, network: false, run: crate::winupdate::report },
    Tool { id: "drivers", title: "Driver check", blurb: "Drivers that are unsigned, very old or recently changed, and devices with errors.", admin: false, slow: false, network: false, run: crate::drivers::report },
    Tool { id: "connect", title: "Connection test", blurb: "Adapter, address, router, DNS (through several servers), internet and HTTPS step by step, plus packet loss.", admin: false, slow: false, network: true, run: crate::connect::report },
    Tool { id: "speed", title: "Internet speed test", blurb: "Downloads a test file and measures speed. Uses the internet connection and some data.", admin: false, slow: false, network: true, run: crate::speed::report },
    Tool { id: "wifimon", title: "Wi-Fi signal monitor", blurb: "Watches signal strength for a minute and shows drops and roaming between access points.", admin: false, slow: true, network: false, run: crate::wifimon::report },
    Tool { id: "printports", title: "Printer connection test", blurb: "Checks that each network printer answers on its port, and the print service state.", admin: false, slow: false, network: false, run: crate::printfix::report },
    Tool { id: "trends", title: "Drive & battery trends", blurb: "Saves today's drive and battery readings on this stick and compares them with the last visit to this PC.", admin: true, slow: false, network: false, run: crate::trends::report },
    Tool { id: "softissues", title: "Software problems", blurb: "Pending restarts, broken uninstall entries and duplicate runtimes.", admin: false, slow: false, network: false, run: crate::softissues::report },
    Tool { id: "procsig", title: "Running program check", blurb: "Looks for running programs that are unsigned, tampered with, or hiding in odd places. Not an antivirus.", admin: false, slow: true, network: false, run: crate::procsig::report },
    Tool { id: "stress", title: "Stress test", blurb: "Loads the processor and memory for a short time while watching temperature and speed, to expose heat and memory faults.", admin: false, slow: true, network: false, run: crate::stress::report },
    Tool { id: "memdiag", title: "Memory diagnostic results", blurb: "Results of the last Windows Memory Diagnostic, and a button to schedule a new one.", admin: false, slow: false, network: false, run: crate::memdiag::report },
];

pub fn find(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.id.eq_ignore_ascii_case(id.trim()))
}

/// Run a tool by id, honouring the "no network lookups" policy.
pub fn run(id: &str, p: &Progress) -> Result<ToolReport, String> {
    let tool = find(id).ok_or_else(|| format!("No such tool: {id}. Available: {}", TOOLS.iter().map(|t| t.id).collect::<Vec<_>>().join(", ")))?;
    if tool.network && crate::policy::current().network_lookups_disabled() {
        return Err("Blocked: network lookups are turned off by policy on this PC.".into());
    }
    (tool.run)(p).map(|r| r.finish())
}

/// Windows-only helper: run a PowerShell script limited to `secs` seconds and return its text.
pub(crate) fn ps_timeout(script: &'static str, secs: u64) -> Result<String, String> {
    match crate::healthreport::with_timeout(secs, move || crate::platform::powershell(script)) {
        Some(r) => r,
        None => Err(format!("took longer than {secs} seconds and was stopped")),
    }
}

/// Reason shown when a tool does not apply to this computer.
pub(crate) fn windows_only() -> Result<ToolReport, String> {
    Err("This tool uses Windows features and is only available on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worst_and_sorting() {
        let mut r = ToolReport::new("t");
        r.findings.push(Finding::ok("fine", ""));
        r.findings.push(Finding::bad("broken", "x").advice("fix it"));
        r.findings.push(Finding::warn("meh", ""));
        let r = r.finish();
        assert_eq!(r.worst(), Severity::Bad);
        assert_eq!(r.findings[0].title, "broken");
        assert_eq!(r.findings[1].title, "meh");
        assert!(r.summary.contains("1 problem"));
        assert!(r.to_text().contains("Next: fix it"));
    }

    #[test]
    fn empty_report_is_fine() {
        let r = ToolReport::new("t").finish();
        assert_eq!(r.worst(), Severity::Ok);
        assert_eq!(r.summary, "Nothing wrong found.");
    }

    #[test]
    fn unknown_is_not_a_problem() {
        let mut r = ToolReport::new("t");
        r.findings.push(Finding::unknown("x", "needs admin"));
        let r = r.finish();
        assert!(r.summary.contains("could not be checked"));
    }

    #[test]
    fn registry_is_consistent() {
        let mut ids: Vec<&str> = TOOLS.iter().map(|t| t.id).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate tool id");
        assert!(find("SLOW").is_some());
        assert!(find("nope").is_none());
        assert!(run("nope", &Progress::new()).unwrap_err().contains("Available"));
    }
}
