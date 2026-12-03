//! Update check. Opt-in and read-only: Kitbag fetches a tiny `latest.json` (version, notes, link,
//! checksum) and tells you if it is newer. It never downloads or installs anything; you open the
//! release page and decide. Every release publishes `latest.json` next to the zip, so one
//! request is enough (no GitHub API, no rate limit trouble behind a shared office address).
//!
//! IT can turn the check off (`DisableUpdateCheck`) or point it at an internal copy of the file
//! (`UpdateUrl`). Off by default: Kitbag only checks when you click, or when you turn on
//! "check at start" (at most once a day).

use crate::{audit, http, policy};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::time::Duration;

pub const DEFAULT_FEED: &str = "https://github.com/aljaz-h/kitbag/releases/latest/download/latest.json";
const DAY: u64 = 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Info {
    pub version: String,
    /// Release page (https only).
    #[serde(default)]
    pub page: String,
    /// Direct link to the zip (https only).
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha256: String,
    /// Size of the zip in bytes (0 when the feed does not say).
    #[serde(default)]
    pub size: u64,
    /// The installer (.msi) for installed copies: size and checksum. Its address is never taken
    /// from the feed; see `selfupdate::asset_url`.
    #[serde(default)]
    pub msi_sha256: String,
    #[serde(default)]
    pub msi_size: u64,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub published: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Available(Info),
    UpToDate(String),
    /// This build is newer than the published one (a development build).
    Ahead(String),
}

/// Parse `1.2.3`, `v1.2.3` or `1.2.3-beta.1`. The pre-release part sorts before the release.
fn parse_version(v: &str) -> Option<([u64; 3], bool)> {
    let v = v.trim().trim_start_matches('v');
    let (core, pre) = match v.split_once('-') {
        Some((c, _)) => (c, true),
        None => (v, false),
    };
    let mut parts = core.split('.');
    let mut out = [0u64; 3];
    for slot in out.iter_mut() {
        *slot = parts.next()?.parse().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some((out, pre))
}

pub fn compare(a: &str, b: &str) -> Option<Ordering> {
    let (na, pa) = parse_version(a)?;
    let (nb, pb) = parse_version(b)?;
    Some(na.cmp(&nb).then_with(|| pb.cmp(&pa))) // a pre-release is older than its release
}

fn https_only(u: &str) -> bool {
    u.starts_with("https://") && !u.contains(char::is_whitespace)
}

pub fn parse_feed(text: &str) -> Result<Info, String> {
    let mut i: Info = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("the update information is not valid ({e})"))?;
    i.version = i.version.trim().trim_start_matches('v').to_string();
    if parse_version(&i.version).is_none() {
        return Err(format!("the update information has an odd version number ({:?})", i.version));
    }
    // Only ever hand out safe links.
    if !https_only(&i.page) {
        i.page.clear();
    }
    if !https_only(&i.url) {
        i.url.clear();
    }
    if !(i.sha256.len() == 64 && i.sha256.chars().all(|c| c.is_ascii_hexdigit())) {
        i.sha256.clear();
    }
    if !(i.msi_sha256.len() == 64 && i.msi_sha256.chars().all(|c| c.is_ascii_hexdigit())) {
        i.msi_sha256.clear();
    }
    i.notes = i.notes.chars().take(2000).collect();
    Ok(i)
}

pub fn judge(current: &str, info: Info) -> Status {
    match compare(current, &info.version) {
        Some(Ordering::Less) => Status::Available(info),
        Some(Ordering::Greater) => Status::Ahead(info.version),
        _ => Status::UpToDate(info.version),
    }
}

pub fn feed_url() -> String {
    #[cfg(feature = "update-test")]
    if let Ok(base) = std::env::var("KITBAG_UPDATE_TEST_BASE") {
        return format!("{}/latest.json", base.trim_end_matches('/'));
    }
    policy::current().text(policy::UPDATE_URL).unwrap_or_else(|| DEFAULT_FEED.to_string())
}

