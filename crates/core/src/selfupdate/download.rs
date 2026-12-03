//! Downloading release files: HTTPS from this repository only, with progress and Cancel.

use crate::http;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Hard ceiling when the size is not known in advance.
pub const MAX_DOWNLOAD: u64 = 64 * 1024 * 1024;

#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
}

impl Progress {
    pub fn new() -> Arc<Progress> {
        Arc::new(Progress::default())
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn fraction(&self) -> f32 {
        let t = self.total.load(Ordering::Relaxed);
        if t == 0 {
            0.0
        } else {
            (self.done.load(Ordering::Relaxed) as f32 / t as f32).min(1.0)
        }
    }
}

pub const CANCELLED: &str = "Cancelled.";

/// Plain-language reasons for the failures people actually hit.
pub fn explain_status(code: u16, rate_limit_remaining: Option<&str>) -> String {
    match code {
        404 => "That file is not part of the release (HTTP 404). The release may still be uploading; try again in a few minutes, or use the release page.".into(),
        403 | 429 if rate_limit_remaining == Some("0") || code == 429 => "GitHub is limiting requests from this network right now. Wait a while and try again.".into(),
        _ => format!("The download server answered HTTP {code}."),
    }
}

/// Download `url` into memory. `expected` is the size the release says the file has (0 = unknown).
pub fn fetch(url: &str, expected: u64, progress: &Progress) -> Result<Vec<u8>, String> {
    super::allowed()?;
    if !super::url_allowed(url) {
        return Err("Kitbag only downloads updates from its own GitHub releases over HTTPS.".into());
    }
    let cap = if expected > 0 { expected } else { MAX_DOWNLOAD }.min(MAX_DOWNLOAD);
    let info = http::resolve_proxy();
    let via_proxy = info.url.is_some();
    let agent = http::agent_for(url, Duration::from_secs(900))?;
    let resp = match agent.get(url).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => return Err(explain_status(code, r.header("x-ratelimit-remaining"))),
        Err(e) => return Err(http::explain(&e, via_proxy)),
    };
    // A redirect must not take us somewhere unencrypted.
    #[cfg(not(feature = "update-test"))]
    if !resp.get_url().starts_with("https://") {
        return Err("The download was redirected to an unencrypted address, so it was refused.".into());
    }
    if let Some(len) = resp.header("Content-Length").and_then(|v| v.parse::<u64>().ok()) {
        if len > cap {
            return Err(format!("The file is larger than expected ({len} bytes), so it was refused."));
        }
        progress.total.store(len, Ordering::Relaxed);
    } else if expected > 0 {
        progress.total.store(expected, Ordering::Relaxed);
    }
    let mut reader = resp.into_reader();
    let mut data = Vec::with_capacity(expected.min(MAX_DOWNLOAD) as usize);
    let mut buf = [0u8; 32 * 1024];
    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        let n = reader.read(&mut buf).map_err(|e| format!("The download was interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        progress.done.store(data.len() as u64, Ordering::Relaxed);
        if data.len() as u64 > cap {
            return Err("The file is larger than expected, so it was refused.".into());
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_are_explained_in_plain_words() {
        assert!(explain_status(404, None).contains("not part of the release"));
        assert!(explain_status(403, Some("0")).contains("limiting"));
        assert!(explain_status(429, None).contains("limiting"));
        assert!(explain_status(403, Some("57")).contains("HTTP 403"));
    }

    #[cfg(not(feature = "update-test"))]
    #[test]
    fn foreign_and_plain_http_addresses_are_refused_before_any_request() {
        let p = Progress::default();
        assert!(fetch("http://github.com/aljaz-h/kitbag/releases/download/v1.0.0/x.zip", 10, &p).unwrap_err().contains("only downloads"));
        assert!(fetch("https://example.com/x.zip", 10, &p).unwrap_err().contains("only downloads"));
    }

    #[test]
    fn progress_fraction() {
        let p = Progress::default();
        assert_eq!(p.fraction(), 0.0);
        p.total.store(200, Ordering::Relaxed);
        p.done.store(50, Ordering::Relaxed);
        assert!((p.fraction() - 0.25).abs() < 1e-6);
    }
}
