//! Self-diagnosis: can Kitbag do its job on this computer, and if not, why not?
//! Answers the questions behind most "the page is empty" reports: not administrator, PowerShell
//! blocked or in Constrained Language Mode, WMI broken, folders not writable, proxy or policy in
//! the way. Everything here is read-only and works offline.

use crate::security::{SecurityCheck, Status};
use crate::{audit, crash, export, http, platform, policy, repair};
use std::time::Instant;

fn check(name: &str, status: Status, detail: impl Into<String>) -> SecurityCheck {
    SecurityCheck { name: name.into(), status, detail: detail.into() }
}

/// The pages that give fuller answers with administrator rights.
pub const NEEDS_ADMIN: &[&str] = &[
    "DiskSmart",
    "SysSecurity",
    "Compliance",
    "FixIt",
    "HealthCheck",
    "DiagCrashes",
    "DiagUpdate",
];

pub fn page_needs_admin(page_id: &str) -> bool {
    NEEDS_ADMIN.contains(&page_id)
}

/// What a PowerShell session reports about itself.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shell {
    pub works: bool,
    pub millis: u128,
    pub language_mode: Option<String>,
    pub error: Option<String>,
}

pub fn parse_language_mode(out: &str) -> Option<String> {
    let t = out.trim().trim_start_matches('\u{feff}').lines().next()?.trim().to_string();
    matches!(t.as_str(), "FullLanguage" | "ConstrainedLanguage" | "RestrictedLanguage" | "NoLanguage").then_some(t)
}

pub fn probe_shell() -> Shell {
    let started = Instant::now();
    match platform::powershell("$ExecutionContext.SessionState.LanguageMode") {
        Ok(out) => {
            let mode = parse_language_mode(&out);
            Shell {
                works: mode.is_some(),
                millis: started.elapsed().as_millis(),
                error: if mode.is_none() { Some(out.trim().lines().next().unwrap_or("no answer").to_string()) } else { None },
                language_mode: mode,
            }
        }
        Err(e) => Shell { works: false, millis: started.elapsed().as_millis(), language_mode: None, error: Some(e) },
    }
}

pub fn shell_check(s: &Shell) -> SecurityCheck {
    if !cfg!(windows) {
        return check("PowerShell", Status::Unknown, "Not applicable on this system. Most Kitbag tools use Windows PowerShell.");
    }
    if !s.works {
        return check(
            "PowerShell",
            Status::Bad,
            format!(
                "PowerShell could not run ({}). Most tools use it, so their pages will be empty. Check that powershell.exe is not blocked by AppLocker or another policy.",
                s.error.clone().unwrap_or_default()
            ),
        );
    }
    match s.language_mode.as_deref() {
        Some("FullLanguage") if s.millis > 4000 => check("PowerShell", Status::Warning, format!("Works but is slow to start ({} ms). Antivirus scanning is the usual cause; every tool pays this cost.", s.millis)),
        Some("FullLanguage") => check("PowerShell", Status::Good, format!("Works (full language, started in {} ms).", s.millis)),
        Some(mode) => check(
            "PowerShell",
            Status::Bad,
            format!("PowerShell is in {mode} mode (AppLocker or Device Guard). Many Kitbag tools will fail or show nothing. Ask IT to allow Kitbag, or use the built-in tools that do not need PowerShell (ping, DNS, ports, disk, processes)."),
        ),
        None => check("PowerShell", Status::Unknown, "PowerShell answered, but not in a way Kitbag understands."),
    }
}

fn folder_check(name: &str, path: &std::path::Path) -> SecurityCheck {
    let writable = std::fs::create_dir_all(path).is_ok() && {
        let p = path.join(".write-test");
        let ok = std::fs::write(&p, b"").is_ok();
        let _ = std::fs::remove_file(&p);
        ok
    };
    let in_temp = path.starts_with(std::env::temp_dir());
    match (writable, in_temp) {
        (true, false) => check(name, Status::Good, path.display().to_string()),
        (true, true) => check(name, Status::Warning, format!("{} - only the temporary folder was writable, so it may be cleared automatically.", path.display())),
        (false, _) => check(name, Status::Bad, format!("{} is not writable.", path.display())),
    }
}

