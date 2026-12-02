//! Printer connection test: does each network printer answer, and on which printing port?
//! Also the state of the print service and queued jobs.
//!
//! Stays on the local network (only the printers' own addresses are contacted).

use crate::diag::{Finding, Table, ToolReport};
use crate::disk::Progress;
use crate::net::check_port;
use crate::ping::{ping_once, valid_host};
use crate::printers::PrinterInfo;
use std::time::Duration;

/// Common printing ports: raw (JetDirect), LPD, and IPP.
pub const PORTS: [(u16, &str); 3] = [(9100, "raw/JetDirect"), (515, "LPD"), (631, "IPP")];

/// The network address behind a Windows printer port name, if there is one.
/// "IP_10.0.0.5", "10.0.0.5", "10.0.0.5:9100" and plain host names work; USB, LPT, file,
/// WSD and Bluetooth ports have no address to test.
pub fn port_host(port: &str) -> Option<String> {
    let p = port.trim();
    let upper = p.to_uppercase();
    for local in ["USB", "LPT", "COM", "FILE:", "NUL", "PORTPROMPT", "WSD", "BTH", "TS", "XPSPORT", "SHRFAX", "MICROSOFT", "PDF", "NE0"] {
        if upper.starts_with(local) {
            return None;
        }
    }
    let host = p.strip_prefix("IP_").or_else(|| p.strip_prefix("ip_")).unwrap_or(p);
    let host = host.rsplit_once(':').filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit())).map(|(h, _)| h).unwrap_or(host);
    // A name like "192.168.1.5_1" is a second port on the same address.
    let host = host.split('_').next().unwrap_or(host);
    (valid_host(host) && host.contains('.')).then(|| host.to_string())
}

