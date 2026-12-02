//! Which program is listening on which TCP port (Windows).

use crate::platform::{json_items, jstr, powershell};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Listener {
    pub address: String,
    pub port: u16,
    pub pid: u32,
    pub process: String,
    /// Reachable from other machines (not bound to loopback only).
    pub exposed: bool,
    pub note: Option<String>,
}

const SCRIPT: &str = "@(Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | ForEach-Object { [pscustomobject]@{Address=$_.LocalAddress;Port=$_.LocalPort;Pid=$_.OwningProcess;Process=(Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue).ProcessName} }) | ConvertTo-Json -Compress";

fn service_name(port: u16) -> Option<&'static str> {
    Some(match port {
        21 => "FTP",
        22 => "SSH",
        23 => "Telnet",
        53 => "DNS",
        80 => "HTTP",
        135 => "Windows RPC",
        139 => "NetBIOS",
        443 => "HTTPS",
        445 => "Windows file sharing (SMB)",
        1433 => "SQL Server",
        3306 => "MySQL",
        3389 => "Remote Desktop",
        5432 => "PostgreSQL",
        5985 | 5986 => "Windows Remote Management",
        8080 => "HTTP (alternate)",
        _ => return None,
    })
}

fn is_loopback(a: &str) -> bool {
    a == "::1" || a.starts_with("127.")
}

pub fn parse_listeners(json: &str) -> Result<Vec<Listener>, String> {
    let mut v: Vec<Listener> = json_items(json)?
        .iter()
        .filter_map(|x| {
            let port = x.get("Port")?.as_u64()? as u16;
            let address = jstr(x, "Address");
            let pid = x.get("Pid").and_then(|p| p.as_u64()).unwrap_or(0) as u32;
            let mut process = jstr(x, "Process");
            if process.is_empty() {
                process = if pid == 0 { "System Idle".into() } else if pid == 4 { "System".into() } else { "(unknown)".into() };
            }
            let exposed = !is_loopback(&address);
            let sensitive = matches!(port, 21 | 23 | 135 | 139 | 445 | 3389 | 5985 | 5986);
            let mut note = service_name(port).map(String::from);
            if exposed && sensitive {
                note = Some(format!("{} - open to the network; make sure it is meant to be", note.unwrap_or_default()));
            }
            Some(Listener { address, port, pid, process, exposed, note })
        })
        .collect();
    v.sort_by_key(|l| (l.port, l.address.clone()));
    Ok(v)
}

pub fn listeners() -> Result<Vec<Listener>, String> {
    parse_listeners(&powershell(SCRIPT)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sorts_and_flags() {
        let j = r#"[{"Address":"0.0.0.0","Port":3389,"Pid":1100,"Process":"svchost"},
                    {"Address":"127.0.0.1","Port":5432,"Pid":900,"Process":"postgres"},
                    {"Address":"::","Port":445,"Pid":4,"Process":null}]"#;
        let v = parse_listeners(j).unwrap();
        assert_eq!(v.iter().map(|l| l.port).collect::<Vec<_>>(), vec![445, 3389, 5432]);
        assert_eq!(v[0].process, "System");
        assert!(v[1].exposed && v[1].note.as_deref().unwrap().contains("open to the network"));
        assert!(!v[2].exposed);
        assert_eq!(v[2].note.as_deref(), Some("PostgreSQL"));
    }

    #[test]
    fn single_and_empty() {
        assert_eq!(parse_listeners(r#"{"Address":"0.0.0.0","Port":80,"Pid":1,"Process":"x"}"#).unwrap().len(), 1);
        assert!(parse_listeners("").unwrap().is_empty());
    }
}
