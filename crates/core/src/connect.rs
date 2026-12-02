//! Connection test: walks from the network adapter up to a secure web page and says which
//! step breaks, then measures packet loss to the router and to the internet.
//!
//! The adapter and router steps stay on the local network. The DNS, web and internet-ping
//! steps contact the internet, run only when you ask, and go through the same proxy handling
//! as the rest of Kitbag.

use crate::diag::{Finding, Series, Table, ToolReport};
use crate::disk::Progress;
use crate::http;
use crate::ping::{self, PingStats};
use serde_json::Value;
use std::net::{ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ DNS over UDP

/// A minimal DNS "A" query for `name`.
pub fn build_dns_query(id: u16, name: &str) -> Option<Vec<u8>> {
    if name.is_empty() || name.len() > 253 {
        return None;
    }
    let mut p = Vec::with_capacity(32 + name.len());
    p.extend_from_slice(&id.to_be_bytes());
    p.extend_from_slice(&[0x01, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0]);
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 || !label.is_ascii() {
            return None;
        }
        p.push(label.len() as u8);
        p.extend_from_slice(label.as_bytes());
    }
    p.push(0);
    p.extend_from_slice(&[0, 1, 0, 1]);
    Some(p)
}

#[derive(Debug, Clone, PartialEq)]
pub struct DnsAnswer {
    /// 0 = no error, 2 = server failure, 3 = name does not exist, 5 = refused
    pub rcode: u8,
    pub answers: u16,
}

pub fn parse_dns_response(id: u16, packet: &[u8]) -> Option<DnsAnswer> {
    if packet.len() < 12 || u16::from_be_bytes([packet[0], packet[1]]) != id {
        return None;
    }
    let flags = u16::from_be_bytes([packet[2], packet[3]]);
    if flags & 0x8000 == 0 {
        return None;
    }
    Some(DnsAnswer { rcode: (flags & 0x000F) as u8, answers: u16::from_be_bytes([packet[6], packet[7]]) })
}

#[derive(Debug, Clone, PartialEq)]
pub struct DnsProbe {
    pub server: String,
    /// Round trip in ms and what the server said, or why nothing came back.
    pub result: Result<(u128, DnsAnswer), String>,
}

pub fn probe_dns(server: &str, name: &str, timeout: Duration) -> DnsProbe {
    let id = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(7) as u16) ^ 0x4b42;
    let run = || -> Result<(u128, DnsAnswer), String> {
        let query = build_dns_query(id, name).ok_or("bad name")?;
        let addr = (server, 53).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("bad server address")?;
        let sock = UdpSocket::bind(if addr.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).map_err(|e| e.to_string())?;
        sock.set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
        let start = Instant::now();
        sock.send_to(&query, addr).map_err(|e| e.to_string())?;
        let mut buf = [0u8; 512];
        let (n, _) = sock.recv_from(&mut buf).map_err(|_| "no answer".to_string())?;
        let ms = start.elapsed().as_millis();
        parse_dns_response(id, &buf[..n]).map(|a| (ms, a)).ok_or_else(|| "unreadable answer".to_string())
    };
    DnsProbe { server: server.into(), result: run() }
}

// ------------------------------------------------------------------ judging

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub adapters_up: Option<usize>,
    pub ip: Option<String>,
    pub gateway: Option<String>,
    pub dns_servers: Vec<String>,
    /// Some adapter holds a 169.254.x.x address (no answer from DHCP).
    pub apipa: bool,
}

#[derive(Debug, Clone)]
pub enum Web {
    Skipped,
    Ok(u128),
    /// The test page returned something else: a sign-in page.
    Portal,
    Failed(String),
}

#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub config: Config,
    pub router: Option<PingStats>,
    pub internet: Option<PingStats>,
    pub dns: Vec<DnsProbe>,
    /// Which of `dns` are the servers this PC is configured to use.
    pub system_dns_ms: Option<Result<u128, String>>,
    pub portal: Option<Web>,
    pub https: Option<Web>,
    pub proxy: Option<String>,
}