#[derive(Debug, Clone)]
pub struct Probe {
    pub printer: String,
    pub host: String,
    pub reply_ms: Option<f64>,
    /// Ports that accepted a connection.
    pub open: Vec<(u16, &'static str)>,
    pub status: String,
    pub jobs: u32,
}

pub fn judge(probes: &[Probe], skipped: usize, spooler_running: Option<bool>) -> Vec<Finding> {
    let mut v = Vec::new();
    match spooler_running {
        Some(false) => v.push(Finding::bad("Print spooler is not running", "Nothing can print while the Print Spooler service is stopped.").advice("Start the Print Spooler service, or use \"Clear stuck print jobs\" in One-click fixes, which restarts it.").page("FixIt").guide("printer")),
        Some(true) => v.push(Finding::ok("Print spooler", "The service is running.")),
        None => v.push(Finding::unknown("Print spooler", "could not be read")),
    }
    for p in probes {
        let stuck = if p.jobs > 0 { format!(" {} job(s) are waiting in the queue.", p.jobs) } else { String::new() };
        if !p.open.is_empty() {
            let ports = p.open.iter().map(|(n, d)| format!("{n} ({d})")).collect::<Vec<_>>().join(", ");
            let mut f = Finding::ok(format!("{} is reachable", p.printer), format!("{} answers on port {ports}.{stuck}", p.host));
            if p.jobs > 0 {
                f = f.advice("The printer is reachable but jobs are stuck: clear the queue in One-click fixes and print again.").page("FixIt");
            }
            v.push(f);
        } else if p.reply_ms.is_some() {
            v.push(Finding::warn(format!("{} answers but not on a printing port", p.printer), format!("{} replies to ping but ports 9100, 515 and 631 are closed.{stuck}", p.host)).advice("The printer may be asleep, busy, or use another port or protocol. Wake it up, and check the port in the printer's properties against its own network page.").guide("printer"));
        } else {
            v.push(Finding::bad(format!("{} does not answer", p.printer), format!("{} does not reply to ping or on any printing port (status: {}).{stuck}", p.host, if p.status.is_empty() { "unknown" } else { &p.status })).advice("Check that the printer is on and on the network, and that its address has not changed (printers using DHCP can get a new address; give it a fixed one in the router).").guide("printer"));
        }
    }
    if probes.is_empty() {
        v.push(Finding::info("Network printers", format!("No printer with a network address was found{}.", if skipped > 0 { format!(" ({skipped} local or special printer(s) were skipped)") } else { String::new() })));
    } else if skipped > 0 {
        v.push(Finding::info("Skipped printers", format!("{skipped} local or special printer(s) (USB, PDF, WSD) have no address to test.")));
    }
    v
}

fn spooler_state() -> Option<bool> {
    #[cfg(windows)]
    {
        let out = crate::platform::powershell("(Get-Service Spooler -ErrorAction SilentlyContinue).Status").ok()?;
        let t = out.trim();
        (!t.is_empty()).then(|| t.eq_ignore_ascii_case("Running"))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn probe(p: &PrinterInfo, host: String) -> Probe {
    let reply_ms = ping_once(&host, 1000);
    let open = PORTS.iter().filter(|(port, _)| check_port(&host, *port, Duration::from_millis(1500)).open).copied().collect();
    Probe { printer: p.name.clone(), host, reply_ms, open, status: p.status.clone(), jobs: p.jobs }
}

pub fn report(p: &Progress) -> Result<ToolReport, String> {
    if !cfg!(windows) {
        return crate::diag::windows_only();
    }
    let printers = crate::printers::list()?;
    let mut probes = Vec::new();
    let mut skipped = 0;
    for pr in &printers {
        if p.is_cancelled() {
            break;
        }
        match port_host(&pr.port) {
            Some(h) => probes.push(probe(pr, h)),
            None => skipped += 1,
        }
    }
    let mut r = ToolReport::new("Printer connection test");
    r.findings = judge(&probes, skipped, spooler_state());
    if !probes.is_empty() {
        let mut t = Table::new("Network printers", &["Printer", "Address", "Ping", "Open printing ports", "Jobs"]);
        t.rows = probes
            .iter()
            .map(|x| {
                vec![
                    x.printer.clone(),
                    x.host.clone(),
                    x.reply_ms.map(|m| format!("{m:.0} ms")).unwrap_or("no reply".into()),
                    if x.open.is_empty() { "none".into() } else { x.open.iter().map(|(n, _)| n.to_string()).collect::<Vec<_>>().join(", ") },
                    x.jobs.to_string(),
                ]
            })
            .collect();
        r.tables.push(t);
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Severity;

    #[test]
    fn extracts_the_address_from_port_names() {
        assert_eq!(port_host("IP_10.0.0.5").as_deref(), Some("10.0.0.5"));
        assert_eq!(port_host("192.168.1.20").as_deref(), Some("192.168.1.20"));
        assert_eq!(port_host("192.168.1.20:9100").as_deref(), Some("192.168.1.20"));
        assert_eq!(port_host("IP_10.0.0.5_1").as_deref(), Some("10.0.0.5"));
        assert_eq!(port_host("printer01.corp.local").as_deref(), Some("printer01.corp.local"));
        assert_eq!(port_host("USB001"), None);
        assert_eq!(port_host("LPT1:"), None);
        assert_eq!(port_host("WSD-1234-abcd"), None);
        assert_eq!(port_host("PORTPROMPT:"), None);
        assert_eq!(port_host("nul:"), None);
        assert_eq!(port_host("-evil.example"), None);
        assert_eq!(port_host(""), None);
    }

    fn probe(reply: Option<f64>, open: Vec<(u16, &'static str)>, jobs: u32) -> Probe {
        Probe { printer: "Office".into(), host: "10.0.0.5".into(), reply_ms: reply, open, status: "Offline".into(), jobs }
    }

    #[test]
    fn three_outcomes() {
        let v = judge(&[probe(Some(2.0), vec![(9100, "raw/JetDirect")], 0)], 0, Some(true));
        assert!(v.iter().all(|f| f.severity == Severity::Ok));
        let v = judge(&[probe(Some(2.0), vec![], 0)], 0, Some(true));
        assert!(v.iter().any(|f| f.severity == Severity::Warn && f.title.contains("not on a printing port")));
        let v = judge(&[probe(None, vec![], 3)], 0, Some(true));
        let bad = v.iter().find(|f| f.severity == Severity::Bad).unwrap();
        assert!(bad.detail.contains("3 job"));
        assert!(bad.advice.as_deref().unwrap().contains("fixed one"));
    }

    #[test]
    fn stuck_jobs_on_a_reachable_printer_point_to_the_fix() {
        let v = judge(&[probe(Some(2.0), vec![(631, "IPP")], 2)], 0, Some(true));
        let f = v.iter().find(|f| f.title.contains("reachable")).unwrap();
        assert_eq!(f.page, Some("FixIt"));
    }

    #[test]
    fn spooler_stopped_and_no_printers() {
        let v = judge(&[], 2, Some(false));
        assert!(v.iter().any(|f| f.severity == Severity::Bad && f.title.contains("spooler")));
        assert!(v.iter().any(|f| f.title == "Network printers" && f.detail.contains("2 local")));
        assert!(judge(&[], 0, None).iter().any(|f| f.severity == Severity::Unknown));
    }
}
