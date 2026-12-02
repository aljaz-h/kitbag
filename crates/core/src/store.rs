//! Per-machine storage: notes, history and snapshots, kept in a folder named after the PC
//! inside the reports folder. In portable use that is beside the program, so the USB stick
//! carries what you learned about each PC; when installed it is in the user profile.
//!
//! ```text
//! kitbag-reports/machines/<PC name>-<short id>/
//!     notes.jsonl           what you wrote about this PC
//!     history/<kind>.jsonl  one line per visit (drive and battery readings, ...)
//!     snapshots/*.json      saved before/after snapshots
//! ```
//!
//! Nothing here is sent anywhere. Everything is plain text you can open, copy or delete.

use crate::{export, platform, timefmt};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Keep a folder name safe on every file system: no path separators, no reserved characters.
pub fn sanitize(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect();
    let s = s.trim_matches(['.', '_', ' ']).to_string();
    let s: String = s.chars().take(48).collect();
    if s.is_empty() {
        "pc".into()
    } else {
        s
    }
}

pub fn hostname() -> String {
    sysinfo::System::host_name().unwrap_or_else(|| "unknown".into())
}

/// Two PCs can share a name (re-imaged, cloned); the Windows machine GUID tells them apart.
pub fn machine_id() -> String {
    let host = sanitize(&hostname());
    let guid = match platform::reg_value(platform::Hive::LocalMachine, r"SOFTWARE\Microsoft\Cryptography", "MachineGuid") {
        Some(platform::RegValue::Text(g)) => g,
        _ => String::new(),
    };
    if guid.is_empty() {
        return host;
    }
    let hash = Sha256::digest(guid.as_bytes());
    format!("{host}-{}", hash.iter().take(3).map(|b| format!("{b:02x}")).collect::<String>())
}

pub fn machines_root() -> PathBuf {
    export::reports_dir().join("machines")
}

pub fn machine_dir() -> PathBuf {
    machines_root().join(machine_id())
}

fn ensure(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))
}

// ------------------------------------------------------------------ history

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub unix: u64,
    pub time: String,
    pub data: serde_json::Value,
}

fn history_file(dir: &Path, kind: &str) -> PathBuf {
    dir.join("history").join(format!("{}.jsonl", sanitize(kind)))
}

pub fn append_in(dir: &Path, kind: &str, data: serde_json::Value, unix: u64) -> Result<(), String> {
    let file = history_file(dir, kind);
    ensure(file.parent().unwrap_or(dir))?;
    let entry = Entry { unix, time: timefmt::display(unix), data };
    let line = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
    let mut f = fs::OpenOptions::new().create(true).append(true).open(&file).map_err(|e| format!("could not write {}: {e}", file.display()))?;
    writeln!(f, "{line}").map_err(|e| e.to_string())
}

/// Oldest first. Lines that cannot be read are skipped, never fatal.
pub fn load_in(dir: &Path, kind: &str) -> Vec<Entry> {
    fs::read_to_string(history_file(dir, kind)).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

pub fn append(kind: &str, data: serde_json::Value) -> Result<(), String> {
    append_in(&machine_dir(), kind, data, timefmt::now_unix())
}

pub fn load(kind: &str) -> Vec<Entry> {
    load_in(&machine_dir(), kind)
}

// ------------------------------------------------------------------ notes

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Note {
    pub unix: u64,
    pub time: String,
    pub text: String,
}

pub fn add_note_in(dir: &Path, text: &str, unix: u64) -> Result<Note, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("The note is empty.".into());
    }
    ensure(dir)?;
    let note = Note { unix, time: timefmt::display(unix), text: text.chars().take(4000).collect() };
    let line = serde_json::to_string(&note).map_err(|e| e.to_string())?;
    let file = dir.join("notes.jsonl");
    let mut f = fs::OpenOptions::new().create(true).append(true).open(&file).map_err(|e| format!("could not write {}: {e}", file.display()))?;
    writeln!(f, "{line}").map_err(|e| e.to_string())?;
    Ok(note)
}

