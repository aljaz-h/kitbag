//! Wi-Fi diagnostics from `netsh wlan` (Windows). Output labels are read in English.

use crate::platform::run_capture;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, Default)]
pub struct WifiStatus {
    pub connected: bool,
    pub ssid: String,
    pub bssid: String,
    pub state: String,
    pub signal_percent: Option<u32>,
    pub channel: Option<u32>,
    pub band: String,
    pub radio_type: String,
    pub rx_mbps: Option<f64>,
    pub tx_mbps: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Nearby {
    pub ssid: String,
    pub bssid: String,
    pub signal_percent: Option<u32>,
    pub channel: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WifiReport {
    pub status: WifiStatus,
    pub nearby: Vec<Nearby>,
    pub advice: Vec<String>,
}

fn kv(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once(" : ").or_else(|| line.split_once(": "))?;
    Some((k.trim(), v.trim()))
}

fn pct(v: &str) -> Option<u32> {
    v.trim().trim_end_matches('%').trim().parse().ok()
}

pub fn parse_interfaces(text: &str) -> WifiStatus {
    let mut s = WifiStatus::default();
    for line in text.lines() {
        let Some((k, v)) = kv(line) else { continue };
        match k {
            "State" if s.state.is_empty() => {
                s.state = v.to_string();
                s.connected = v.eq_ignore_ascii_case("connected");
            }
            "SSID" if s.ssid.is_empty() => s.ssid = v.to_string(),
            "BSSID" if s.bssid.is_empty() => s.bssid = v.to_string(),
            "Signal" if s.signal_percent.is_none() => s.signal_percent = pct(v),
            "Channel" if s.channel.is_none() => s.channel = v.parse().ok(),
            "Band" if s.band.is_empty() => s.band = v.to_string(),
            "Radio type" if s.radio_type.is_empty() => s.radio_type = v.to_string(),
            "Receive rate (Mbps)" if s.rx_mbps.is_none() => s.rx_mbps = v.parse().ok(),
            "Transmit rate (Mbps)" if s.tx_mbps.is_none() => s.tx_mbps = v.parse().ok(),
            _ => {}
        }
    }
    s
}

pub fn parse_networks(text: &str) -> Vec<Nearby> {
    let mut out: Vec<Nearby> = Vec::new();
    let mut ssid = String::new();
    for line in text.lines() {
        let Some((k, v)) = kv(line) else { continue };
        if let Some(n) = k.strip_prefix("SSID ") {
            if n.trim().chars().all(|c| c.is_ascii_digit()) {
                ssid = v.to_string();
                continue;
            }
        }
        if let Some(n) = k.strip_prefix("BSSID ") {
            if n.trim().chars().all(|c| c.is_ascii_digit()) {
                out.push(Nearby { ssid: ssid.clone(), bssid: v.to_string(), signal_percent: None, channel: None });
                continue;
            }
        }
        if let Some(last) = out.last_mut() {
            match k {
                "Signal" => last.signal_percent = pct(v),
                "Channel" => last.channel = v.parse().ok(),
                _ => {}
            }
        }
    }
    out
}

/// How many other access points use this channel or an overlapping 2.4 GHz neighbour.
fn crowding(nearby: &[Nearby], own_bssid: &str, channel: u32) -> usize {
    nearby
        .iter()
        .filter(|n| !n.bssid.eq_ignore_ascii_case(own_bssid))
        .filter_map(|n| n.channel)
        .filter(|c| {
            if channel <= 14 {
                (*c as i32 - channel as i32).abs() <= 2 && *c <= 14
            } else {
                *c == channel
            }
        })
        .count()
}

pub fn advise(status: &WifiStatus, nearby: &[Nearby]) -> Vec<String> {
    let mut a = Vec::new();
    if !status.connected {
        a.push("Not connected to a Wi-Fi network.".into());
        return a;
    }
    if let Some(sig) = status.signal_percent {
        if sig < 30 {
            a.push(format!("Signal is very weak ({sig}%). Move closer to the router or remove obstacles; consider a mesh node or access point."));
        } else if sig < 50 {
            a.push(format!("Signal is weak ({sig}%). Speed and stability will suffer."));
        }
    }
    if let Some(rate) = status.rx_mbps.filter(|r| *r < 50.0) {
        a.push(format!("Link speed is low ({rate:.0} Mbps). Check signal and band."));
    }
    if let Some(ch) = status.channel {
        let n = crowding(nearby, &status.bssid, ch);
        if n >= 3 {
            let mut tip = format!("Channel {ch} is crowded: {n} other networks use it or overlap it.");
            if ch <= 14 {
                let best = [1u32, 6, 11]
                    .into_iter()
                    .min_by_key(|c| crowding(nearby, &status.bssid, *c))
                    .unwrap_or(1);
                tip.push_str(&format!(" Channel {best} is the least crowded of 1/6/11; change it in the router settings."));
            }
            a.push(tip);
        }
        let on_24 = ch <= 14;
        let has_5 = nearby.iter().any(|n| n.ssid == status.ssid && n.channel.is_some_and(|c| c > 14));
        if on_24 && has_5 {
            a.push("Connected on 2.4 GHz, but this network also offers 5 GHz, which is usually faster and less crowded.".into());
        }
    }
    if a.is_empty() {
        a.push("Wi-Fi looks healthy.".into());
    }
    a
}

pub fn diagnose() -> Result<WifiReport, String> {
    #[cfg(windows)]
    {
        let iface = run_capture("netsh", &["wlan", "show", "interfaces"])?;
        if iface.to_lowercase().contains("not running") || iface.to_lowercase().contains("no wireless interface") {
            return Err("No Wi-Fi adapter was found (or the WLAN service is not running).".into());
        }
        let status = parse_interfaces(&iface);
        let nets = run_capture("netsh", &["wlan", "show", "networks", "mode=bssid"]).unwrap_or_default();
        let nearby = parse_networks(&nets);
        let advice = advise(&status, &nearby);
        Ok(WifiReport { status, nearby, advice })
    }
    #[cfg(not(windows))]
    {
        let _ = run_capture;
        Err("Wi-Fi diagnostics use Windows (netsh) and are only available on Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IFACE: &str = "There is 1 interface on the system:\n\n    Name                   : Wi-Fi\n    State                  : connected\n    SSID                   : HomeNet\n    BSSID                  : aa:aa:aa:00:00:01\n    Network type           : Infrastructure\n    Radio type             : 802.11n\n    Channel                : 6\n    Receive rate (Mbps)    : 40\n    Transmit rate (Mbps)   : 40\n    Signal                 : 35%\n";
    const NETS: &str = "SSID 1 : HomeNet\n    Network type            : Infrastructure\n    BSSID 1                 : aa:aa:aa:00:00:01\n         Signal             : 35%\n         Channel            : 6\n    BSSID 2                 : aa:aa:aa:00:00:02\n         Signal             : 60%\n         Channel            : 36\nSSID 2 : Neighbor1\n    BSSID 1                 : bb:00:00:00:00:01\n         Signal             : 80%\n         Channel            : 6\nSSID 3 : Neighbor2\n    BSSID 1                 : bb:00:00:00:00:02\n         Signal             : 70%\n         Channel            : 5\nSSID 4 : Neighbor3\n    BSSID 1                 : bb:00:00:00:00:03\n         Signal             : 50%\n         Channel            : 7\n";

    #[test]
    fn parses_status() {
        let s = parse_interfaces(IFACE);
        assert!(s.connected);
        assert_eq!(s.ssid, "HomeNet");
        assert_eq!(s.bssid, "aa:aa:aa:00:00:01");
        assert_eq!(s.signal_percent, Some(35));
        assert_eq!(s.channel, Some(6));
        assert_eq!(s.rx_mbps, Some(40.0));
    }

    #[test]
    fn parses_nearby() {
        let n = parse_networks(NETS);
        assert_eq!(n.len(), 5);
        assert_eq!(n[1].ssid, "HomeNet");
        assert_eq!(n[1].channel, Some(36));
        assert_eq!(n[2].ssid, "Neighbor1");
        assert_eq!(n[2].signal_percent, Some(80));
    }

    #[test]
    fn advice_flags_weak_slow_crowded_and_band() {
        let s = parse_interfaces(IFACE);
        let a = advise(&s, &parse_networks(NETS)).join("\n");
        assert!(a.contains("weak"), "{a}");
        assert!(a.contains("Link speed is low"), "{a}");
        assert!(a.contains("crowded"), "{a}");
        assert!(a.contains("5 GHz"), "{a}");
    }

    #[test]
    fn disconnected_has_one_message() {
        let a = advise(&WifiStatus::default(), &[]);
        assert_eq!(a.len(), 1);
        assert!(a[0].contains("Not connected"));
    }
}
