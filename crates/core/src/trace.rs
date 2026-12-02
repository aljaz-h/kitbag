//! Traceroute: shows every router between this PC and a destination, with round-trip times.
//!
//! Uses the OS tool (`tracert` on Windows, `traceroute` elsewhere) so it needs no admin rights
//! and no packet driver; this module only starts it and parses the output.

use crate::platform::run_capture;
use serde::Serialize;
use std::net::{IpAddr, ToSocketAddrs};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hop {
    pub number: u32,
    /// Address of the router, `None` when it never answered ("* * *").
    pub addr: Option<String>,
    /// One entry per probe; `None` = that probe timed out.
    pub rtts_ms: Vec<Option<f64>>,
}

impl Hop {
    pub fn avg_ms(&self) -> Option<f64> {
        let v: Vec<f64> = self.rtts_ms.iter().flatten().copied().collect();
        if v.is_empty() {
            None
        } else {
            Some(v.iter().sum::<f64>() / v.len() as f64)
        }
    }
    pub fn loss_percent(&self) -> f64 {
        if self.rtts_ms.is_empty() {
            return 100.0;
        }
        let lost = self.rtts_ms.iter().filter(|r| r.is_none()).count();
        lost as f64 * 100.0 / self.rtts_ms.len() as f64
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceResult {
    pub host: String,
    pub hops: Vec<Hop>,
    /// Did the last hop answer from the destination itself?
    pub reached: bool,
    pub summary: String,
    pub error: Option<String>,
}

/// Parse the text printed by `tracert -d` or `traceroute -n`. Unknown lines are ignored.
pub fn parse_trace(output: &str) -> Vec<Hop> {
    let mut hops = Vec::new();
    for line in output.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        let Some(first) = toks.first() else { continue };
        let Ok(number) = first.parse::<u32>() else { continue };
        let mut rtts: Vec<Option<f64>> = Vec::new();
        let mut addr: Option<String> = None;
        let mut i = 1;
        while i < toks.len() {
            let t = toks[i];
            if t == "*" {
                rtts.push(None);
            } else if t == "ms" {
                // handled with the preceding number
            } else if toks.get(i + 1) == Some(&"ms") || t.ends_with("ms") {
                let num = t.trim_start_matches('<').trim_end_matches("ms");
                if let Ok(v) = num.parse::<f64>() {
                    rtts.push(Some(v));
                }
            } else if let Ok(ip) = t.trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')').parse::<IpAddr>() {
                if addr.is_none() {
                    addr = Some(ip.to_string());
                }
            }
            i += 1;
        }
        // A real hop line has either probes or an address.
        if rtts.is_empty() && addr.is_none() {
            continue;
        }
        hops.push(Hop { number, addr, rtts_ms: rtts });
    }
    hops
}

/// Plain-language reading of the result.
pub fn summarize(hops: &[Hop], reached: bool) -> String {
    if hops.is_empty() {
        return "No hops were reported.".into();
    }
    if reached {
        let slow = hops.iter().filter_map(|h| h.avg_ms().map(|a| (h.number, a))).fold(None, |best: Option<(u32, f64)>, x| match best {
            Some(b) if b.1 >= x.1 => Some(b),
            _ => Some(x),
        });
        let last = hops.last().and_then(|h| h.avg_ms()).unwrap_or(0.0);
        return match slow {
            Some((n, a)) if a > 100.0 && (a - last).abs() > 1.0 && n as usize != hops.len() => format!(
                "Destination reached in {} hops (~{last:.0} ms). Hop {n} was slowest at ~{a:.0} ms; routers often answer trace probes slowly even when traffic flows fine."
            , hops.len()),
            _ => format!("Destination reached in {} hops (~{last:.0} ms).", hops.len()),
        };
    }
    // Where do the silent hops start?
    let last_good = hops.iter().rev().find(|h| h.addr.is_some());
    let trailing_silent = hops.iter().rev().take_while(|h| h.addr.is_none()).count();
    match last_good {
        Some(h) if trailing_silent >= 2 => format!(
            "Traffic stops after hop {} ({}). The next {} hops never answered: the problem is at or just beyond that router (or it blocks trace probes).",
            h.number,
            h.addr.as_deref().unwrap_or("?"),
            trailing_silent
        ),
        Some(_) => "The trace ended before reaching the destination.".into(),
        None => "Nothing answered, not even your own gateway. Check the local network connection.".into(),
    }
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('-')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'))
}