/// Newest first.
pub fn notes_in(dir: &Path) -> Vec<Note> {
    let mut v: Vec<Note> = fs::read_to_string(dir.join("notes.jsonl")).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default();
    v.reverse();
    v
}

pub fn add_note(text: &str) -> Result<Note, String> {
    let n = add_note_in(&machine_dir(), text, timefmt::now_unix())?;
    crate::audit::record("note", &n.text.chars().take(120).collect::<String>(), "saved");
    Ok(n)
}

pub fn notes() -> Vec<Note> {
    notes_in(&machine_dir())
}

// ------------------------------------------------------------------ snapshots

pub fn snapshot_dir_in(dir: &Path) -> PathBuf {
    dir.join("snapshots")
}

pub fn save_snapshot_in(dir: &Path, label: &str, json: &str, unix: u64) -> Result<PathBuf, String> {
    let d = snapshot_dir_in(dir);
    ensure(&d)?;
    let name = format!("{}-{}.json", timefmt::file_stamp(unix), sanitize(label));
    let path = d.join(name);
    fs::write(&path, json).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(path)
}

/// Newest first.
pub fn list_snapshots_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(snapshot_dir_in(dir)).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_are_safe() {
        assert_eq!(sanitize("DESKTOP-ABC123"), "DESKTOP-ABC123");
        assert_eq!(sanitize("../../etc"), "etc");
        assert_eq!(sanitize("a/b\\c:d*e?f"), "a_b_c_d_e_f");
        assert_eq!(sanitize("..."), "pc");
        assert_eq!(sanitize(""), "pc");
        assert_eq!(sanitize(&"x".repeat(100)).len(), 48);
        assert!(!sanitize("C:\\Windows").contains('\\'));
    }

    #[test]
    fn history_round_trips_and_skips_bad_lines() {
        let d = tempfile::tempdir().unwrap();
        append_in(d.path(), "drives", serde_json::json!({"hours": 100}), 1_796_200_000).unwrap();
        append_in(d.path(), "drives", serde_json::json!({"hours": 150}), 1_796_300_000).unwrap();
        let f = history_file(d.path(), "drives");
        let mut text = fs::read_to_string(&f).unwrap();
        text.push_str("garbage line\n");
        fs::write(&f, text).unwrap();
        let h = load_in(d.path(), "drives");
        assert_eq!(h.len(), 2);
        assert_eq!(h[1].data["hours"], 150);
        assert!(load_in(d.path(), "missing").is_empty());
    }

    #[test]
    fn history_kind_cannot_escape_the_folder() {
        let d = tempfile::tempdir().unwrap();
        append_in(d.path(), "../../escape", serde_json::json!(1), 1).unwrap();
        assert!(d.path().join("history").is_dir());
        assert!(!d.path().parent().unwrap().join("escape.jsonl").exists());
    }

    #[test]
    fn notes_are_newest_first_and_empty_is_refused() {
        let d = tempfile::tempdir().unwrap();
        add_note_in(d.path(), "replaced the fan", 1_796_200_000).unwrap();
        add_note_in(d.path(), "  customer wants an SSD  ", 1_796_300_000).unwrap();
        let n = notes_in(d.path());
        assert_eq!(n[0].text, "customer wants an SSD");
        assert_eq!(n.len(), 2);
        assert!(add_note_in(d.path(), "   ", 1).is_err());
        assert!(notes_in(&d.path().join("nothing")).is_empty());
    }

    #[test]
    fn snapshots_are_listed_newest_first() {
        let d = tempfile::tempdir().unwrap();
        save_snapshot_in(d.path(), "before", "{}", 1_796_200_000).unwrap();
        let second = save_snapshot_in(d.path(), "After fix", "{}", 1_796_300_000).unwrap();
        let l = list_snapshots_in(d.path());
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], second);
        assert!(l[0].file_name().unwrap().to_string_lossy().contains("After_fix"));
    }

    #[test]
    fn machine_dir_is_inside_the_reports_folder() {
        let m = machine_dir();
        assert!(m.starts_with(machines_root()));
        assert!(!machine_id().contains(['/', '\\']));
    }
}