fn ping_finding(label: &str, s: &PingStats, hint_bad: &str) -> Finding {
    let detail = format!("{} sent, {} lost ({:.0}%), average {}, jitter {}.", s.sent, s.lost, s.loss_percent, s.avg_ms.map(|a| format!("{a:.0} ms")).unwrap_or("-".into()), s.jitter_ms.map(|j| format!("{j:.0} ms")).unwrap_or("-".into()));
    if s.lost == s.sent && s.sent > 0 {
        Finding::bad(format!("{label}: no answer"), detail).advice(hint_bad)
    } else if s.loss_percent >= 5.0 {
        Finding::bad(format!("{label}: packet loss"), detail).advice(hint_bad).guide("no-internet")
    } else if s.jitter_ms.is_some_and(|j| j > 30.0) || s.avg_ms.is_some_and(|a| a > 150.0) {
        Finding::warn(format!("{label}: slow or uneven"), detail).advice(hint_bad)
    } else if s.loss_percent > 0.0 {
        Finding::warn(format!("{label}: a little packet loss"), detail).advice("Repeat the test; if it keeps happening, check the cable or Wi-Fi signal.")
    } else {
        Finding::ok(label, detail)
    }
}

pub fn judge(f: &Facts) -> Vec<Finding> {
    let mut v = Vec::new();
    let c = &f.config;

    match c.adapters_up {
        Some(0) => {
            v.push(Finding::bad("No network connection", "No network adapter is connected.").advice("Check the cable, the Wi-Fi switch, airplane mode and that the adapter is enabled (Network Connections).").guide("no-internet"));
            return v;
        }
        Some(n) => v.push(Finding::ok("Network adapter", format!("{n} adapter(s) connected."))),
        None => v.push(Finding::unknown("Network adapter", "could not be read")),
    }

    if c.apipa && c.gateway.is_none() {
        v.push(Finding::bad("No address from the router", "The PC gave itself a 169.254.x.x address because nothing answered its request.").advice("The router or DHCP server is not answering. Check the cable or Wi-Fi, restart the router, then use \"Release and renew IP address\" in One-click fixes.").page("FixIt").guide("no-internet"));
        return v;
    }
    match (&c.ip, &c.gateway) {
        (Some(ip), Some(gw)) => v.push(Finding::ok("Address and router", format!("This PC is {ip}, router {gw}."))),
        (_, None) => v.push(Finding::warn("No default router", "The PC has no gateway, so it can only reach its own network.").advice("Check the IP settings: automatic (DHCP) is right for almost everyone.")),
        _ => {}
    }

    // Many networks (cloud VMs, hardened offices) drop ping. If web pages load, a silent ping
    // is not a fault.
    let web_works = matches!(f.https, Some(Web::Ok(_)));
    let ping_blocked = |label: &str, s: &PingStats| -> Option<Finding> {
        (web_works && s.sent > 0 && s.lost == s.sent).then(|| Finding::info(format!("{label}: does not answer ping"), "No reply to ping, but secure web pages load, so ping is most likely blocked on this network. That is not a fault."))
    };
    if let Some(s) = &f.router {
        if let Some(i) = ping_blocked("Router", s) {
            v.push(i);
        } else {
            v.push(ping_finding("Router", s, "The problem is between this PC and the router: check the cable, move closer to the Wi-Fi access point, or restart the router."));
        }
    }
    if let Some(s) = &f.internet {
        if let Some(i) = ping_blocked("Internet (1.1.1.1)", s) {
            v.push(i);
        } else {
            let router_ok = f.router.as_ref().is_some_and(|r| r.lost < r.sent);
            let advice = if router_ok {
                "The router answers but the internet does not: restart the modem and router, then contact the internet provider."
            } else {
                "Fix the router connection first."
            };
            v.push(ping_finding("Internet (1.1.1.1)", s, advice));
        }
    }

    // DNS
    let configured: Vec<&DnsProbe> = f.dns.iter().filter(|p| c.dns_servers.contains(&p.server)).collect();
    let public_ok = f.dns.iter().filter(|p| !c.dns_servers.contains(&p.server)).any(|p| matches!(&p.result, Ok((_, a)) if a.rcode == 0 && a.answers > 0));
    for p in &f.dns {
        let mine = c.dns_servers.contains(&p.server);
        let label = if mine { format!("DNS server {} (yours)", p.server) } else { format!("DNS server {}", p.server) };
        match &p.result {
            Ok((ms, a)) if a.rcode == 0 && a.answers > 0 => {
                if *ms > 300 {
                    v.push(Finding::warn(label, format!("Answers, but slowly ({ms} ms).")).advice("A slow DNS server makes every website feel slow. Try 1.1.1.1 or 8.8.8.8 as a test."));
                } else {
                    v.push(Finding::ok(label, format!("Answered in {ms} ms.")));
                }
            }
            Ok((_, a)) => v.push(Finding::warn(label, format!("Answered with error code {} and {} result(s).", a.rcode, a.answers)).advice("The server is reachable but could not resolve the test name.")),
            Err(e) if mine && public_ok => v.push(
                Finding::bad(label, format!("No answer ({e}), while public DNS works."))
                    .advice("This PC's own DNS server is down or unreachable. Restart the router, or check the DNS server entries. On a company network tell the IT department.")
                    .guide("no-internet"),
            ),
            Err(e) if mine => v.push(Finding::warn(label, format!("No answer ({e}).")).advice("Check the DNS server entries in the adapter settings.")),
            Err(e) => v.push(Finding::info(label, format!("No answer ({e}). Some networks block outside DNS, which is not a fault."))),
        }
    }
    if configured.is_empty() && !f.dns.is_empty() && !c.dns_servers.is_empty() {
        v.push(Finding::unknown("Your DNS servers", "were not tested"));
    }
    match &f.system_dns_ms {
        Some(Ok(ms)) => v.push(Finding::ok("Windows name lookup", format!("Resolved a test name in {ms} ms."))),
        Some(Err(e)) => v.push(Finding::bad("Windows cannot look up names", e.clone()).advice("If the DNS servers above answer, flush the DNS cache; otherwise fix DNS first.").page("FixIt").guide("no-internet")),
        None => {}
    }

    match &f.portal {
        Some(Web::Portal) => v.push(Finding::warn("A sign-in page is in the way", "Asking for a plain web page returned something else, which usually means a hotel, guest or office Wi-Fi sign-in page.").advice("Open a browser, go to any http:// site, and complete the sign-in.")),
        Some(Web::Failed(e)) => v.push(Finding::warn("Plain web request failed", e.clone())),
        Some(Web::Ok(ms)) => v.push(Finding::ok("Plain web request", format!("Worked in {ms} ms, no sign-in page."))),
        _ => {}
    }
    match &f.https {
        Some(Web::Ok(ms)) => v.push(Finding::ok("Secure web page (HTTPS)", format!("Loaded in {ms} ms."))),
        Some(Web::Failed(e)) => {
            let mut fnd = Finding::bad("Secure web page (HTTPS) failed", e.clone());
            fnd = fnd.advice(if f.proxy.is_some() { "A proxy is in use. Check that the proxy address in Windows or Kitbag settings is right and that it is reachable." } else { "If the steps above are fine, suspect a firewall or security software blocking HTTPS, a wrong date and time, or a proxy that is needed but not set." });
            v.push(fnd.guide("no-internet"));
        }
        _ => {}
    }
    if let Some(p) = &f.proxy {
        v.push(Finding::info("Proxy in use", format!("Web requests go through {p}.")));
    }
    v
}

