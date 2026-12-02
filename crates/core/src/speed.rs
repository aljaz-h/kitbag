//! Internet speed test: downloads a test file and measures how fast it arrives.
//!
//! It contacts the internet only when run. The default is a 25 MB file from Cloudflare's
//! public speed-test endpoint; set `KITBAG_SPEED_URL` to test against your own server
//! instead (for example a file on an internal web server). It stops after 15 seconds or the
//! size cap, whichever comes first, so a slow or metered connection is not drained.
//! Proxy settings and the "no network lookups" policy are honoured.

use crate::diag::{Finding, Series, ToolReport};
use crate::disk::Progress;
use crate::http;
use std::io::Read;
use std::time::{Duration, Instant};

pub const DEFAULT_URL: &str = "https://speed.cloudflare.com/__down?bytes=25000000";
const MAX_BYTES: u64 = 30_000_000;
const MAX_SECS: u64 = 15;

#[derive(Debug, Clone)]
pub struct Measurement {
    pub url: String,
    pub bytes: u64,
    pub seconds: f64,
    /// Time until the first byte arrived.
    pub first_byte_ms: u128,
    /// Megabits per second for each second of the download.
    pub per_second: Vec<f32>,
}

impl Measurement {
    pub fn mbps(&self) -> f64 {
        mbps(self.bytes, self.seconds)
    }
}

pub fn mbps(bytes: u64, seconds: f64) -> f64 {
    if seconds <= 0.0 {
        0.0
    } else {
        bytes as f64 * 8.0 / 1_000_000.0 / seconds
    }
}

pub fn host_of(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).split(['/', '?', ':']).next().unwrap_or("").to_string()
}

/// A custom URL must be http(s) with a host; anything else is ignored.
pub fn pick_url(custom: Option<&str>) -> String {
    match custom.map(str::trim) {
        Some(u) if (u.starts_with("https://") || u.starts_with("http://")) && !host_of(u).is_empty() => u.to_string(),
        _ => DEFAULT_URL.to_string(),
    }
}

pub fn judge(m: &Measurement) -> Vec<Finding> {
    let speed = m.mbps();
    let detail = format!("{speed:.1} Mbit/s ({:.1} MB in {:.1} s from {}), first byte after {} ms.", m.bytes as f64 / 1_000_000.0, m.seconds, host_of(&m.url), m.first_byte_ms);
    let mut v = Vec::new();
    if m.bytes < 100_000 {
        v.push(Finding::bad("The test file did not download", format!("Only {} bytes arrived.", m.bytes)).advice("Run the Connection test to see where the connection breaks."));
        return v;
    }
    if speed < 1.0 {
        v.push(Finding::bad("Download speed is very low", detail).advice("Video calls and web pages will struggle. Try another place near the router, then restart the router; if it stays low, contact the internet provider.").guide("no-internet"));
    } else if speed < 10.0 {
        v.push(Finding::warn("Download speed is low", detail).advice("Fine for browsing, slow for video calls and large downloads. Check that nobody else is downloading, and test close to the router."));
    } else {
        v.push(Finding::ok("Download speed", detail));
    }
    if m.first_byte_ms > 1500 {
        v.push(Finding::warn("Slow to start", format!("The first data took {} ms to arrive.", m.first_byte_ms)).advice("High delay: check the Connection test for DNS or router problems."));
    }
    // Speed that collapses halfway points at Wi-Fi or a congested link.
    if m.per_second.len() >= 6 {
        let half = m.per_second.len() / 2;
        let (a, b) = m.per_second.split_at(half);
        let avg = |s: &[f32]| s.iter().sum::<f32>() / s.len() as f32;
        if avg(a) > 4.0 && avg(b) < avg(a) * 0.5 {
            v.push(Finding::warn("Speed dropped during the test", format!("{:.0} Mbit/s at first, {:.0} Mbit/s later.", avg(a), avg(b))).advice("An unstable link: Wi-Fi interference or another device using the connection."));
        }
    }
    v
}

