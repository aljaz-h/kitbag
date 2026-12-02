//! Read-only viewer for the hosts file, with plain-language flags. A hosts entry that points
//! a well-known site at some other address is a classic sign of malware or a leftover tweak.

use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum HostKind {
    /// Normal loopback names such as `localhost`.
    Local,
    /// Pointed at 0.0.0.0 or loopback, so the name goes nowhere (ad blockers do this).
    Blocked,
    /// Pointed at another address: the name is sent somewhere else.
    Redirect,
}

#[derive(Debug, Clone, Serialize)]
pub struct HostEntry {
    pub line: usize,
    pub ip: String,
    pub names: Vec<String>,
    pub kind: HostKind,
    pub comment: String,
    /// A redirect that touches a well-known site, update service or security product.
    pub suspicious: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct HostsFile {
    pub path: String,
    pub entries: Vec<HostEntry>,
    pub line_count: usize,
}

const LOCAL_NAMES: &[&str] = &["localhost", "ip6-localhost", "ip6-loopback", "broadcasthost", "local", "host.docker.internal", "gateway.docker.internal", "kubernetes.docker.internal"];
const WATCHED: &[&str] = &[
    "microsoft", "windowsupdate", "live.com", "office", "google", "facebook", "paypal", "bank", "apple.com", "amazon",
    "kaspersky", "avast", "avg.com", "norton", "mcafee", "malwarebytes", "eset", "bitdefender", "defender", "sophos",
];

pub fn hosts_path() -> PathBuf {
    #[cfg(windows)]
    {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        PathBuf::from(root).join("System32").join("drivers").join("etc").join("hosts")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/etc/hosts")
    }
}

fn is_blocking_ip(ip: &str) -> bool {
    matches!(ip, "0.0.0.0" | "127.0.0.1" | "::1" | "::" | "0:0:0:0:0:0:0:0")
}

pub fn classify(ip: &str, names: &[String]) -> HostKind {
    if !is_blocking_ip(ip) && !ip.starts_with("127.") {
        return HostKind::Redirect;
    }
    if names.iter().all(|n| LOCAL_NAMES.contains(&n.to_lowercase().as_str())) {
        HostKind::Local
    } else {
        HostKind::Blocked
    }
}

fn is_suspicious(kind: HostKind, names: &[String]) -> bool {
    kind == HostKind::Redirect && names.iter().any(|n| {
        let n = n.to_lowercase();
        WATCHED.iter().any(|w| n.contains(w))
    })
}

/// Parse hosts-file text. Handles a BOM, blank lines, `#` comments, inline comments,
/// several names per line and IPv6 addresses.
pub fn parse(text: &str) -> Vec<HostEntry> {
    let text = text.trim_start_matches('\u{feff}');
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let (body, comment) = match raw.find('#') {
            Some(p) => (&raw[..p], raw[p + 1..].trim().to_string()),
            None => (raw, String::new()),
        };
        let mut parts = body.split_whitespace();
        let Some(ip) = parts.next() else { continue };
        let names: Vec<String> = parts.map(String::from).collect();
        if names.is_empty() || !(ip.contains('.') || ip.contains(':')) {
            continue;
        }
        let kind = classify(ip, &names);
        let suspicious = is_suspicious(kind, &names);
        out.push(HostEntry { line: i + 1, ip: ip.to_string(), names, kind, comment, suspicious });
    }
    out
}

pub fn read() -> Result<HostsFile, String> {
    let path = hosts_path();
    let bytes = std::fs::read(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok(HostsFile { path: path.display().to_string(), entries: parse(&text), line_count: text.lines().count() })
}

impl HostsFile {
    pub fn count(&self, kind: HostKind) -> usize {
        self.entries.iter().filter(|e| e.kind == kind).count()
    }
    pub fn suspicious(&self) -> Vec<&HostEntry> {
        self.entries.iter().filter(|e| e.suspicious).collect()
    }
    pub fn to_text(&self) -> String {
        let mut s = format!("Hosts file: {}\n{} entries\n\n", self.path, self.entries.len());
        for e in &self.entries {
            let tag = match (e.kind, e.suspicious) {
                (_, true) => "CHECK ",
                (HostKind::Redirect, _) => "redirect ",
                (HostKind::Blocked, _) => "blocked ",
                (HostKind::Local, _) => "local ",
            };
            s.push_str(&format!("{tag}{}  {}\n", e.ip, e.names.join(" ")));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\u{feff}# Copyright (c) Microsoft\n\n127.0.0.1       localhost\n::1             localhost\n0.0.0.0 ads.example.com tracker.example.net # block\n10.1.2.3   fileserver files   # office\n93.184.216.34 update.microsoft.com\nnot-a-line\n192.168.1.5\n";

    #[test]
    fn parses_entries_and_skips_junk() {
        let e = parse(SAMPLE);
        assert_eq!(e.len(), 5);
        assert_eq!(e[0].names, vec!["localhost"]);
        assert_eq!(e[2].names.len(), 2);
        assert_eq!(e[2].comment, "block");
        assert_eq!(e[3].names, vec!["fileserver", "files"]);
        assert_eq!(e[3].line, 6);
    }

    #[test]
    fn classifies_kinds() {
        let e = parse(SAMPLE);
        assert_eq!(e[0].kind, HostKind::Local);
        assert_eq!(e[1].kind, HostKind::Local);
        assert_eq!(e[2].kind, HostKind::Blocked);
        assert_eq!(e[3].kind, HostKind::Redirect);
    }

    #[test]
    fn flags_redirects_of_well_known_sites_only() {
        let e = parse(SAMPLE);
        assert!(!e[3].suspicious, "an internal server redirect is normal");
        assert!(e[4].suspicious, "update.microsoft.com sent elsewhere is not");
        assert!(!e[2].suspicious, "blocking is not a redirect");
    }

    #[test]
    fn counts_and_text() {
        let f = HostsFile { path: "x".into(), entries: parse(SAMPLE), line_count: 8 };
        assert_eq!(f.count(HostKind::Local), 2);
        assert_eq!(f.suspicious().len(), 1);
        assert!(f.to_text().contains("CHECK"));
    }

    #[test]
    fn reads_the_real_file_without_panicking() {
        // May not exist in a sandbox; either result is fine.
        let _ = read();
    }
}