/// Run all checks.
pub fn run() -> Vec<SecurityCheck> {
    let mut out = Vec::new();
    out.push(check("Program", Status::Good, format!("Kitbag {} on {} {}, {}.", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH, if platform::installed() { "installed" } else { "portable" })));

    if cfg!(windows) {
        if repair::is_admin() {
            out.push(check("Administrator rights", Status::Good, "Running as administrator."));
        } else {
            out.push(check("Administrator rights", Status::Warning, "Not running as administrator. BitLocker and TPM details, some drive data and the one-click fixes need it. Use Restart as administrator."));
        }
    } else {
        out.push(check("Administrator rights", Status::Unknown, "Not applicable on this system."));
    }

    let shell = probe_shell();
    out.push(shell_check(&shell));

    if cfg!(windows) && shell.works {
        match platform::powershell("(Get-CimInstance Win32_OperatingSystem -ErrorAction Stop).Caption") {
            Ok(t) if !t.trim().is_empty() && t.len() < 200 => out.push(check("Windows management (WMI/CIM)", Status::Good, t.trim().to_string())),
            Ok(t) => out.push(check("Windows management (WMI/CIM)", Status::Bad, format!("WMI did not answer properly: {}. Hardware, battery and security pages depend on it.", t.trim().lines().next().unwrap_or("no answer")))),
            Err(e) => out.push(check("Windows management (WMI/CIM)", Status::Bad, e)),
        }
    }

    out.push(folder_check("Crash reports folder", &crash::crash_dir()));
    out.push(folder_check("Saved reports folder", &export::reports_dir()));
    out.push(folder_check("Audit log folder", &audit::audit_dir()));

    match audit::verify_file(&audit::audit_file()) {
        Ok(v) if v.problem.is_none() => out.push(check("Audit log integrity", Status::Good, format!("{} entries, chain intact.", v.entries))),
        Ok(v) => out.push(check("Audit log integrity", Status::Bad, format!("{} entries read, then: {}", v.entries, v.problem.unwrap_or_default()))),
        Err(e) => out.push(check("Audit log integrity", Status::Unknown, e)),
    }

    let pol = policy::current();
    if pol.any() {
        let items: Vec<String> = pol.describe().into_iter().map(|(k, v, s)| format!("{k} = {v} ({s})")).collect();
        out.push(check("Organisation policy", Status::Good, items.join("; ")));
    } else {
        out.push(check("Organisation policy", Status::Good, "None set. Everything is in the user's hands."));
    }
    if pol.read_only() {
        out.push(check("Read-only mode", Status::Warning, "On. The one-click fixes and the cleanup assistant are blocked."));
    }

    let proxy = http::resolve_proxy();
    let shown = proxy.url.as_deref().map(http::redact_proxy).unwrap_or_else(|| "none".into());
    let detail = format!("{shown} ({}){}", proxy.source, proxy.note.map(|n| format!(" {n}")).unwrap_or_default());
    out.push(check("Web proxy", if detail.contains("PAC") || detail.contains("WPAD") { Status::Warning } else { Status::Good }, detail));

    if pol.network_lookups_disabled() {
        out.push(check("Internet lookups", Status::Warning, "Turned off by policy (public IP and update check are blocked)."));
    }
    out
}

pub fn to_text(checks: &[SecurityCheck]) -> String {
    let mut s = String::new();
    for c in checks {
        let tag = match c.status {
            Status::Good => "OK     ",
            Status::Warning => "NOTE   ",
            Status::Bad => "PROBLEM",
            Status::Unknown => "n/a    ",
        };
        s.push_str(&format!("{tag} {:<30} {}\n", c.name, c.detail));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_mode_is_parsed() {
        assert_eq!(parse_language_mode("FullLanguage\r\n").as_deref(), Some("FullLanguage"));
        assert_eq!(parse_language_mode("\u{feff}ConstrainedLanguage").as_deref(), Some("ConstrainedLanguage"));
        assert_eq!(parse_language_mode("Cannot start powershell"), None);
        assert_eq!(parse_language_mode(""), None);
    }

    #[cfg(windows)]
    #[test]
    fn constrained_mode_is_a_problem_with_advice() {
        let c = shell_check(&Shell { works: true, millis: 300, language_mode: Some("ConstrainedLanguage".into()), error: None });
        assert_eq!(c.status, Status::Bad);
        assert!(c.detail.contains("AppLocker") && c.detail.contains("ping"));
        let ok = shell_check(&Shell { works: true, millis: 300, language_mode: Some("FullLanguage".into()), error: None });
        assert_eq!(ok.status, Status::Good);
        let slow = shell_check(&Shell { works: true, millis: 9000, language_mode: Some("FullLanguage".into()), error: None });
        assert_eq!(slow.status, Status::Warning);
        let broken = shell_check(&Shell { works: false, millis: 5, language_mode: None, error: Some("blocked".into()) });
        assert_eq!(broken.status, Status::Bad);
    }

    #[test]
    fn folder_check_flags_unwritable() {
        let d = tempfile::tempdir().unwrap();
        // a path below a regular file can never be created
        std::fs::write(d.path().join("file.txt"), b"x").unwrap();
        let bad = folder_check("x", &d.path().join("file.txt").join("sub"));
        assert_eq!(bad.status, Status::Bad);
    }

    #[test]
    fn admin_pages_are_listed() {
        assert!(page_needs_admin("DiskSmart"));
        assert!(!page_needs_admin("NetPing"));
    }

    #[test]
    fn run_always_answers() {
        let r = run();
        assert!(r.iter().any(|c| c.name == "Program"));
        assert!(r.iter().any(|c| c.name == "Web proxy"));
        assert!(to_text(&r).contains("Audit log folder"));
    }
}
