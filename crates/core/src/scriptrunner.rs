//! Vetted script runner: your own fix scripts, run from Kitbag with confirmation, read-only
//! protection and an audit entry.
//!
//! Put PowerShell scripts in a `fixes` folder next to Kitbag (or `%ProgramData%\Kitbag\fixes`
//! when installed) with a `fixes.json` that lists each one with its SHA-256:
//!
//! ```json
//! { "schema": 1, "fixes": [
//!   { "id": "clear-teams-cache", "name": "Clear Teams cache", "description": "...",
//!     "file": "clear-teams-cache.ps1", "sha256": "<64 hex digits>", "admin": false } ] }
//! ```
//!
//! `kb fix hash <file>` prints the hash. Kitbag refuses to run a script whose hash differs from
//! the list, whose name contains a folder, or that is missing. What this protects against:
//! accidental edits, a half-copied file, a script swapped for another one by mistake. What it
//! does not: someone who can change both the script and `fixes.json` can make them agree, so
//! this is a safeguard for your own tools, not code signing. Keep the stick safe.

use crate::repair::{decode_output, RepairResult};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const MANIFEST: &str = "fixes.json";
const TIMEOUT_SECS: u64 = 600;

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Script {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub file: String,
    pub sha256: String,
    #[serde(default)]
    pub admin: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
struct Manifest {
    schema: u32,
    fixes: Vec<Script>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn hash_file(path: &Path) -> Result<String, String> {
    std::fs::read(path)
        .map(|b| sha256_hex(&b))
        .map_err(|e| format!("could not read {}: {e}", path.display()))
}

/// Folders searched for `fixes.json`, in order.
pub fn candidate_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if !crate::platform::installed() {
        if let Some(d) = crate::platform::exe_dir() {
            v.push(d.join("fixes"));
        }
    }
    v.push(crate::platform::program_data_dir().join("fixes"));
    v
}

pub fn find_dir() -> Option<PathBuf> {
    candidate_dirs()
        .into_iter()
        .find(|d| d.join(MANIFEST).is_file())
}

fn plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['/', '\\', ':'])
        && name != "."
        && name != ".."
        && name.to_lowercase().ends_with(".ps1")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Read and check `fixes.json` in `dir`. Every problem is reported, not just the first.
pub fn load_in(dir: &Path) -> Result<Vec<Script>, String> {
    let path = dir.join(MANIFEST);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("could not read {}: {e}", path.display()))?;
    parse(&text)
}

pub fn parse(text: &str) -> Result<Vec<Script>, String> {
    let m: Manifest = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{MANIFEST} is not valid: {e}"))?;
    if m.schema != 1 {
        return Err(format!(
            "{MANIFEST} has format {}, but this Kitbag reads format 1.",
            m.schema
        ));
    }
    let mut problems = vec![];
    let mut seen = std::collections::HashSet::new();
    for s in &m.fixes {
        if !valid_id(&s.id) {
            problems.push(format!(
                "\"{}\": the id may only contain letters, digits, - and _",
                s.id
            ));
        }
        if !seen.insert(s.id.clone()) {
            problems.push(format!("\"{}\": the id is used twice", s.id));
        }
        if !plain_file_name(&s.file) {
            problems.push(format!(
                "\"{}\": file must be a .ps1 file name without a folder",
                s.id
            ));
        }
        if s.sha256.len() != 64 || !s.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            problems.push(format!(
                "\"{}\": sha256 must be 64 hex digits (use `kb fix hash <file>`)",
                s.id
            ));
        }
    }
    if problems.is_empty() {
        Ok(m.fixes)
    } else {
        Err(problems.join("\n"))
    }
}