// ------------------------------------------------------------------ measuring

pub(crate) const SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
$ad=@(Get-NetAdapter|Where-Object{$_.Status -eq 'Up'}|ForEach-Object{$_.Name})
$cfg=@(Get-NetIPConfiguration|Where-Object{$_.IPv4DefaultGateway}|ForEach-Object{[pscustomobject]@{Ip=[string]($_.IPv4Address|Select-Object -First 1).IPAddress;Gateway=[string]($_.IPv4DefaultGateway|Select-Object -First 1).NextHop;Dns=@($_.DNSServer|Where-Object{$_.AddressFamily -eq 2}|ForEach-Object{$_.ServerAddresses}|Select-Object -Unique)}})
$apipa=@(Get-NetIPAddress -AddressFamily IPv4|Where-Object{$_.IPAddress -like '169.254.*'}).Count -gt 0
[pscustomobject]@{Up=@($ad).Count;Cfg=@($cfg);Apipa=[bool]$apipa}|ConvertTo-Json -Compress -Depth 5"#;

pub fn parse_config(json: &str) -> Result<Config, String> {
    let t = json.trim().trim_start_matches('\u{feff}');
    let v: Value = serde_json::from_str(t).map_err(|e| format!("could not read the result: {e}"))?;
    let mut c = Config { adapters_up: v.get("Up").and_then(|x| x.as_u64()).map(|n| n as usize), apipa: v.get("Apipa").and_then(|x| x.as_bool()).unwrap_or(false), ..Default::default() };
    let first = match v.get("Cfg") {
        Some(Value::Array(a)) => a.first().cloned(),
        Some(o @ Value::Object(_)) => Some(o.clone()),
        _ => None,
    };
    if let Some(f) = first {
        let s = |k: &str| f.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
        c.ip = s("Ip");
        c.gateway = s("Gateway");
        c.dns_servers = match f.get("Dns") {
            Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
            Some(Value::String(s)) => vec![s.clone()],
            _ => vec![],
        };
    }
    Ok(c)
}

