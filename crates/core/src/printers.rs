//! Printers, their status and queued jobs.

use crate::platform::{json_items, jstr, powershell};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct PrinterInfo {
    pub name: String,
    pub driver: String,
    pub port: String,
    pub status: String,
    pub is_default: bool,
    pub shared: bool,
    pub jobs: u32,
    pub advice: Option<String>,
}

const SCRIPT: &str = r#"$def=(Get-CimInstance Win32_Printer -ErrorAction SilentlyContinue|Where-Object Default|Select-Object -First 1).Name
@(Get-Printer -ErrorAction SilentlyContinue|ForEach-Object{$j=@(Get-PrintJob -PrinterName $_.Name -ErrorAction SilentlyContinue);[pscustomobject]@{Name=$_.Name;Driver=$_.DriverName;Port=$_.PortName;Status=[string]$_.PrinterStatus;Shared=[bool]$_.Shared;Jobs=$j.Count;Default=($_.Name -eq $def)}})|ConvertTo-Json -Compress"#;

pub fn parse_printers(json: &str) -> Result<Vec<PrinterInfo>, String> {
    let mut v: Vec<PrinterInfo> = json_items(json)?
        .iter()
        .map(|p| {
            let status = jstr(p, "Status");
            let jobs = p["Jobs"].as_u64().unwrap_or(0) as u32;
            let normal = status.eq_ignore_ascii_case("Normal") || status.is_empty() || status.eq_ignore_ascii_case("Idle");
            let advice = if !normal {
                Some(match status.to_lowercase().as_str() {
                    "offline" => "The printer is offline: check power, cable or Wi-Fi, and that it is not set to \"Use Printer Offline\".".to_string(),
                    "papererror" | "paperjam" | "paperout" | "paperproblem" => "Paper problem: check for a jam or an empty tray.".to_string(),
                    "tonerlow" | "tonerout" => "Toner is low or empty.".to_string(),
                    "doorOpen" | "dooropen" => "A cover or door is open.".to_string(),
                    other => format!("Status: {other}."),
                })
            } else if jobs > 0 {
                Some(format!("{jobs} job(s) waiting. If they never print, use the \"Clear stuck print jobs\" fix."))
            } else {
                None
            };
            PrinterInfo {
                name: jstr(p, "Name"),
                driver: jstr(p, "Driver"),
                port: jstr(p, "Port"),
                status,
                is_default: p["Default"].as_bool().unwrap_or(false),
                shared: p["Shared"].as_bool().unwrap_or(false),
                jobs,
                advice,
            }
        })
        .collect();
    v.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(v)
}

pub fn list() -> Result<Vec<PrinterInfo>, String> {
    parse_printers(&powershell(SCRIPT)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_jobs_and_default() {
        let j = r#"[{"Name":"Office HP","Driver":"HP Universal","Port":"IP_10.0.0.5","Status":"Offline","Shared":false,"Jobs":3,"Default":true},
                    {"Name":"Microsoft Print to PDF","Driver":"MS PDF","Port":"PORTPROMPT:","Status":"Normal","Shared":false,"Jobs":0,"Default":false},
                    {"Name":"Stuck","Driver":"X","Port":"USB001","Status":"Normal","Shared":true,"Jobs":2,"Default":false}]"#;
        let v = parse_printers(j).unwrap();
        assert_eq!(v[0].name, "Office HP");
        assert!(v[0].advice.as_deref().unwrap().contains("offline"));
        let stuck = v.iter().find(|p| p.name == "Stuck").unwrap();
        assert!(stuck.advice.as_deref().unwrap().contains("2 job"));
        assert!(v.iter().find(|p| p.name.contains("PDF")).unwrap().advice.is_none());
    }

    #[test]
    fn single_and_none() {
        assert_eq!(parse_printers(r#"{"Name":"A","Driver":"d","Port":"p","Status":"Normal","Shared":false,"Jobs":0,"Default":false}"#).unwrap().len(), 1);
        assert!(parse_printers("").unwrap().is_empty());
    }
}
