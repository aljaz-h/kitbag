//! Find the devices on the local network: a ping sweep of your own subnet (at most a /24),
//! then the neighbour table for MAC addresses, then one bounded batch of reverse-DNS lookups.

use crate::platform::{json_items, jstr, powershell};
use serde::Serialize;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
pub struct LocalNet {
    pub ip: Ipv4Addr,
    pub prefix: u8,
    pub gateway: Option<Ipv4Addr>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Device {
    pub ip: Ipv4Addr,
    pub mac: String,
    pub vendor: String,
    pub hostname: String,
    pub rtt_ms: Option<f64>,
    pub is_gateway: bool,
    pub is_self: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanResult {
    pub network: String,
    pub devices: Vec<Device>,
    pub hosts_probed: usize,
    pub seconds: f64,
}

pub fn local_network() -> Result<LocalNet, String> {
    let script = r#"$c=Get-NetIPConfiguration | Where-Object { $_.IPv4DefaultGateway -and $_.NetAdapter.Status -eq 'Up' } | Select-Object -First 1
if($c){ $a=@($c.IPv4Address)[0]; [pscustomobject]@{Ip=[string]$a.IPAddress;Prefix=[int]$a.PrefixLength;Gateway=[string]@($c.IPv4DefaultGateway)[0].NextHop} | ConvertTo-Json -Compress }"#;
    let out = powershell(script)?;
    let items = json_items(&out)?;
    let v = items.first().ok_or("No active network connection with a gateway was found.")?;
    let ip: Ipv4Addr = jstr(v, "Ip").parse().map_err(|_| "Could not read this PC's IPv4 address.".to_string())?;
    let prefix = v.get("Prefix").and_then(|p| p.as_u64()).unwrap_or(24).clamp(8, 32) as u8;
    let gateway = jstr(v, "Gateway").parse().ok();
    Ok(LocalNet { ip, prefix, gateway })
}

/// The addresses to probe: this PC's subnet, but never more than one /24 around our own address.
pub fn sweep_hosts(ip: Ipv4Addr, prefix: u8) -> Vec<Ipv4Addr> {
    let eff = prefix.max(24);
    let mask: u32 = if eff == 0 { 0 } else { u32::MAX << (32 - eff) };
    let base = u32::from(ip) & mask;
    let last = base | !mask;
    ((base + 1)..last).map(Ipv4Addr::from).collect()
}

/// "AA-BB-CC-DD-EE-FF" or "aa:bb:..." to "AA:BB:CC:DD:EE:FF".
pub fn normalize_mac(m: &str) -> String {
    m.trim().replace('-', ":").to_uppercase()
}

/// Phones and laptops often use a random address per network; those have no real vendor.
pub fn is_private_mac(mac: &str) -> bool {
    mac.get(0..2)
        .and_then(|b| u8::from_str_radix(b, 16).ok())
        .map(|b| b & 0x02 != 0)
        .unwrap_or(false)
}

const VENDORS: &[(&str, &str)] = &[
    ("B8:27:EB", "Raspberry Pi"), ("DC:A6:32", "Raspberry Pi"), ("E4:5F:01", "Raspberry Pi"), ("D8:3A:DD", "Raspberry Pi"), ("2C:CF:67", "Raspberry Pi"),
    ("00:50:56", "VMware"), ("00:0C:29", "VMware"), ("00:05:69", "VMware"), ("00:1C:14", "VMware"),
    ("08:00:27", "VirtualBox"), ("00:15:5D", "Microsoft Hyper-V"), ("52:54:00", "QEMU / KVM"),
    ("00:17:88", "Philips Hue"),
    ("F4:F5:D8", "Google"), ("3C:5A:B4", "Google"), ("54:60:09", "Google"), ("A4:77:33", "Google"),
    ("44:65:0D", "Amazon"), ("74:C2:46", "Amazon"), ("68:54:FD", "Amazon"), ("00:BB:3A", "Amazon"), ("34:D2:70", "Amazon"),
    ("00:0E:58", "Sonos"), ("5C:AA:FD", "Sonos"), ("78:28:CA", "Sonos"), ("B8:E9:37", "Sonos"), ("94:9F:3E", "Sonos"),
    ("00:27:22", "Ubiquiti"), ("24:A4:3C", "Ubiquiti"), ("44:D9:E7", "Ubiquiti"), ("68:D7:9A", "Ubiquiti"), ("74:83:C2", "Ubiquiti"), ("78:8A:20", "Ubiquiti"), ("80:2A:A8", "Ubiquiti"), ("B4:FB:E4", "Ubiquiti"), ("DC:9F:DB", "Ubiquiti"), ("F0:9F:C2", "Ubiquiti"), ("FC:EC:DA", "Ubiquiti"),
    ("50:C7:BF", "TP-Link"), ("98:DA:C4", "TP-Link"), ("F4:F2:6D", "TP-Link"), ("14:CC:20", "TP-Link"), ("C4:E9:84", "TP-Link"), ("00:27:19", "TP-Link"), ("10:FE:ED", "TP-Link"), ("1C:3B:F3", "TP-Link"), ("30:B5:C2", "TP-Link"), ("54:C8:0F", "TP-Link"), ("60:E3:27", "TP-Link"), ("64:70:02", "TP-Link"), ("6C:5A:B0", "TP-Link"), ("84:16:F9", "TP-Link"), ("90:F6:52", "TP-Link"), ("A0:F3:C1", "TP-Link"), ("B0:4E:26", "TP-Link"), ("EC:08:6B", "TP-Link"), ("F8:1A:67", "TP-Link"),
    ("3C:22:FB", "Apple"), ("A4:83:E7", "Apple"), ("F0:18:98", "Apple"), ("DC:2B:2A", "Apple"), ("00:03:93", "Apple"), ("00:0A:27", "Apple"), ("00:0A:95", "Apple"), ("00:11:24", "Apple"), ("00:14:51", "Apple"), ("00:16:CB", "Apple"), ("00:17:F2", "Apple"), ("00:19:E3", "Apple"), ("00:1B:63", "Apple"), ("00:1C:B3", "Apple"), ("00:1D:4F", "Apple"), ("00:1E:52", "Apple"), ("00:1E:C2", "Apple"), ("00:1F:5B", "Apple"), ("00:1F:F3", "Apple"), ("00:21:E9", "Apple"), ("00:22:41", "Apple"), ("00:23:12", "Apple"), ("00:23:32", "Apple"), ("00:23:6C", "Apple"), ("00:23:DF", "Apple"), ("00:24:36", "Apple"), ("00:25:00", "Apple"), ("00:25:4B", "Apple"), ("00:25:BC", "Apple"), ("00:26:08", "Apple"), ("00:26:4A", "Apple"), ("00:26:B0", "Apple"), ("00:26:BB", "Apple"),
    ("28:18:78", "Microsoft"), ("7C:1E:52", "Microsoft"), ("60:45:BD", "Microsoft"), ("00:50:F2", "Microsoft"),
    ("00:09:5B", "Netgear"), ("00:0F:B5", "Netgear"), ("00:14:6C", "Netgear"), ("00:1B:2F", "Netgear"), ("00:1E:2A", "Netgear"), ("00:22:3F", "Netgear"), ("A0:40:A0", "Netgear"), ("9C:3D:CF", "Netgear"), ("C0:3F:0E", "Netgear"),
    ("00:05:5D", "D-Link"), ("00:0D:88", "D-Link"), ("00:11:95", "D-Link"), ("00:13:46", "D-Link"), ("00:15:E9", "D-Link"), ("00:17:9A", "D-Link"), ("00:19:5B", "D-Link"), ("00:1B:11", "D-Link"), ("00:1C:F0", "D-Link"), ("00:1E:58", "D-Link"), ("00:21:91", "D-Link"), ("00:22:B0", "D-Link"), ("00:24:01", "D-Link"), ("00:26:5A", "D-Link"), ("1C:7E:E5", "D-Link"), ("28:10:7B", "D-Link"), ("90:94:E4", "D-Link"),
    ("00:14:BF", "Linksys"), ("00:25:9C", "Linksys"), ("C8:D7:19", "Linksys"),
];

/// A vendor guess from the first three bytes of the MAC address. Empty if unknown.
pub fn vendor_of(mac: &str) -> String {
    let mac = normalize_mac(mac);
    if is_private_mac(&mac) {
        return "Private (random) address".into();
    }
    let prefix = mac.get(0..8).unwrap_or("");
    VENDORS.iter().find(|(p, _)| *p == prefix).map(|(_, v)| v.to_string()).unwrap_or_default()
}

/// `(ip, mac)` pairs from the `Get-NetNeighbor` JSON, without multicast or broadcast entries.
pub fn parse_neighbors(json: &str) -> Result<Vec<(Ipv4Addr, String)>, String> {
    let mut out = Vec::new();
    for v in json_items(json)? {
        let Ok(ip) = jstr(&v, "Ip").parse::<Ipv4Addr>() else { continue };
        let mac = normalize_mac(&jstr(&v, "Mac"));
        if mac.is_empty() || mac == "00:00:00:00:00:00" || mac == "FF:FF:FF:FF:FF:FF" || ip.is_multicast() || ip.octets()[3] == 255 {
            continue;
        }
        out.push((ip, mac));
    }
    Ok(out)
}

fn neighbors() -> Vec<(Ipv4Addr, String)> {
    let script = "@(Get-NetNeighbor -AddressFamily IPv4 -ErrorAction SilentlyContinue | Where-Object { $_.State -in 'Reachable','Stale','Delay','Probe','Permanent' } | ForEach-Object { [pscustomobject]@{Ip=[string]$_.IPAddress;Mac=[string]$_.LinkLayerAddress} }) | ConvertTo-Json -Compress";
    powershell(script).ok().and_then(|o| parse_neighbors(&o).ok()).unwrap_or_default()
}

/// One bounded batch of reverse lookups (about four seconds in total).
fn resolve_names(ips: &[Ipv4Addr]) -> HashMap<Ipv4Addr, String> {
    if ips.is_empty() {
        return HashMap::new();
    }
    let list = ips.iter().map(|i| format!("'{i}'")).collect::<Vec<_>>().join(",");
    let script = format!(
        "$t=@{{}}; foreach($ip in @({list})){{ $t[$ip]=[System.Net.Dns]::GetHostEntryAsync($ip) }}\n\
         try{{ [void][System.Threading.Tasks.Task]::WaitAll(@($t.Values),4000) }}catch{{}}\n\
         @($t.Keys | Where-Object {{ $t[$_].Status -eq 'RanToCompletion' }} | ForEach-Object {{ [pscustomobject]@{{Ip=[string]$_;Name=[string]$t[$_].Result.HostName}} }}) | ConvertTo-Json -Compress"
    );
    let mut map = HashMap::new();
    if let Some(items) = powershell(&script).ok().and_then(|o| json_items(&o).ok()) {
        for v in items {
            if let (Ok(ip), name) = (jstr(&v, "Ip").parse::<Ipv4Addr>(), jstr(&v, "Name")) {
                if !name.is_empty() && name != ip.to_string() {
                    map.insert(ip, name);
                }
            }
        }
    }
    map
}

/// Sweep the local subnet. Takes roughly 5 to 20 seconds.
pub fn scan() -> Result<ScanResult, String> {
    let started = Instant::now();
    let net = local_network()?;
    let hosts = sweep_hosts(net.ip, net.prefix);
    let deadline = started + Duration::from_secs(25);
    let rtts: std::sync::Mutex<HashMap<Ipv4Addr, f64>> = std::sync::Mutex::new(HashMap::new());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..64 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= hosts.len() || Instant::now() > deadline {
                    break;
                }
                if let Some(ms) = crate::ping::ping_once(&hosts[i].to_string(), 500) {
                    if let Ok(mut m) = rtts.lock() {
                        m.insert(hosts[i], ms);
                    }
                }
            });
        }
    });
    let rtts = rtts.into_inner().unwrap_or_default();
    let neigh: HashMap<Ipv4Addr, String> = neighbors().into_iter().collect();

    let mut ips: Vec<Ipv4Addr> = rtts.keys().chain(neigh.keys()).copied().filter(|ip| hosts.contains(ip)).collect();
    ips.push(net.ip);
    ips.sort();
    ips.dedup();
    let names = resolve_names(&ips);

    let devices = ips
        .into_iter()
        .map(|ip| {
            let mac = neigh.get(&ip).cloned().unwrap_or_default();
            Device {
                ip,
                vendor: if mac.is_empty() { String::new() } else { vendor_of(&mac) },
                mac,
                hostname: names.get(&ip).cloned().unwrap_or_default(),
                rtt_ms: rtts.get(&ip).copied(),
                is_gateway: net.gateway == Some(ip),
                is_self: ip == net.ip,
            }
        })
        .collect();
    Ok(ScanResult {
        network: format!("{}/{}", Ipv4Addr::from(u32::from(net.ip) & (u32::MAX << (32 - net.prefix.max(24)))), net.prefix.max(24)),
        devices,
        hosts_probed: hosts.len(),
        seconds: started.elapsed().as_secs_f64(),
    })
}

