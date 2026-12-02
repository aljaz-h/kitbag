//! Windows Memory Diagnostic: results of the last test, and a way to open the tool that
//! schedules a new one.
//!
//! The diagnostic runs before Windows starts, so Kitbag cannot run it for you: it opens
//! Microsoft's own `mdsched.exe` and you choose "restart now" or "at next start". Kitbag does
//! not change the boot settings itself. Results are read from the event log by event id.

use crate::diag::{Finding, ToolReport};
use crate::disk::Progress;
use crate::platform::{json_items, jstr};

#[derive(Debug, Clone, PartialEq)]
pub struct Result_ {
    pub time: String,
    pub id: u64,
}

pub fn parse(json: &str) -> Result<Vec<Result_>, String> {
    let t = json.trim().trim_start_matches('\u{feff}');
    if t.is_empty() {
        return Ok(vec![]);
    }
    let v: serde_json::Value = serde_json::from_str(t).map_err(|e| format!("could not read the result: {e}"))?;
    let items = json_items(&v.get("Results").map(|x| x.to_string()).unwrap_or_default())?;
    let mut out: Vec<Result_> = items.iter().map(|i| Result_ { time: jstr(i, "Time").replace('T', " "), id: i.get("Id").and_then(|x| x.as_u64()).unwrap_or(0) }).collect();
    out.sort_by(|a, b| b.time.cmp(&a.time));
    Ok(out)
}

/// Event 1201 means the test finished with no errors; 1202 means it found errors.
pub fn judge(results: &[Result_]) -> Vec<Finding> {
    let Some(last) = results.first() else {
        return vec![Finding::info("Memory diagnostic", "No result is recorded: the test has not been run on this PC, or the log was cleared.").advice("Use the button below to schedule a test. It runs before Windows starts and takes 10 to 30 minutes.").guide("blue-screen")];
    };
    let mut v = match last.id {
        1201 => vec![Finding::ok("Last memory diagnostic", format!("Finished on {} with no errors.", last.time))],
        1202 => vec![Finding::bad("Last memory diagnostic found errors", format!("The test on {} detected memory errors.", last.time)).advice("The memory is faulty. Test one stick at a time to find the bad one, reseat them, and replace it. Do not trust data on this PC until then.").guide("blue-screen")],
        other => vec![Finding::unknown("Last memory diagnostic", format!("Event {other} on {}; its meaning is not known to Kitbag.", last.time))],
    };
    let failures = results.iter().filter(|r| r.id == 1202).count();
    if failures > 0 && last.id != 1202 {
        v.push(Finding::warn("Earlier memory tests found errors", format!("{failures} earlier test(s) reported errors, the latest was clean. Memory faults can come and go with heat, so repeat the test.")));
    }
    v
}

const SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
$r=@(Get-WinEvent -FilterHashtable @{LogName='System';ProviderName='Microsoft-Windows-MemoryDiagnostics-Results'} -MaxEvents 20|ForEach-Object{[pscustomobject]@{Time=$_.TimeCreated.ToString('s');Id=[uint64]$_.Id}})
[pscustomobject]@{Results=@($r)}|ConvertTo-Json -Compress -Depth 4"#;

pub fn report(_p: &Progress) -> Result<ToolReport, String> {
    if !cfg!(windows) {
        return crate::diag::windows_only();
    }
    let results = parse(&crate::diag::ps_timeout(SCRIPT, 30)?)?;
    let mut r = ToolReport::new("Memory diagnostic results");
    r.findings = judge(&results);
    r.notes.push("To run a new test, open the Windows Memory Diagnostic and choose to restart. The in-app Stress test checks memory too, while Windows is running.".into());
    Ok(r)
}

/// Open Microsoft's memory diagnostic. It asks you before it restarts anything.
pub fn launch() -> Result<(), String> {
    crate::policy::require_changes_allowed("memory diagnostic")?;
    #[cfg(windows)]
    {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let exe = std::path::Path::new(&root).join("System32").join("MdSched.exe");
        std::process::Command::new(&exe).spawn().map_err(|e| format!("could not open {}: {e}", exe.display()))?;
        crate::audit::record("memory-diagnostic", "opened Windows Memory Diagnostic", "opened");
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("The Windows Memory Diagnostic is only available on Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Severity;

    #[test]
    fn latest_result_decides() {
        let r = parse(r#"{"Results":[{"Time":"2026-10-01T10:00:00","Id":1202},{"Time":"2026-11-20T10:00:00","Id":1201}]}"#).unwrap();
        assert_eq!(r[0].id, 1201, "newest first");
        let v = judge(&r);
        assert_eq!(v[0].severity, Severity::Ok);
        assert!(v.iter().any(|f| f.title.starts_with("Earlier memory tests")));
    }

    #[test]
    fn errors_are_a_problem_and_none_is_information() {
        let r = parse(r#"{"Results":{"Time":"2026-11-20T10:00:00","Id":1202}}"#).unwrap();
        assert_eq!(judge(&r)[0].severity, Severity::Bad);
        assert_eq!(judge(&[])[0].severity, Severity::Info);
        assert_eq!(judge(&[Result_ { time: "x".into(), id: 7 }])[0].severity, Severity::Unknown);
    }

    #[test]
    fn parse_edge_cases() {
        assert!(parse("").unwrap().is_empty());
        assert!(parse(r#"{"Results":[]}"#).unwrap().is_empty());
        assert!(parse("junk").is_err());
    }
}