/// Ask the feed. Manual and automatic checks both come through here.
pub fn check(current: &str) -> Result<Status, String> {
    if policy::current().updates_disabled() {
        return Err("Blocked: the update check is turned off by your organisation.".into());
    }
    let url = feed_url();
    #[cfg(feature = "update-test")]
    let test_feed = std::env::var("KITBAG_UPDATE_TEST_BASE").is_ok();
    #[cfg(not(feature = "update-test"))]
    let test_feed = false;
    if !https_only(&url) && !test_feed {
        return Err("The update address in policy must start with https://".into());
    }
    let result = http::get_text(&url, Duration::from_secs(10))
        .map_err(|e| {
            if e.contains("HTTP 404") {
                "No update information has been published at that address yet (HTTP 404).".to_string()
            } else {
                format!("Could not check for updates: {e}")
            }
        })
        .and_then(|t| parse_feed(&t))
        .map(|i| judge(current, i));
    audit::record("update-check", &url, &match &result {
        Ok(Status::Available(i)) => format!("newer version {} available", i.version),
        Ok(Status::UpToDate(_)) | Ok(Status::Ahead(_)) => "up to date".to_string(),
        Err(e) => format!("failed: {e}"),
    });
    result
}

/// Is an automatic check due? At most once per day.
pub fn due(last_check_unix: u64, now_unix: u64) -> bool {
    now_unix.saturating_sub(last_check_unix) >= DAY
}

pub fn summarise(s: &Status) -> String {
    match s {
        Status::Available(i) => format!("Version {} is available.", i.version),
        Status::UpToDate(v) => format!("You have the latest version ({v})."),
        Status::Ahead(v) => format!("This build is newer than the latest release ({v})."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(compare("0.10.0", "0.9.0"), Some(Ordering::Greater));
        assert_eq!(compare("0.3.0", "0.3.1"), Some(Ordering::Less));
        assert_eq!(compare("v1.0.0", "1.0.0"), Some(Ordering::Equal));
        assert_eq!(compare("1.0.0-beta.1", "1.0.0"), Some(Ordering::Less));
        assert_eq!(compare("2.0.0", "1.99.99"), Some(Ordering::Greater));
        assert_eq!(compare("1.0", "1.0.0"), None);
        assert_eq!(compare("abc", "1.0.0"), None);
    }

    #[test]
    fn feed_is_parsed_and_unsafe_links_are_dropped() {
        let i = parse_feed(r#"{"version":"v0.4.0","page":"https://github.com/x/y/releases/tag/v0.4.0","url":"javascript:alert(1)",
            "sha256":"abc","notes":"Faster.","published":"2026-12-10"}"#).unwrap();
        assert_eq!(i.version, "0.4.0");
        assert!(i.page.starts_with("https://"));
        assert_eq!(i.url, "");
        assert_eq!(i.sha256, "");
        let ok = format!(r#"{{"version":"1.0.0","sha256":"{}"}}"#, "a".repeat(64));
        assert_eq!(parse_feed(&ok).unwrap().sha256.len(), 64);
    }

    #[test]
    fn bad_feeds_are_rejected() {
        assert!(parse_feed("<html>proxy login</html>").is_err());
        assert!(parse_feed(r#"{"version":"soon"}"#).is_err());
        assert!(parse_feed(r#"{"notes":"x"}"#).is_err());
    }

    #[test]
    fn judging_versions() {
        let info = |v: &str| parse_feed(&format!(r#"{{"version":"{v}"}}"#)).unwrap();
        assert!(matches!(judge("0.3.0", info("0.4.0")), Status::Available(_)));
        assert!(matches!(judge("0.4.0", info("0.4.0")), Status::UpToDate(_)));
        assert!(matches!(judge("0.5.0", info("0.4.0")), Status::Ahead(_)));
    }

    #[test]
    fn automatic_checks_run_at_most_daily() {
        assert!(due(0, 1_000_000));
        assert!(!due(1_000_000, 1_000_000 + 3600));
        assert!(due(1_000_000, 1_000_000 + DAY));
    }

    #[test]
    fn notes_are_capped() {
        let big = "x".repeat(5000);
        let i = parse_feed(&format!(r#"{{"version":"1.0.0","notes":"{big}"}}"#)).unwrap();
        assert_eq!(i.notes.len(), 2000);
    }
}