impl ScanResult {
    pub fn to_text(&self) -> String {
        let mut s = format!("Network {}  -  {} devices found ({} addresses checked in {:.0} s)\n\n", self.network, self.devices.len(), self.hosts_probed, self.seconds);
        for d in &self.devices {
            let tag = if d.is_self { " (this PC)" } else if d.is_gateway { " (router)" } else { "" };
            s.push_str(&format!("{:<16} {:<18} {:<28} {}{}\n", d.ip, d.mac, d.vendor, d.hostname, tag));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_covers_a_slash_24_without_network_and_broadcast() {
        let h = sweep_hosts("192.168.1.57".parse().unwrap(), 24);
        assert_eq!(h.len(), 254);
        assert_eq!(h[0], "192.168.1.1".parse::<Ipv4Addr>().unwrap());
        assert_eq!(*h.last().unwrap(), "192.168.1.254".parse::<Ipv4Addr>().unwrap());
    }

    #[test]
    fn sweep_never_exceeds_a_slash_24() {
        assert_eq!(sweep_hosts("10.0.5.9".parse().unwrap(), 16).len(), 254);
        assert_eq!(sweep_hosts("10.0.5.9".parse().unwrap(), 8).len(), 254);
    }

    #[test]
    fn sweep_respects_smaller_subnets() {
        let h = sweep_hosts("192.168.1.130".parse().unwrap(), 26);
        assert_eq!(h.len(), 62);
        assert_eq!(h[0], "192.168.1.129".parse::<Ipv4Addr>().unwrap());
    }

    #[test]
    fn mac_normalising_and_vendor() {
        assert_eq!(normalize_mac("b8-27-eb-12-34-56"), "B8:27:EB:12:34:56");
        assert_eq!(vendor_of("B8-27-EB-12-34-56"), "Raspberry Pi");
        assert_eq!(vendor_of("00:50:56:AA:BB:CC"), "VMware");
        assert_eq!(vendor_of("00:11:22:33:44:55"), "");
    }

    #[test]
    fn random_phone_addresses_are_recognised() {
        assert!(is_private_mac("DA:A1:19:00:00:01"));
        assert!(is_private_mac("02:00:00:00:00:01"));
        assert!(!is_private_mac("B8:27:EB:00:00:01"));
        assert_eq!(vendor_of("DA:A1:19:00:00:01"), "Private (random) address");
    }

    #[test]
    fn neighbours_skip_multicast_broadcast_and_empty() {
        let json = r#"[
          {"Ip":"192.168.1.1","Mac":"B0-4E-26-11-22-33"},
          {"Ip":"192.168.1.255","Mac":"FF-FF-FF-FF-FF-FF"},
          {"Ip":"224.0.0.22","Mac":"01-00-5E-00-00-16"},
          {"Ip":"192.168.1.9","Mac":""},
          {"Ip":"192.168.1.20","Mac":"00-00-00-00-00-00"},
          {"Ip":"192.168.1.30","Mac":"3c-22-fb-aa-bb-cc"}
        ]"#;
        let n = parse_neighbors(json).unwrap();
        assert_eq!(n.len(), 2);
        assert_eq!(n[0].1, "B0:4E:26:11:22:33");
        assert_eq!(vendor_of(&n[1].1), "Apple");
    }

    #[test]
    fn scan_fails_cleanly_off_windows() {
        #[cfg(not(windows))]
        assert!(scan().is_err());
    }
}