/// The script's path, only if it is a plain file in `dir` whose hash matches the list.
pub fn verify(dir: &Path, s: &Script) -> Result<PathBuf, String> {
    if !plain_file_name(&s.file) {
        return Err(format!("\"{}\" does not name a plain .ps1 file", s.id));
    }
    let path = dir.join(&s.file);
    let meta = std::fs::symlink_metadata(&path)
        .map_err(|_| format!("{} is listed but missing from {}", s.file, dir.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a regular file", s.file));
    }
    let actual = hash_file(&path)?;
    if !actual.eq_ignore_ascii_case(&s.sha256) {
        return Err(format!("{} has changed since it was added to {MANIFEST} (its hash is {actual}). Not run. If the change was intended, update the hash with `kb fix hash`.", s.file));
    }
    Ok(path)
}

pub fn run_in(dir: &Path, id: &str) -> Result<RepairResult, String> {
    let scripts = load_in(dir)?;
    let s = scripts
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("no script with id {id} in {MANIFEST}"))?;
    let path = verify(dir, s)?;
    crate::policy::require_changes_allowed(&format!("script: {id}"))?;
    #[cfg(windows)]
    {
        crate::audit::record("script", &format!("{id} ({})", s.name), "started");
        let p = path.clone();
        let out = crate::healthreport::with_timeout(TIMEOUT_SECS, move || {
            std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(&p)
                .output()
        });
        let (ok, text) = match out {
            Some(Ok(o)) => (
                o.status.success(),
                format!("{}{}", decode_output(&o.stdout), decode_output(&o.stderr)),
            ),
            Some(Err(e)) => (false, format!("could not start PowerShell: {e}")),
            None => (
                false,
                format!(
                    "took longer than {} minutes and was left running",
                    TIMEOUT_SECS / 60
                ),
            ),
        };
        crate::audit::record("script", id, if ok { "ok" } else { "failed" });
        Ok(RepairResult {
            id: id.to_string(),
            ok,
            output: text,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (path, decode_output(b""), TIMEOUT_SECS);
        Err("Scripts run with Windows PowerShell and are only available on Windows.".into())
    }
}

pub fn run(id: &str) -> Result<RepairResult, String> {
    let dir = find_dir().ok_or_else(|| {
        format!(
            "no {MANIFEST} found (looked in {})",
            candidate_dirs()
                .iter()
                .map(|d| d.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    run_in(&dir, id)
}

/// The scripts that can be listed (manifest valid), plus problems to show instead of hiding.
pub fn list() -> (Vec<Script>, Option<String>) {
    match find_dir() {
        None => (vec![], None),
        Some(d) => match load_in(&d) {
            Ok(v) => (v, None),
            Err(e) => (vec![], Some(e)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_manifest(dir: &Path, id: &str, file: &str, sha: &str) {
        std::fs::write(dir.join(MANIFEST), format!(r#"{{"schema":1,"fixes":[{{"id":"{id}","name":"Test","file":"{file}","sha256":"{sha}"}}]}}"#)).unwrap();
    }

    #[test]
    fn verifies_hash_and_refuses_edits() {
        let d = tempfile::tempdir().unwrap();
        let script = d.path().join("fix.ps1");
        std::fs::write(&script, "Write-Output hi").unwrap();
        let sha = hash_file(&script).unwrap();
        write_manifest(d.path(), "fix", "fix.ps1", &sha);
        let list = load_in(d.path()).unwrap();
        assert!(verify(d.path(), &list[0]).is_ok());
        std::fs::write(&script, "Remove-Item C:\\ -Recurse").unwrap();
        let err = verify(d.path(), &list[0]).unwrap_err();
        assert!(err.contains("has changed"), "{err}");
    }

    #[test]
    fn missing_script_and_unknown_id() {
        let d = tempfile::tempdir().unwrap();
        write_manifest(d.path(), "fix", "gone.ps1", &"a".repeat(64));
        let list = load_in(d.path()).unwrap();
        assert!(verify(d.path(), &list[0]).unwrap_err().contains("missing"));
        assert!(run_in(d.path(), "nope").unwrap_err().contains("no script"));
    }

    #[test]
    fn path_tricks_in_the_manifest_are_rejected() {
        for bad in [
            "..\\\\evil.ps1",
            "sub/evil.ps1",
            "C:\\\\evil.ps1",
            "evil.exe",
            "..",
        ] {
            let t = format!(
                r#"{{"schema":1,"fixes":[{{"id":"x","name":"n","file":"{bad}","sha256":"{}"}}]}}"#,
                "a".repeat(64)
            );
            assert!(parse(&t).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn manifest_problems_are_all_reported() {
        let t = r#"{"schema":1,"fixes":[{"id":"a b","name":"n","file":"x.ps1","sha256":"short"},{"id":"dup","name":"n","file":"x.ps1","sha256":"a"},{"id":"dup","name":"n","file":"y.ps1","sha256":"b"}]}"#;
        let e = parse(t).unwrap_err();
        assert!(e.contains("letters, digits"));
        assert!(e.contains("used twice"));
        assert!(e.contains("64 hex"));
        assert!(parse(r#"{"schema":2,"fixes":[]}"#)
            .unwrap_err()
            .contains("format 2"));
        assert!(parse("junk").is_err());
        assert!(parse(r#"{"schema":1,"fixes":[]}"#).unwrap().is_empty());
    }

    #[test]
    fn known_hash_value() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_symlinked_script_is_refused() {
        #[cfg(unix)]
        {
            let d = tempfile::tempdir().unwrap();
            let real = d.path().join("real.ps1");
            std::fs::write(&real, "x").unwrap();
            std::os::unix::fs::symlink(&real, d.path().join("link.ps1")).unwrap();
            let s = Script {
                id: "l".into(),
                name: "n".into(),
                description: String::new(),
                file: "link.ps1".into(),
                sha256: hash_file(&real).unwrap(),
                admin: false,
            };
            assert!(verify(d.path(), &s).unwrap_err().contains("regular file"));
        }
    }
}
