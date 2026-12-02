//! Wi-Fi signal monitor: samples signal strength and the access point every two seconds for a
//! minute, then reports weak signal, sudden dips, drops and roaming between access points.
//!
//! Uses `netsh wlan show interfaces`, whose labels are read in English like the Wi-Fi page.

use crate::diag::{Finding, Series, Table, ToolReport};
use crate::disk::Progress;
use crate::wifi::{parse_interfaces, WifiStatus};

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub connected: bool,
    pub signal: Option<u32>,
    pub bssid: String,
    pub channel: Option<u32>,
}

impl From<&WifiStatus> for Sample {
    fn from(s: &WifiStatus) -> Self {
        Sample { connected: s.connected, signal: s.signal_percent, bssid: s.bssid.to_lowercase(), channel: s.channel }
    }
}

pub fn judge(samples: &[Sample]) -> Vec<Finding> {
    let mut v = Vec::new();
    if samples.is_empty() {
        return vec![Finding::unknown("Wi-Fi signal", "no samples were taken")];
    }
    let connected: Vec<&Sample> = samples.iter().filter(|s| s.connected).collect();
    if connected.is_empty() {
        return vec![Finding::bad("Not connected to Wi-Fi", "The PC was not connected to a wireless network during the test.").advice("Connect to a network first, or this PC may be on a cable. If Wi-Fi should work, check the adapter and the WLAN service.")];
    }
    let signals: Vec<u32> = connected.iter().filter_map(|s| s.signal).collect();
    if signals.is_empty() {
        return vec![Finding::unknown("Wi-Fi signal", "Windows did not report a signal value. The labels are only read on English Windows.")];
    }
    let avg = signals.iter().sum::<u32>() as f32 / signals.len() as f32;
    let min = *signals.iter().min().unwrap();
    let max = *signals.iter().max().unwrap();
    let detail = format!("Average {avg:.0}%, lowest {min}%, highest {max}%.");
    if avg < 40.0 {
        v.push(Finding::bad("Weak Wi-Fi signal", detail).advice("Move closer to the access point or remove walls and metal between them. A weak signal means slow speed and dropouts. Consider an extra access point or a cable.").guide("wifi-drops"));
    } else if avg < 60.0 {
        v.push(Finding::warn("Fair Wi-Fi signal", detail).advice("Usable, but it will drop in busy moments. Moving closer or changing the access point's channel helps.").guide("wifi-drops"));
    } else {
        v.push(Finding::ok("Wi-Fi signal", detail));
    }

    // Sudden dips: a fall of 25 points or more between samples.
    let dips = signals.windows(2).filter(|w| w[0] >= w[1] + 25).count();
    if dips >= 2 {
        v.push(Finding::warn("Signal drops suddenly", format!("{dips} sudden drops during the test, which points to interference or a moving obstacle.")).advice("Look for microwaves, cordless phones or neighbouring networks on the same channel (see Wi-Fi diagnostics).").page("NetWifi"));
    }

    let lost = samples.iter().filter(|s| !s.connected).count();
    if lost > 0 {
        v.push(Finding::bad("Wi-Fi disconnected during the test", format!("Disconnected in {lost} of {} samples.", samples.len())).advice("Update the Wi-Fi driver, turn off power saving for the adapter, and check the access point.").page("SysDevices").guide("wifi-drops"));
    }

    // Roaming: how often the access point changed.
    let ids: Vec<&str> = connected.iter().map(|s| s.bssid.as_str()).filter(|b| !b.is_empty()).collect();
    let changes = ids.windows(2).filter(|w| w[0] != w[1]).count();
    let distinct = {
        let mut d = ids.clone();
        d.sort();
        d.dedup();
        d.len()
    };
    if changes >= 3 {
        v.push(Finding::warn("Jumping between access points", format!("Changed access point {changes} times between {distinct} access points in one minute.")).advice("The PC cannot decide which access point is best. Lower the roaming aggressiveness in the adapter properties, or reduce the overlap of access points.").guide("wifi-drops"));
    } else if changes > 0 {
        v.push(Finding::info("Roamed between access points", format!("Changed access point {changes} time(s) between {distinct} access points.")));
    }
    v
}

