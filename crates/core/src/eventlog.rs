//! Recent critical/error events from the Windows System and Application logs,
//! grouped and explained in plain language.

use crate::platform::{json_items, jstr, powershell};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize)]
pub struct EventItem {
    pub time: String,
    pub log: String,
    pub provider: String,
    pub id: u32,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EventGroup {
    pub provider: String,
    pub id: u32,
    pub level: String,
    pub count: usize,
    pub latest: String,
    pub sample: String,
    pub explanation: Option<String>,
}

/// What a well-known event means for a human.
pub fn explain(provider: &str, id: u32) -> Option<&'static str> {
    Some(match (provider, id) {
        ("Microsoft-Windows-Kernel-Power", 41) => "The PC shut down without a clean shutdown: power loss, a crash, or the power button held down.",
        ("EventLog", 6008) => "The previous shutdown was unexpected.",
        ("Microsoft-Windows-WER-SystemErrorReporting", 1001) => "Windows restarted after a blue screen (bug check).",
        ("Application Error", 1000) => "A program crashed.",
        ("Application Hang", 1002) => "A program stopped responding and was closed.",
        ("disk", 7) => "Disk reported a bad block. Check drive health (SMART) and back up.",
        ("disk", 11) => "A disk controller or cable error. Check cables and drive health.",
        ("disk", 15) => "A disk was not ready. Often a failing or disconnecting drive.",
        ("disk", 51) => "An error occurred while paging to disk. Often a failing drive or cable.",
        ("disk", 153) => "A disk operation had to be retried. A sign of a struggling drive.",
        ("Ntfs", 55) => "File-system corruption was found. Run chkdsk on that drive.",
        ("Microsoft-Windows-WHEA-Logger", _) => "A hardware error was reported by the CPU, memory or a PCIe device. Possible failing hardware.",
        ("Service Control Manager", 7000) | ("Service Control Manager", 7009) => "A Windows service failed to start (or timed out).",
        ("Service Control Manager", 7031) | ("Service Control Manager", 7034) => "A Windows service crashed unexpectedly.",
        ("Microsoft-Windows-DistributedCOM", 10016) => "A harmless permission warning that most PCs log. Safe to ignore.",
        _ => return None,
    })
}

pub fn parse_events(json: &str) -> Result<Vec<EventItem>, String> {
    Ok(json_items(json)?
        .iter()
        .map(|v| EventItem {
            time: jstr(v, "Time"),
            log: jstr(v, "Log"),
            provider: jstr(v, "Provider"),
            id: v.get("Id").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            level: jstr(v, "Level"),
            message: jstr(v, "Message"),
        })
        .collect())
}

/// Same source + same id = one line with a count, most frequent first.
pub fn group_events(items: &[EventItem]) -> Vec<EventGroup> {
    let mut map: HashMap<(String, u32), EventGroup> = HashMap::new();
    for e in items {
        let g = map.entry((e.provider.clone(), e.id)).or_insert_with(|| EventGroup {
            provider: e.provider.clone(),
            id: e.id,
            level: e.level.clone(),
            count: 0,
            latest: e.time.clone(),
            sample: e.message.clone(),
            explanation: explain(&e.provider, e.id).map(String::from),
        });
        g.count += 1;
        if e.time > g.latest {
            g.latest = e.time.clone();
        }
    }
    let mut v: Vec<EventGroup> = map.into_values().collect();
    // Explained, serious things first within equal counts; otherwise most frequent first.
    v.sort_by(|a, b| b.count.cmp(&a.count).then(a.provider.cmp(&b.provider)));
    v
}

pub fn recent_errors(days: u32) -> Result<Vec<EventItem>, String> {
    let days = days.clamp(1, 90);
    let script = format!(
        r#"$s=(Get-Date).AddDays(-{days}); @(Get-WinEvent -FilterHashtable @{{LogName='System','Application';Level=1,2;StartTime=$s}} -MaxEvents 500 -ErrorAction SilentlyContinue | ForEach-Object {{ [pscustomobject]@{{Time=$_.TimeCreated.ToString('s');Log=$_.LogName;Provider=$_.ProviderName;Id=$_.Id;Level=$_.LevelDisplayName;Message=(($_.Message -split "`r?`n")[0])}} }}) | ConvertTo-Json -Compress"#
    );
    parse_events(&powershell(&script)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
      {"Time":"2026-12-01T08:00:00","Log":"System","Provider":"Microsoft-Windows-Kernel-Power","Id":41,"Level":"Critical","Message":"The system has rebooted"},
      {"Time":"2026-12-02T09:00:00","Log":"System","Provider":"Microsoft-Windows-Kernel-Power","Id":41,"Level":"Critical","Message":"The system has rebooted"},
      {"Time":"2026-12-02T10:00:00","Log":"Application","Provider":"Application Error","Id":1000,"Level":"Error","Message":"Faulting application x.exe"},
      {"Time":"2026-12-02T10:05:00","Log":"System","Provider":"Weird","Id":9,"Level":"Error","Message":"?"},
      {"Time":"2026-12-02T10:06:00","Log":"System","Provider":"Weird","Id":9,"Level":"Error","Message":"?"},
      {"Time":"2026-12-02T10:07:00","Log":"System","Provider":"Weird","Id":9,"Level":"Error","Message":"?"}
    ]"#;

    #[test]
    fn groups_counts_and_explains() {
        let items = parse_events(SAMPLE).unwrap();
        assert_eq!(items.len(), 6);
        let g = group_events(&items);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0].provider, "Weird");
        assert_eq!(g[0].count, 3);
        assert!(g[0].explanation.is_none());
        let kp = g.iter().find(|x| x.id == 41).unwrap();
        assert_eq!(kp.count, 2);
        assert_eq!(kp.latest, "2026-12-02T09:00:00");
        assert!(kp.explanation.as_deref().unwrap().contains("shut down"));
    }

    #[test]
    fn empty_and_single_results_parse() {
        assert!(parse_events("").unwrap().is_empty());
        let one = r#"{"Time":"t","Log":"System","Provider":"disk","Id":7,"Level":"Error","Message":"bad block"}"#;
        assert_eq!(parse_events(one).unwrap().len(), 1);
    }
}
