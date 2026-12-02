use serde::Serialize;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
pub struct PortResult {
    pub host: String,
    pub port: u16,
    pub open: bool,
    pub latency_ms: Option<u128>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DnsResult {
    pub host: String,
    pub addresses: Vec<IpAddr>,
    pub elapsed_ms: u128,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub detail: String,
    pub elapsed_ms: u128,
}

/// Try a TCP connection to host:port.
pub fn check_port(host: &str, port: u16, timeout: Duration) -> PortResult {
    let start = Instant::now();
    let mut result = PortResult {
        host: host.to_string(),
        port,
        open: false,
        latency_ms: None,
        error: None,
    };
    let addrs: Vec<SocketAddr> = match (host, port).to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(e) => {
            result.error = Some(format!("DNS: {e}"));
            return result;
        }
    };
    let mut last_err = String::from("no addresses resolved");
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(_) => {
                result.open = true;
                result.latency_ms = Some(start.elapsed().as_millis());
                return result;
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    result.error = Some(last_err);
    result
}

/// Scan many ports concurrently (simple thread-per-chunk worker pool).
pub fn scan_ports(host: &str, ports: &[u16], timeout: Duration, workers: usize) -> Vec<PortResult> {
    let workers = workers.clamp(1, 256);
    let (tx, rx) = mpsc::channel();
    let chunk = ports.len().div_ceil(workers).max(1);
    let mut handles = Vec::new();
    for part in ports.chunks(chunk) {
        let tx = tx.clone();
        let host = host.to_string();
        let part = part.to_vec();
        handles.push(thread::spawn(move || {
            for p in part {
                let _ = tx.send(check_port(&host, p, timeout));
            }
        }));
    }
    drop(tx);
    let mut out: Vec<PortResult> = rx.into_iter().collect();
    for h in handles {
        let _ = h.join();
    }
    out.sort_by_key(|r| r.port);
    out
}

/// Parse "80,443,8000-8010" into a sorted, de-duplicated port list.
pub fn parse_ports(spec: &str) -> Result<Vec<u16>, String> {
    let mut out = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some((a, b)) = part.split_once('-') {
            let a: u16 = a.trim().parse().map_err(|_| format!("bad port: {a}"))?;
            let b: u16 = b.trim().parse().map_err(|_| format!("bad port: {b}"))?;
            if a > b {
                return Err(format!("bad range: {part}"));
            }
            out.extend(a..=b);
        } else {
            out.push(part.parse().map_err(|_| format!("bad port: {part}"))?);
        }
    }
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        return Err("no ports given".into());
    }
    Ok(out)
}

/// Resolve a hostname using the OS resolver (same path most apps use).
pub fn dns_lookup(host: &str) -> DnsResult {
    let start = Instant::now();
    match (host, 0).to_socket_addrs() {
        Ok(it) => {
            let mut addresses: Vec<IpAddr> = it.map(|s| s.ip()).collect();
            addresses.sort();
            addresses.dedup();
            DnsResult {
                host: host.into(),
                addresses,
                elapsed_ms: start.elapsed().as_millis(),
                error: None,
            }
        }
        Err(e) => DnsResult {
            host: host.into(),
            addresses: vec![],
            elapsed_ms: start.elapsed().as_millis(),
            error: Some(e.to_string()),
        },
    }
}

/// "Network doctor": walks up the stack so you can see where connectivity breaks.
/// 1) raw IP reachable  2) DNS works  3) a real HTTPS port is reachable by name.
pub fn network_doctor() -> Vec<Check> {
    let t = Duration::from_secs(3);
    let mut checks = Vec::new();

    for (name, host, port) in [
        ("Internet (Cloudflare 1.1.1.1:443)", "1.1.1.1", 443u16),
        ("Internet (Google 8.8.8.8:53)", "8.8.8.8", 53u16),
    ] {
        let r = check_port(host, port, t);
        checks.push(Check {
            name: name.into(),
            ok: r.open,
            detail: match (&r.latency_ms, &r.error) {
                (Some(ms), _) => format!("connected in {ms} ms"),
                (_, Some(e)) => e.clone(),
                _ => String::new(),
            },
            elapsed_ms: r.latency_ms.unwrap_or(0),
        });
    }

    let d = dns_lookup("example.com");
    checks.push(Check {
        name: "DNS resolution (example.com)".into(),
        ok: d.error.is_none() && !d.addresses.is_empty(),
        detail: match &d.error {
            Some(e) => e.clone(),
            None => format!("{} address(es) in {} ms", d.addresses.len(), d.elapsed_ms),
        },
        elapsed_ms: d.elapsed_ms,
    });

    let r = check_port("example.com", 443, t);
    checks.push(Check {
        name: "HTTPS by name (example.com:443)".into(),
        ok: r.open,
        detail: match (&r.latency_ms, &r.error) {
            (Some(ms), _) => format!("connected in {ms} ms"),
            (_, Some(e)) => e.clone(),
            _ => String::new(),
        },
        elapsed_ms: r.latency_ms.unwrap_or(0),
    });

    checks
}

/// Plain-English interpretation of doctor results.
pub fn diagnose(checks: &[Check]) -> String {
    let ip_ok = checks.iter().take(2).any(|c| c.ok);
    let dns_ok = checks.get(2).map(|c| c.ok).unwrap_or(false);
    let https_ok = checks.get(3).map(|c| c.ok).unwrap_or(false);
    match (ip_ok, dns_ok, https_ok) {
        (true, true, true) => "Everything looks healthy.".into(),
        // Corporate firewalls often block public DNS / 1.1.1.1 but allow normal HTTPS.
        (false, true, true) => "Web access works. Direct connections to public DNS/Cloudflare are blocked (normal on many corporate networks).".into(),
        (true, false, _) => "Internet is reachable by IP but DNS is failing. Check DNS server settings, VPN or a filtering/proxy service.".into(),
        (true, true, false) => "IP and DNS work but HTTPS is blocked. Check firewall, proxy or captive portal.".into(),
        (false, _, _) => "No outbound connectivity. Check cable/Wi-Fi, IP/gateway settings, and whether the firewall or router is blocking traffic.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_specs() {
        assert_eq!(parse_ports("80, 443,8000-8002,80").unwrap(), vec![80, 443, 8000, 8001, 8002]);
        assert!(parse_ports("").is_err());
        assert!(parse_ports("90-80").is_err());
        assert!(parse_ports("abc").is_err());
    }

    #[test]
    fn local_listener_detected() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let r = check_port("127.0.0.1", port, Duration::from_secs(1));
        assert!(r.open);
        drop(l);
        let results = scan_ports("127.0.0.1", &[port], Duration::from_millis(300), 4);
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn diagnose_cases() {
        let mk = |ok: [bool; 4]| -> Vec<Check> {
            ok.iter()
                .map(|&o| Check { name: String::new(), ok: o, detail: String::new(), elapsed_ms: 0 })
                .collect()
        };
        assert!(diagnose(&mk([true, true, true, true])).contains("healthy"));
        assert!(diagnose(&mk([true, true, false, false])).contains("DNS"));
        assert!(diagnose(&mk([false, false, false, false])).contains("No outbound"));
        // Firewall blocks raw IP checks but HTTPS by name works: must NOT say "no connectivity".
        assert!(diagnose(&mk([false, false, true, true])).contains("Web access works"));
    }
}
