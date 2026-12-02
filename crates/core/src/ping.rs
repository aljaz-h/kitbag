//! Repeated ping with live statistics, for catching connections that drop now and then.

use crate::platform::run_capture;
use serde::Serialize;

/// Round-trip time in ms from the output of one `ping`, or `None` if it was lost.
pub fn parse_ping_ms(output: &str) -> Option<f64> {
    for line in output.lines() {
        let l = line.to_lowercase();
        // "time=12ms", "time<1ms", "time=12.3 ms"
        if let Some(i) = l.find("time") {
            let rest = &l[i + 4..];
            let less_than = rest.starts_with('<');
            let rest = rest.strip_prefix('=').or_else(|| rest.strip_prefix('<'))?;
            let num: String = rest.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            if let Ok(v) = num.parse::<f64>() {
                let ttl_present = l.contains("ttl");
                // "Destination host unreachable" replies carry no ttl on Windows.
                if ttl_present || l.contains("bytes") {
                    return Some(if less_than { 0.5 } else { v });
                }
            }
        }
    }
    None
}

/// One probe with a timeout. Host is validated; it is passed as an argument, never to a shell.
pub fn ping_once(host: &str, timeout_ms: u32) -> Option<f64> {
    if !valid_host(host) {
        return None;
    }
    #[cfg(windows)]
    let out = run_capture("ping", &["-n", "1", "-w", &timeout_ms.to_string(), host]);
    #[cfg(not(windows))]
    let out = run_capture("ping", &["-c", "1", "-W", &((timeout_ms / 1000).max(1)).to_string(), host]);
    out.ok().and_then(|o| parse_ping_ms(&o))
}

pub fn valid_host(host: &str) -> bool {
    !host.is_empty() && host.len() <= 253 && !host.starts_with('-') && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PingStats {
    pub sent: usize,
    pub lost: usize,
    pub loss_percent: f64,
    pub min_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub max_ms: Option<f64>,
    /// Average change between consecutive replies.
    pub jitter_ms: Option<f64>,
    pub verdict: String,
}

pub fn stats(samples: &[Option<f64>]) -> PingStats {
    let replies: Vec<f64> = samples.iter().flatten().copied().collect();
    let sent = samples.len();
    let lost = sent - replies.len();
    let loss = if sent == 0 { 0.0 } else { lost as f64 * 100.0 / sent as f64 };
    let min = replies.iter().cloned().reduce(f64::min);
    let max = replies.iter().cloned().reduce(f64::max);
    let avg = if replies.is_empty() { None } else { Some(replies.iter().sum::<f64>() / replies.len() as f64) };
    let jitter = if replies.len() < 2 {
        None
    } else {
        Some(replies.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (replies.len() - 1) as f64)
    };
    let verdict = if sent < 5 {
        "Collecting samples...".to_string()
    } else if replies.is_empty() {
        "No replies at all: the host is unreachable or blocks ping.".to_string()
    } else if loss >= 5.0 {
        format!("{loss:.0}% of packets are being lost. That is enough to break calls and video.")
    } else if jitter.is_some_and(|j| j > 30.0) {
        "Replies arrive, but delay is very uneven (high jitter). Expect choppy calls.".to_string()
    } else if avg.is_some_and(|a| a > 150.0) {
        "The connection works but is slow to respond.".to_string()
    } else if loss > 0.0 {
        format!("A little packet loss ({loss:.1}%). Keep watching.")
    } else {
        "Stable: no packet loss and steady response times.".to_string()
    };
    PingStats { sent, lost, loss_percent: loss, min_ms: min, avg_ms: avg, max_ms: max, jitter_ms: jitter, verdict }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_and_linux() {
        assert_eq!(parse_ping_ms("Reply from 1.1.1.1: bytes=32 time=12ms TTL=57"), Some(12.0));
        assert_eq!(parse_ping_ms("Reply from 127.0.0.1: bytes=32 time<1ms TTL=128"), Some(0.5));
        assert_eq!(parse_ping_ms("64 bytes from 1.1.1.1: icmp_seq=1 ttl=57 time=12.3 ms"), Some(12.3));
        assert_eq!(parse_ping_ms("Request timed out."), None);
        assert_eq!(parse_ping_ms("Reply from 10.0.0.1: Destination host unreachable."), None);
        assert_eq!(parse_ping_ms(""), None);
    }

    #[test]
    fn stats_and_verdicts() {
        let good: Vec<Option<f64>> = (0..20).map(|i| Some(10.0 + (i % 2) as f64)).collect();
        let s = stats(&good);
        assert_eq!(s.lost, 0);
        assert!(s.verdict.starts_with("Stable"), "{}", s.verdict);
        let mut lossy = good.clone();
        for i in [3, 7, 11] {
            lossy[i] = None;
        }
        let s = stats(&lossy);
        assert_eq!(s.lost, 3);
        assert!(s.verdict.contains("lost"), "{}", s.verdict);
        assert!(stats(&[None; 10]).verdict.contains("No replies"));
        assert!(stats(&[Some(1.0)]).verdict.contains("Collecting"));
        let jittery: Vec<Option<f64>> = (0..20).map(|i| Some(if i % 2 == 0 { 10.0 } else { 120.0 })).collect();
        assert!(stats(&jittery).verdict.contains("jitter"));
    }

    #[test]
    fn rejects_option_injection() {
        assert!(!valid_host("-n 5"));
        assert_eq!(ping_once("-f", 500), None);
    }
}