/// Trace the route to `host`. Takes up to a minute or two when hops are silent.
pub fn trace(host: &str, max_hops: u32) -> TraceResult {
    let host = host.trim().to_string();
    let fail = |msg: String| TraceResult {
        host: host.clone(),
        hops: vec![],
        reached: false,
        summary: String::new(),
        error: Some(msg),
    };
    if !valid_host(&host) {
        return fail("Enter a hostname or IP address (letters, digits, dots and dashes only).".into());
    }
    let target: Option<IpAddr> = (host.as_str(), 0).to_socket_addrs().ok().and_then(|mut a| a.next()).map(|s| s.ip());
    if target.is_none() {
        return fail(format!("Could not resolve {host}"));
    }
    let max = max_hops.clamp(1, 64).to_string();
    #[cfg(windows)]
    let out = run_capture("tracert", &["-d", "-h", &max, "-w", "1500", &host]);
    #[cfg(not(windows))]
    let out = run_capture("traceroute", &["-n", "-m", &max, "-w", "2", "-q", "3", &host]);
    let text = match out {
        Ok(t) => t,
        Err(e) => return fail(format!("Could not start the trace tool: {e}")),
    };
    let hops = parse_trace(&text);
    if hops.is_empty() {
        let msg = text.trim();
        return fail(if msg.is_empty() { "The trace tool printed nothing.".into() } else { msg.to_string() });
    }
    let reached = match (hops.last().and_then(|h| h.addr.as_deref()), target) {
        (Some(a), Some(t)) => a.parse::<IpAddr>().ok() == Some(t),
        _ => false,
    };
    let summary = summarize(&hops, reached);
    TraceResult { host, hops, reached, summary, error: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: &str = "\nTracing route to example.com [93.184.216.34]\nover a maximum of 30 hops:\n\n  1    <1 ms    <1 ms    <1 ms  192.168.1.1\n  2     9 ms     8 ms    10 ms  10.20.0.1\n  3     *        *        *     Request timed out.\n  4    21 ms    22 ms    20 ms  93.184.216.34\n\nTrace complete.\n";
    const LIN: &str = "traceroute to example.com (93.184.216.34), 30 hops max\n 1  192.168.1.1  0.512 ms  0.480 ms  0.466 ms\n 2  * * *\n 3  10.0.0.1  5.1 ms  * 5.3 ms\n";

    #[test]
    fn parses_windows_output() {
        let h = parse_trace(WIN);
        assert_eq!(h.len(), 4);
        assert_eq!(h[0].addr.as_deref(), Some("192.168.1.1"));
        assert_eq!(h[0].rtts_ms, vec![Some(1.0), Some(1.0), Some(1.0)]);
        assert_eq!(h[2].addr, None);
        assert_eq!(h[2].loss_percent(), 100.0);
        assert_eq!(h[3].addr.as_deref(), Some("93.184.216.34"));
    }

    #[test]
    fn parses_linux_output_with_partial_loss() {
        let h = parse_trace(LIN);
        assert_eq!(h.len(), 3);
        assert_eq!(h[1].addr, None);
        assert_eq!(h[2].rtts_ms, vec![Some(5.1), None, Some(5.3)]);
        assert!((h[2].loss_percent() - 33.333).abs() < 0.1);
        assert!((h[2].avg_ms().unwrap() - 5.2).abs() < 0.01);
    }

    #[test]
    fn ignores_header_lines() {
        assert!(parse_trace("Tracing route to x\nover a maximum of 30 hops:\n").is_empty());
    }

    #[test]
    fn summary_explains_where_it_stops() {
        let mut hops = parse_trace(LIN);
        hops.truncate(2);
        hops.push(Hop { number: 3, addr: None, rtts_ms: vec![None; 3] });
        let s = summarize(&hops, false);
        assert!(s.contains("stops") || s.contains("ended"), "{s}");
        let ok = summarize(&parse_trace(WIN), true);
        assert!(ok.contains("reached in 4 hops"), "{ok}");
    }

    #[test]
    fn rejects_option_injection() {
        assert!(!valid_host("-f"));
        assert!(!valid_host("a b"));
        assert!(trace("-w 1", 5).error.is_some());
        assert!(valid_host("example.com") && valid_host("2001:db8::1"));
    }
}