pub fn measure(url: &str, p: &Progress) -> Result<Measurement, String> {
    let info = http::resolve_proxy();
    let agent = http::agent_for(url, Duration::from_secs(MAX_SECS + 10))?;
    let start = Instant::now();
    let resp = agent.get(url).call().map_err(|e| http::explain(&e, info.url.is_some()))?;
    let first_byte_ms = start.elapsed().as_millis();
    let mut reader = resp.into_reader();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    let mut per_second = Vec::new();
    let mut second_bytes = 0u64;
    let mut next_tick = Duration::from_secs(1);
    let began = Instant::now();
    loop {
        if p.is_cancelled() || total >= MAX_BYTES || began.elapsed() >= Duration::from_secs(MAX_SECS) {
            break;
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                total += n as u64;
                second_bytes += n as u64;
                while began.elapsed() >= next_tick {
                    per_second.push(mbps(second_bytes, 1.0) as f32);
                    second_bytes = 0;
                    next_tick += Duration::from_secs(1);
                }
            }
            Err(e) => {
                if total == 0 {
                    return Err(format!("the download failed: {e}"));
                }
                break;
            }
        }
    }
    Ok(Measurement { url: url.to_string(), bytes: total, seconds: began.elapsed().as_secs_f64(), first_byte_ms, per_second })
}

pub fn report(p: &Progress) -> Result<ToolReport, String> {
    let url = pick_url(std::env::var("KITBAG_SPEED_URL").ok().as_deref());
    let m = measure(&url, p)?;
    let mut r = ToolReport::new("Internet speed test");
    r.findings = judge(&m);
    if !m.per_second.is_empty() {
        r.series.push(Series { name: "Download speed".into(), unit: "Mbit/s".into(), values: m.per_second.clone(), max: 0.0 });
    }
    r.notes.push(format!("Downloaded {:.1} MB from {} (set KITBAG_SPEED_URL to use your own server). Upload speed is not measured.", m.bytes as f64 / 1_000_000.0, host_of(&url)));
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Severity;

    fn m(bytes: u64, secs: f64, fb: u128, ps: Vec<f32>) -> Measurement {
        Measurement { url: DEFAULT_URL.into(), bytes, seconds: secs, first_byte_ms: fb, per_second: ps }
    }

    #[test]
    fn arithmetic() {
        assert_eq!(mbps(12_500_000, 1.0), 100.0);
        assert_eq!(mbps(1, 0.0), 0.0);
    }

    #[test]
    fn only_http_urls_with_a_host_are_accepted() {
        assert_eq!(pick_url(Some("https://files.corp/test.bin")), "https://files.corp/test.bin");
        assert_eq!(pick_url(Some("ftp://x/y")), DEFAULT_URL);
        assert_eq!(pick_url(Some("https://")), DEFAULT_URL);
        assert_eq!(pick_url(Some("file:///etc/passwd")), DEFAULT_URL);
        assert_eq!(pick_url(None), DEFAULT_URL);
        assert_eq!(host_of("https://speed.cloudflare.com:443/__down?bytes=1"), "speed.cloudflare.com");
    }

    #[test]
    fn verdicts_by_speed() {
        assert_eq!(judge(&m(25_000_000, 2.0, 100, vec![]))[0].severity, Severity::Ok);
        assert_eq!(judge(&m(5_000_000, 10.0, 100, vec![]))[0].severity, Severity::Warn);
        assert_eq!(judge(&m(500_000, 10.0, 100, vec![]))[0].severity, Severity::Bad);
        assert_eq!(judge(&m(10, 1.0, 100, vec![]))[0].title, "The test file did not download");
    }

    #[test]
    fn detects_a_collapse_and_slow_start() {
        let v = judge(&m(25_000_000, 8.0, 3000, vec![80.0, 80.0, 80.0, 20.0, 20.0, 20.0]));
        assert!(v.iter().any(|f| f.title == "Speed dropped during the test"));
        assert!(v.iter().any(|f| f.title == "Slow to start"));
        let steady = judge(&m(25_000_000, 8.0, 100, vec![80.0; 6]));
        assert_eq!(steady.len(), 1);
    }
}