fn ping_series(host: &str, count: usize, p: &Progress) -> Vec<Option<f64>> {
    let mut v = Vec::new();
    for _ in 0..count {
        if p.is_cancelled() {
            break;
        }
        v.push(ping::ping_once(host, 1000));
    }
    v
}

fn web(url: &str, expect: Option<&str>) -> Web {
    let start = Instant::now();
    match http::get_text(url, Duration::from_secs(8)) {
        Ok(body) => match expect {
            Some(want) if !body.trim().starts_with(want) => Web::Portal,
            _ => Web::Ok(start.elapsed().as_millis()),
        },
        Err(e) => Web::Failed(e),
    }
}

pub fn report(p: &Progress) -> Result<ToolReport, String> {
    let mut f = Facts::default();
    if cfg!(windows) {
        f.config = crate::diag::ps_timeout(SCRIPT, 30).and_then(|j| parse_config(&j)).unwrap_or_default();
    } else {
        f.config.adapters_up = None;
    }
    let mut r = ToolReport::new("Connection test");
    let mut series = Vec::new();

    if f.config.adapters_up != Some(0) && !f.config.apipa {
        if let Some(gw) = f.config.gateway.clone() {
            let s = ping_series(&gw, 10, p);
            series.push(Series {
                name: "Router".into(),
                unit: "ms (0 = lost)".into(),
                values: s.iter().map(|x| x.unwrap_or(0.0) as f32).collect(),
                max: 0.0,
            });
            f.router = Some(ping::stats(&s));
        }
        let s = ping_series("1.1.1.1", 10, p);
        series.push(Series {
            name: "Internet (1.1.1.1)".into(),
            unit: "ms (0 = lost)".into(),
            values: s.iter().map(|x| x.unwrap_or(0.0) as f32).collect(),
            max: 0.0,
        });
        f.internet = Some(ping::stats(&s));

        let mut servers = f.config.dns_servers.clone();
        for public in ["1.1.1.1", "8.8.8.8"] {
            if !servers.iter().any(|s| s == public) {
                servers.push(public.into());
            }
        }
        for s in servers.iter().take(6) {
            if p.is_cancelled() {
                break;
            }
            f.dns.push(probe_dns(s, "example.com", Duration::from_secs(2)));
        }
        let t = Instant::now();
        f.system_dns_ms = Some(match ("example.com", 443).to_socket_addrs() {
            Ok(it) => {
                if it.count() > 0 {
                    Ok(t.elapsed().as_millis())
                } else {
                    Err("the name resolved to nothing".to_string())
                }
            }
            Err(e) => Err(e.to_string()),
        });
        f.portal = Some(web("http://www.msftconnecttest.com/connecttest.txt", Some("Microsoft Connect Test")));
        f.https = Some(web("https://example.com/", None));
        f.proxy = http::resolve_proxy().url.as_deref().map(http::redact_proxy);
    }

    r.findings = judge(&f);
    r.series = series;
    if !f.dns.is_empty() {
        let mut t = Table::new("DNS servers", &["Server", "Result", "Time"]);
        t.rows = f
            .dns
            .iter()
            .map(|d| match &d.result {
                Ok((ms, a)) => vec![d.server.clone(), format!("code {} / {} answer(s)", a.rcode, a.answers), format!("{ms} ms")],
                Err(e) => vec![d.server.clone(), e.clone(), String::new()],
            })
            .collect();
        r.tables.push(t);
    }
    r.notes.push("Contacts 1.1.1.1, 8.8.8.8, example.com and msftconnecttest.com. Some company networks block these on purpose; Kitbag reports that as information, not a fault.".into());
    if !cfg!(windows) {
        r.notes.push("Adapter and address details are read on Windows only.".into());
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Severity;

    fn stats(sent: usize, lost: usize) -> PingStats {
        let mut s: Vec<Option<f64>> = (0..sent - lost).map(|_| Some(10.0)).collect();
        s.extend((0..lost).map(|_| None));
        ping::stats(&s)
    }

    fn ok_probe(server: &str) -> DnsProbe {
        DnsProbe { server: server.into(), result: Ok((20, DnsAnswer { rcode: 0, answers: 2 })) }
    }

    fn fail_probe(server: &str) -> DnsProbe {
        DnsProbe { server: server.into(), result: Err("no answer".into()) }
    }

    #[test]
    fn dns_query_layout() {
        let q = build_dns_query(0x1234, "example.com").unwrap();
        assert_eq!(&q[..2], &[0x12, 0x34]);
        assert_eq!(&q[4..6], &[0, 1]); // one question
        assert_eq!(q[12], 7); // "example"
        assert_eq!(&q[13..20], b"example");
        assert_eq!(q[20], 3);
        assert_eq!(*q.last().unwrap(), 1); // class IN
        assert!(build_dns_query(1, "").is_none());
        assert!(build_dns_query(1, "a..b").is_none());
        assert!(build_dns_query(1, &format!("{}.com", "a".repeat(64))).is_none());
    }

    #[test]
    fn dns_response_parsing() {
        let mut ok = vec![0x12, 0x34, 0x81, 0x80, 0, 1, 0, 2, 0, 0, 0, 0];
        assert_eq!(parse_dns_response(0x1234, &ok), Some(DnsAnswer { rcode: 0, answers: 2 }));
        ok[3] = 0x83; // NXDOMAIN
        assert_eq!(parse_dns_response(0x1234, &ok).unwrap().rcode, 3);
        assert_eq!(parse_dns_response(0x9999, &ok), None, "wrong id");
        assert_eq!(parse_dns_response(0x1234, &[0u8; 5]), None, "too short");
        let mut query_not_response = ok.clone();
        query_not_response[2] = 0x01;
        assert_eq!(parse_dns_response(0x1234, &query_not_response), None);
    }

    #[test]
    fn no_adapter_stops_early() {
        let f = Facts { config: Config { adapters_up: Some(0), ..Default::default() }, ..Default::default() };
        let v = judge(&f);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].severity, Severity::Bad);
    }

    #[test]
    fn apipa_means_no_dhcp() {
        let f = Facts { config: Config { adapters_up: Some(1), apipa: true, ..Default::default() }, ..Default::default() };
        let v = judge(&f);
        assert!(v.iter().any(|x| x.title == "No address from the router"));
    }

    #[test]
    fn own_dns_down_but_public_up_is_the_diagnosis() {
        let f = Facts {
            config: Config { adapters_up: Some(1), ip: Some("10.0.0.5".into()), gateway: Some("10.0.0.1".into()), dns_servers: vec!["10.0.0.1".into()], apipa: false },
            router: Some(stats(15, 0)),
            internet: Some(stats(15, 0)),
            dns: vec![fail_probe("10.0.0.1"), ok_probe("1.1.1.1")],
            system_dns_ms: Some(Err("failed to lookup address".into())),
            ..Default::default()
        };
        let v = judge(&f);
        let mine = v.iter().find(|x| x.title.contains("(yours)")).unwrap();
        assert_eq!(mine.severity, Severity::Bad);
        assert!(v.iter().any(|x| x.title == "Windows cannot look up names"));
        let public = v.iter().find(|x| x.title == "DNS server 1.1.1.1").unwrap();
        assert_eq!(public.severity, Severity::Ok);
    }

    #[test]
    fn blocked_public_dns_is_only_information() {
        let f = Facts { config: Config { adapters_up: Some(1), dns_servers: vec!["10.0.0.1".into()], ..Default::default() }, dns: vec![ok_probe("10.0.0.1"), fail_probe("8.8.8.8")], ..Default::default() };
        let v = judge(&f);
        assert_eq!(v.iter().find(|x| x.title == "DNS server 8.8.8.8").unwrap().severity, Severity::Info);
    }

    #[test]
    fn router_fine_internet_dead_points_at_the_modem() {
        let f = Facts { config: Config { adapters_up: Some(1), gateway: Some("10.0.0.1".into()), ip: Some("10.0.0.5".into()), ..Default::default() }, router: Some(stats(15, 0)), internet: Some(stats(15, 15)), ..Default::default() };
        let v = judge(&f);
        let i = v.iter().find(|x| x.title == "Internet (1.1.1.1): no answer").unwrap();
        assert!(i.advice.as_deref().unwrap().contains("modem"));
    }

    #[test]
    fn silent_ping_with_working_web_is_not_a_fault() {
        let f = Facts {
            config: Config {
                adapters_up: Some(1),
                gateway: Some("10.0.0.1".into()),
                ..Default::default()
            },
            router: Some(stats(10, 10)),
            internet: Some(stats(10, 10)),
            https: Some(Web::Ok(30)),
            ..Default::default()
        };
        let v = judge(&f);
        assert!(v.iter().all(|x| x.severity != Severity::Bad), "{v:?}");
        assert!(v.iter().any(|x| x.title.contains("does not answer ping")));
    }

    #[test]
    fn captive_portal_and_https_failure() {
        let f = Facts { config: Config { adapters_up: Some(1), ..Default::default() }, portal: Some(Web::Portal), https: Some(Web::Failed("tls".into())), proxy: Some("http://proxy:8080".into()), ..Default::default() };
        let v = judge(&f);
        assert!(v.iter().any(|x| x.title == "A sign-in page is in the way"));
        let h = v.iter().find(|x| x.title.starts_with("Secure web page")).unwrap();
        assert!(h.advice.as_deref().unwrap().contains("proxy"));
        assert!(v.iter().any(|x| x.title == "Proxy in use"));
    }

    #[test]
    fn healthy_connection_is_all_ok() {
        let f = Facts {
            config: Config { adapters_up: Some(1), ip: Some("10.0.0.5".into()), gateway: Some("10.0.0.1".into()), dns_servers: vec!["10.0.0.1".into()], apipa: false },
            router: Some(stats(15, 0)),
            internet: Some(stats(15, 0)),
            dns: vec![ok_probe("10.0.0.1")],
            system_dns_ms: Some(Ok(12)),
            portal: Some(Web::Ok(80)),
            https: Some(Web::Ok(120)),
            ..Default::default()
        };
        assert!(judge(&f).iter().all(|x| x.severity == Severity::Ok), "{:?}", judge(&f));
    }

    #[test]
    fn parses_adapter_config() {
        let c = parse_config(r#"{"Up":1,"Cfg":{"Ip":"10.0.0.5","Gateway":"10.0.0.1","Dns":"10.0.0.1"},"Apipa":false}"#).unwrap();
        assert_eq!(c.gateway.as_deref(), Some("10.0.0.1"));
        assert_eq!(c.dns_servers, vec!["10.0.0.1"]);
        let c = parse_config(r#"{"Up":2,"Cfg":[{"Ip":"1.2.3.4","Gateway":"1.2.3.1","Dns":["8.8.8.8","1.1.1.1"]}],"Apipa":true}"#).unwrap();
        assert_eq!(c.dns_servers.len(), 2);
        assert!(c.apipa);
        let c = parse_config(r#"{"Up":0,"Cfg":[],"Apipa":false}"#).unwrap();
        assert_eq!(c.adapters_up, Some(0));
        assert!(parse_config("junk").is_err());
    }
}
