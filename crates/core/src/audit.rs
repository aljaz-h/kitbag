//! Audit log: who changed what on this computer, and when.
//!
//! One JSON line per event. Each line carries the SHA-256 of the previous line, so editing,
//! deleting or re-ordering an earlier entry breaks the chain and `verify` reports where.
//!
//! This is tamper-*evident*, not tamper-proof: someone who can write the file can rewrite all
//! of it, and removing the newest entries cannot be noticed from the file alone. To protect
//! against that, point the log at a network share (policy `AuditPath`) or collect it centrally.
//!
//! The log records the real user name (it is not passed through crash-report redaction).

use crate::{platform, policy, timefmt};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const FILE: &str = "audit.jsonl";
const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub seq: u64,
    pub unix: u64,
    pub time: String,
    pub user: String,
    pub machine: String,
    pub elevated: bool,
    pub action: String,
    pub detail: String,
    pub result: String,
    pub prev: String,
    pub hash: String,
}

fn digest(prev: &str, e: &Entry) -> String {
    let text = format!(
        "{prev}|{}|{}|{}|{}|{}|{}|{}|{}",
        e.seq, e.unix, e.user, e.machine, e.elevated, e.action, e.detail, e.result
    );
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Folder holding the log: policy, else beside the program (portable) or in the user's
/// profile (installed). The first writable one wins.
pub fn audit_dir() -> PathBuf {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Some(p) = policy::current().text(policy::AUDIT_PATH) {
        c.push(PathBuf::from(p));
    }
    if platform::installed() {
        c.push(platform::program_data_dir().join("audit"));
    } else if let Some(d) = platform::exe_dir() {
        c.push(d.join("kitbag-audit"));
    }
    c.push(platform::user_data_dir().join("audit"));
    c.push(std::env::temp_dir().join("kitbag-audit"));
    platform::first_writable(&c).unwrap_or_else(std::env::temp_dir)
}

pub fn audit_file() -> PathBuf {
    static P: OnceLock<PathBuf> = OnceLock::new();
    P.get_or_init(|| audit_dir().join(FILE)).clone()
}

fn user_name() -> String {
    let u = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "unknown".into());
    match std::env::var("USERDOMAIN") {
        Ok(d) if !d.is_empty() => format!("{d}\\{u}"),
        _ => u,
    }
}

/// The computer name as written into every audit entry.
pub fn machine_name() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| sysinfo::System::host_name().unwrap_or_else(|| "unknown".into()))
}

fn elevated() -> bool {
    static E: OnceLock<bool> = OnceLock::new();
    *E.get_or_init(crate::repair::is_admin)
}

fn last_entry(path: &Path) -> Option<Entry> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().rev().find(|l| !l.trim().is_empty()).and_then(|l| serde_json::from_str(l).ok())
}

/// Append an entry to `path`. Returns the entry written.
pub fn record_in(path: &Path, action: &str, detail: &str, result: &str, is_elevated: bool) -> Result<Entry, String> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let (seq, prev) = match last_entry(path) {
        Some(l) => (l.seq + 1, l.hash),
        None => (1, GENESIS.to_string()),
    };
    let now = timefmt::now_unix();
    let mut e = Entry {
        seq,
        unix: now,
        time: timefmt::display(now),
        user: user_name(),
        machine: machine_name(),
        elevated: is_elevated,
        action: action.to_string(),
        detail: detail.replace('\n', " "),
        result: result.replace('\n', " "),
        prev: prev.clone(),
        hash: String::new(),
    };
    e.hash = digest(&prev, &e);
    let line = serde_json::to_string(&e).map_err(|x| x.to_string())?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|x| x.to_string())?;
    writeln!(f, "{line}").map_err(|x| x.to_string())?;
    Ok(e)
}

