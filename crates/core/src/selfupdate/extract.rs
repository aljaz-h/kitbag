//! Safe unpacking of an update zip.
//!
//! The zip comes from a verified download, but is still treated as hostile: every entry name is
//! checked so nothing can land outside the destination folder, and size limits stop a
//! "zip bomb" from filling the disk.

use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

pub const MAX_ENTRIES: usize = 500;
pub const MAX_TOTAL: u64 = 256 * 1024 * 1024;
#[cfg(not(test))]
pub const MAX_FILE: u64 = 128 * 1024 * 1024;
#[cfg(test)]
pub const MAX_FILE: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Extracted {
    /// Path relative to the destination, with `/` separators.
    pub rel: String,
    pub size: u64,
    pub sha256: String,
}

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Turn a zip entry name into a safe relative path (`/` separated), or say why not.
pub fn safe_rel(name: &str) -> Result<String, String> {
    let n = name.replace('\\', "/");
    if n.is_empty() {
        return Err("an entry has no name".into());
    }
    if n.starts_with('/') || n.contains(':') {
        return Err(format!("{name:?} is an absolute or drive path"));
    }
    let mut parts = Vec::new();
    for c in n.split('/') {
        match c {
            "" | "." => continue,
            ".." => return Err(format!("{name:?} tries to leave the folder")),
            _ => {}
        }
        if c.ends_with('.') || c.ends_with(' ') {
            return Err(format!("{name:?} has a name Windows would change"));
        }
        if c.chars().any(|ch| (ch as u32) < 32 || "<>\"|?*".contains(ch)) {
            return Err(format!("{name:?} has characters that are not allowed"));
        }
        let stem = c.split('.').next().unwrap_or("").to_ascii_uppercase();
        if RESERVED.contains(&stem.as_str()) {
            return Err(format!("{name:?} uses a reserved Windows device name"));
        }
        parts.push(c);
    }
    if parts.is_empty() {
        return Err(format!("{name:?} is empty"));
    }
    Ok(parts.join("/"))
}

/// Unpack `data` into `dest` (created if needed). Returns the files written.
pub fn extract_zip(data: &[u8], dest: &Path) -> Result<Vec<Extracted>, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|e| format!("the update is not a valid zip file ({e})"))?;
    if zip.len() > MAX_ENTRIES {
        return Err(format!("the update has too many files ({})", zip.len()));
    }
    std::fs::create_dir_all(dest).map_err(|e| format!("could not create {}: {e}", dest.display()))?;
    let root = dest.canonicalize().map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    let mut total = 0u64;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| format!("could not read the zip ({e})"))?;
        let rel = safe_rel(f.name())?;
        if f.encrypted() {
            return Err(format!("{rel} is encrypted"));
        }
        if let Some(mode) = f.unix_mode() {
            if mode & 0o170000 == 0o120000 {
                return Err(format!("{rel} is a link, which updates may not contain"));
            }
        }
        if !seen.insert(rel.to_ascii_lowercase()) {
            return Err(format!("{rel} appears twice in the update"));
        }
        let target: PathBuf = root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        if f.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if f.size() > MAX_FILE {
            return Err(format!("{rel} is unreasonably large"));
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            let real = parent.canonicalize().map_err(|e| e.to_string())?;
            if !real.starts_with(&root) {
                return Err(format!("{rel} would be written outside the update folder"));
            }
        }
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(|e| format!("could not write {rel}: {e}"))?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        let mut written = 0u64;
        loop {
            let n = f.by_ref().take(MAX_FILE + 1 - written).read(&mut buf).map_err(|e| format!("could not unpack {rel}: {e}"))?;
            if n == 0 {
                break;
            }
            written += n as u64;
            total += n as u64;
            if written > MAX_FILE || total > MAX_TOTAL {
                return Err("the update unpacks to far more data than expected".into());
            }
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n]).map_err(|e| format!("could not write {rel}: {e} (is the disk full?)"))?;
        }
        file.sync_all().map_err(|e| format!("could not write {rel}: {e}"))?;
        out.push(Extracted { rel, size: written, sha256: format!("{:x}", hasher.finalize()) });
    }
    Ok(out)
}

#[cfg(test)]
pub mod testzip {
    use std::io::Write;
    /// Build a zip in memory from (name, bytes) pairs.
    pub fn make(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (n, d) in files {
            w.start_file(*n, o).unwrap();
            w.write_all(d).unwrap();
        }
        w.finish().unwrap().into_inner()
    }
}

#[cfg(test)]
mod tests {
    use super::testzip::make;
    use super::*;

    #[test]
    fn plain_names_are_accepted() {
        assert_eq!(safe_rel("kitbag.exe").unwrap(), "kitbag.exe");
        assert_eq!(safe_rel("tools\\smartctl.exe").unwrap(), "tools/smartctl.exe");
        assert_eq!(safe_rel("./policy//a.json").unwrap(), "policy/a.json");
    }

    #[test]
    fn escaping_and_odd_names_are_rejected() {
        for bad in ["../evil.exe", "a/../../b", "/etc/passwd", "C:\\Windows\\x.dll", "C:evil", "..\\x", "a/b:stream", "nul", "tools/COM1.txt", "aux.exe", "name.", "a /b", "a<b", ""] {
            assert!(safe_rel(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn extracts_files_and_hashes_them() {
        let z = make(&[("kitbag.exe", b"EXE"), ("tools/smartctl.exe", b"CTL")]);
        let d = tempfile::tempdir().unwrap();
        let out = extract_zip(&z, d.path()).unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(std::fs::read(d.path().join("tools").join("smartctl.exe")).unwrap(), b"CTL");
        assert_eq!(out[0].sha256, format!("{:x}", Sha256::digest(b"EXE")));
    }

    #[test]
    fn zip_slip_is_refused_and_nothing_escapes() {
        let z = make(&[("ok.txt", b"1"), ("../escaped.txt", b"2")]);
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("stage");
        assert!(extract_zip(&z, &sub).is_err());
        assert!(!d.path().join("escaped.txt").exists());
    }

    #[test]
    fn duplicate_names_differing_in_case_are_refused() {
        let z = make(&[("a.txt", b"1"), ("A.TXT", b"2")]);
        assert!(extract_zip(&z, tempfile::tempdir().unwrap().path()).is_err());
    }

    #[test]
    fn not_a_zip_is_refused() {
        assert!(extract_zip(b"MZ not a zip", tempfile::tempdir().unwrap().path()).is_err());
    }

    #[test]
    fn oversized_file_is_stopped_while_unpacking() {
        // A tiny zip that claims to hold a lot: a run of zeros compresses to almost nothing.
        let big = vec![0u8; (MAX_FILE + 1024) as usize];
        let z = make(&[("big.bin", &big)]);
        assert!(z.len() < 1024 * 1024);
        assert!(extract_zip(&z, tempfile::tempdir().unwrap().path()).is_err());
    }
}