pub fn read_sample() -> Result<Sample, String> {
    #[cfg(windows)]
    {
        let out = crate::platform::run_capture("netsh", &["wlan", "show", "interfaces"])?;
        let low = out.to_lowercase();
        if low.contains("not running") || low.contains("no wireless interface") {
            return Err("No Wi-Fi adapter was found (or the WLAN service is not running).".into());
        }
        Ok(Sample::from(&parse_interfaces(&out)))
    }
    #[cfg(not(windows))]
    {
        let _ = parse_interfaces;
        Err("Wi-Fi monitoring uses Windows (netsh) and is only available on Windows.".into())
    }
}

pub fn report(p: &Progress) -> Result<ToolReport, String> {
    let mut samples = Vec::new();
    for i in 0..30 {
        if p.is_cancelled() {
            break;
        }
        match read_sample() {
            Ok(s) => samples.push(s),
            Err(e) if samples.is_empty() => return Err(e),
            Err(_) => {}
        }
        p.tick(0);
        if i < 29 {
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    }
    let mut r = ToolReport::new("Wi-Fi signal monitor");
    r.findings = judge(&samples);
    r.series.push(Series { name: "Signal".into(), unit: "%".into(), values: samples.iter().map(|s| s.signal.unwrap_or(0) as f32).collect(), max: 100.0 });
    let mut aps: Vec<(String, usize, Option<u32>)> = Vec::new();
    for s in samples.iter().filter(|s| s.connected && !s.bssid.is_empty()) {
        match aps.iter_mut().find(|a| a.0 == s.bssid) {
            Some(a) => a.1 += 1,
            None => aps.push((s.bssid.clone(), 1, s.channel)),
        }
    }
    if !aps.is_empty() {
        let mut t = Table::new("Access points seen", &["Access point (BSSID)", "Samples", "Channel"]);
        t.rows = aps.iter().map(|(b, n, c)| vec![b.clone(), n.to_string(), c.map(|c| c.to_string()).unwrap_or_default()]).collect();
        r.tables.push(t);
    }
    r.notes.push("Walk around with the PC while this runs to find weak spots: one sample every two seconds for one minute.".into());
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Severity;

    fn s(sig: u32, bssid: &str) -> Sample {
        Sample { connected: true, signal: Some(sig), bssid: bssid.into(), channel: Some(6) }
    }

    #[test]
    fn strong_and_steady_is_fine() {
        let v = judge(&(0..30).map(|_| s(85, "aa")).collect::<Vec<_>>());
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].severity, Severity::Ok);
    }

    #[test]
    fn weak_signal_is_a_problem() {
        let v = judge(&(0..30).map(|_| s(25, "aa")).collect::<Vec<_>>());
        assert_eq!(v[0].severity, Severity::Bad);
    }

    #[test]
    fn dips_roaming_and_drops() {
        let mut x = vec![];
        for i in 0..12 {
            x.push(s(if i % 4 == 0 { 40 } else { 90 }, if i % 3 == 0 { "aa" } else { "bb" }));
        }
        x.push(Sample { connected: false, signal: None, bssid: String::new(), channel: None });
        let v = judge(&x);
        assert!(v.iter().any(|f| f.title == "Signal drops suddenly"));
        assert!(v.iter().any(|f| f.title == "Jumping between access points"));
        assert!(v.iter().any(|f| f.title == "Wi-Fi disconnected during the test"));
    }

    #[test]
    fn one_roam_is_only_information() {
        let mut x: Vec<Sample> = (0..10).map(|_| s(80, "aa")).collect();
        x.extend((0..10).map(|_| s(80, "bb")));
        let v = judge(&x);
        assert!(v.iter().any(|f| f.severity == Severity::Info && f.title.starts_with("Roamed")));
        assert!(!v.iter().any(|f| f.severity <= Severity::Warn));
    }

    #[test]
    fn not_connected_and_missing_values() {
        assert_eq!(judge(&[Sample { connected: false, signal: None, bssid: String::new(), channel: None }])[0].severity, Severity::Bad);
        assert_eq!(judge(&[])[0].severity, Severity::Unknown);
        assert_eq!(judge(&[Sample { connected: true, signal: None, bssid: "a".into(), channel: None }])[0].severity, Severity::Unknown);
    }
}