/// Record an event. Never fails the caller: a log that cannot be written is noted in the
/// crash log instead.
pub fn record(action: &str, detail: &str, result: &str) {
    if let Err(e) = record_in(&audit_file(), action, detail, result, elevated()) {
        crate::crash::log(&format!("audit log write failed: {e}"));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verification {
    pub entries: usize,
    /// `None` when the chain is intact.
    pub problem: Option<String>,
}

pub fn verify_text(text: &str) -> Verification {
    let mut prev = GENESIS.to_string();
    let mut n = 0usize;
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let line_no = i + 1;
        let Ok(e) = serde_json::from_str::<Entry>(line) else {
            return Verification { entries: n, problem: Some(format!("line {line_no} is not a valid entry")) };
        };
        if e.prev != prev {
            return Verification { entries: n, problem: Some(format!("line {line_no} (entry {}): the chain is broken, an earlier entry was changed or removed", e.seq)) };
        }
        if e.seq != n as u64 + 1 {
            return Verification { entries: n, problem: Some(format!("line {line_no}: entry number {} where {} was expected", e.seq, n + 1)) };
        }
        if digest(&prev, &e) != e.hash {
            return Verification { entries: n, problem: Some(format!("line {line_no} (entry {}): the contents do not match their checksum", e.seq)) };
        }
        prev = e.hash;
        n += 1;
    }
    Verification { entries: n, problem: None }
}

pub fn verify_file(path: &Path) -> Result<Verification, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(verify_text(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Verification { entries: 0, problem: None }),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Newest entries first.
pub fn read_recent(path: &Path, n: usize) -> Vec<Entry> {
    let Ok(text) = std::fs::read_to_string(path) else { return vec![] };
    let mut v: Vec<Entry> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    v.reverse();
    v.truncate(n);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log_three(p: &Path) {
        record_in(p, "fix", "flush-dns", "ok", false).unwrap();
        record_in(p, "cleanup", "temp files, 1.2 GB", "ok", true).unwrap();
        record_in(p, "blocked", "reset-winsock", "refused: read-only mode", false).unwrap();
    }

    #[test]
    fn chain_is_valid_and_numbered() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        log_three(&p);
        let v = verify_file(&p).unwrap();
        assert_eq!(v, Verification { entries: 3, problem: None });
        let recent = read_recent(&p, 2);
        assert_eq!(recent[0].seq, 3);
        assert_eq!(recent[1].action, "cleanup");
        assert!(recent[1].elevated);
    }

    #[test]
    fn missing_file_is_an_empty_valid_log() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(verify_file(&d.path().join("nope")).unwrap().entries, 0);
    }

    #[test]
    fn editing_an_entry_is_detected() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        log_three(&p);
        let text = std::fs::read_to_string(&p).unwrap().replace("temp files, 1.2 GB", "nothing happened");
        let v = verify_text(&text);
        assert_eq!(v.entries, 1);
        assert!(v.problem.unwrap().contains("line 2"));
    }

    #[test]
    fn deleting_a_middle_entry_is_detected() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        log_three(&p);
        let text = std::fs::read_to_string(&p).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let cut = format!("{}\n{}\n", lines[0], lines[2]);
        assert!(verify_text(&cut).problem.unwrap().contains("chain is broken"));
    }

    #[test]
    fn removing_the_first_entry_is_detected_but_the_newest_cannot_be() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        log_three(&p);
        let text = std::fs::read_to_string(&p).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(verify_text(&format!("{}\n{}\n", lines[1], lines[2])).problem.is_some());
        // Documented limit: dropping the newest entries leaves a valid shorter chain.
        assert!(verify_text(&format!("{}\n{}\n", lines[0], lines[1])).problem.is_none());
    }

    #[test]
    fn garbage_is_reported() {
        assert!(verify_text("hello\n").problem.unwrap().contains("not a valid entry"));
    }

    #[test]
    fn real_user_name_is_kept() {
        std::env::set_var("USERNAME", "marta.novak");
        let d = tempfile::tempdir().unwrap();
        let e = record_in(&d.path().join(FILE), "fix", "x", "ok", false).unwrap();
        assert!(e.user.contains("marta.novak"));
    }

    #[test]
    fn read_only_mode_blocks_and_logs_in_core() {
        // The gate itself is tested through policy; here we check the entry format for blocks.
        let d = tempfile::tempdir().unwrap();
        let e = record_in(&d.path().join(FILE), "blocked", "sfc", "refused: read-only mode", false).unwrap();
        assert_eq!(e.action, "blocked");
    }
}
