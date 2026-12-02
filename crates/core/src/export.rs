//! Save results to a text or HTML file so they can be attached to a ticket or e-mailed.
//! Reports go in a `kitbag-reports` folder next to the program (handy on a USB stick); if
//! that is not writable, in Documents, then the temp folder.

use crate::timefmt;
use std::fs;
use std::path::{Path, PathBuf};

pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// "Space analyzer" -> "space-analyzer"
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let t = out.trim_end_matches('-').to_string();
    if t.is_empty() { "report".into() } else { t }
}

fn header(title: &str, unix: u64) -> String {
    let host = sysinfo::System::host_name().unwrap_or_else(|| "unknown".into());
    format!("Kitbag - {title}\nGenerated: {}\nComputer: {host}\n", timefmt::display(unix))
}

pub fn to_text(title: &str, body: &str, unix: u64) -> String {
    format!("{}\n{}\n", header(title, unix), body.trim_end())
}

pub fn to_html(title: &str, body: &str, unix: u64) -> String {
    let h = header(title, unix);
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Kitbag - {t}</title>\n<style>body{{background:#1b1d20;color:#d6d9dd;font-family:Segoe UI,Arial,sans-serif;margin:32px}}h1{{color:#7fa6b8;font-size:22px}}.meta{{color:#8b929a;font-size:13px;white-space:pre-line}}pre{{background:#23262a;border:1px solid #3a3f45;border-radius:6px;padding:16px;font-family:Consolas,monospace;font-size:13px;white-space:pre-wrap}}</style></head>\n<body><h1>{t}</h1><div class=\"meta\">{m}</div><pre>{b}</pre></body></html>\n",
        t = html_escape(title),
        m = html_escape(h.split_once('\n').map(|x| x.1).unwrap_or("")),
        b = html_escape(body.trim_end())
    )
}

pub fn save_to(dir: &Path, title: &str, body: &str, html: bool, unix: u64) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let ext = if html { "html" } else { "txt" };
    let path = dir.join(format!("{}-{}.{ext}", slug(title), timefmt::file_stamp(unix)));
    let content = if html { to_html(title, body, unix) } else { to_text(title, body, unix) };
    fs::write(&path, content).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// The first folder we can write to, in order of preference.
pub fn reports_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if !crate::platform::installed() {
        if let Some(d) = crate::platform::exe_dir() {
            candidates.push(d.join("kitbag-reports"));
        }
    }
    for var in ["USERPROFILE", "HOME"] {
        if let Ok(h) = std::env::var(var) {
            candidates.push(PathBuf::from(h).join("Documents").join("kitbag-reports"));
        }
    }
    candidates.push(std::env::temp_dir().join("kitbag-reports"));
    for c in &candidates {
        if fs::create_dir_all(c).is_ok() {
            let probe = c.join(".write-test");
            if fs::write(&probe, b"").is_ok() {
                let _ = fs::remove_file(&probe);
                return c.clone();
            }
        }
    }
    std::env::temp_dir()
}

pub fn save(title: &str, body: &str, html: bool) -> Result<PathBuf, String> {
    save_to(&reports_dir(), title, body, html, timefmt::now_unix())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug("Space analyzer"), "space-analyzer");
        assert_eq!(slug("Public IP & ISP"), "public-ip-isp");
        assert_eq!(slug("???"), "report");
    }

    #[test]
    fn saves_text_and_escaped_html() {
        let dir = tempfile::tempdir().unwrap();
        let t = save_to(dir.path(), "Security check", "Firewall <ON> & fine", false, 1_796_200_000).unwrap();
        assert!(t.file_name().unwrap().to_string_lossy().starts_with("security-check-20261202"));
        let txt = fs::read_to_string(&t).unwrap();
        assert!(txt.starts_with("Kitbag - Security check"));
        assert!(txt.contains("Firewall <ON> & fine"));
        assert!(txt.contains("Generated: 2026-12-02"));
        let h = save_to(dir.path(), "Security check", "Firewall <ON> & fine", true, 1_796_200_000).unwrap();
        let html = fs::read_to_string(&h).unwrap();
        assert!(html.contains("Firewall &lt;ON&gt; &amp; fine"));
        assert!(!html.contains("<ON>"));
    }

    #[test]
    fn reports_dir_is_writable() {
        let d = reports_dir();
        assert!(d.exists());
    }
}
