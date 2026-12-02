//! Battery wear: how much charge the battery can still hold compared to when it was new.

use crate::platform::{json_items, powershell};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub enum Condition {
    Good,
    Fair,
    Worn,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatteryInfo {
    /// False on desktops and PCs without a battery.
    pub present: bool,
    pub name: String,
    pub charge_percent: Option<u32>,
    pub status: String,
    pub design_mwh: Option<u64>,
    pub full_mwh: Option<u64>,
    pub cycles: Option<u64>,
    /// Full-charge capacity as a percent of design capacity.
    pub health_percent: Option<f64>,
    pub condition: Condition,
    pub advice: String,
}

const SCRIPT: &str = r#"$b=@(Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue)[0]
$f=@(Get-CimInstance -Namespace root/wmi -ClassName BatteryFullChargedCapacity -ErrorAction SilentlyContinue)[0]
$s=@(Get-CimInstance -Namespace root/wmi -ClassName BatteryStaticData -ErrorAction SilentlyContinue)[0]
$c=@(Get-CimInstance -Namespace root/wmi -ClassName BatteryCycleCount -ErrorAction SilentlyContinue)[0]
[pscustomobject]@{Present=[bool]$b;Name=$b.Name;Charge=$b.EstimatedChargeRemaining;Status=$b.BatteryStatus;Full=$f.FullChargedCapacity;Design=$s.DesignedCapacity;Cycles=$c.CycleCount} | ConvertTo-Json -Compress"#;

fn status_text(code: u64) -> &'static str {
    match code {
        1 => "Discharging",
        2 => "On AC power",
        3 => "Fully charged",
        4 => "Low",
        5 => "Critical",
        6..=9 => "Charging",
        11 => "Partially charged",
        _ => "Unknown",
    }
}

pub fn parse_battery(json: &str) -> Result<BatteryInfo, String> {
    let items = json_items(json)?;
    let v = items.first().ok_or("no battery data")?;
    let num = |k: &str| v.get(k).and_then(|x| x.as_u64());
    let present = v.get("Present").and_then(|x| x.as_bool()).unwrap_or(false);
    if !present {
        return Ok(BatteryInfo {
            present: false,
            name: String::new(),
            charge_percent: None,
            status: String::new(),
            design_mwh: None,
            full_mwh: None,
            cycles: None,
            health_percent: None,
            condition: Condition::Unknown,
            advice: "No battery found. This looks like a desktop PC.".into(),
        });
    }
    let design = num("Design").filter(|d| *d > 0);
    let full = num("Full").filter(|f| *f > 0);
    let health = match (full, design) {
        (Some(f), Some(d)) => Some((f as f64 * 100.0 / d as f64).min(100.0)),
        _ => None,
    };
    let (condition, advice) = match health {
        Some(h) if h >= 80.0 => (Condition::Good, "Battery is in good shape.".to_string()),
        Some(h) if h >= 60.0 => (Condition::Fair, format!("The battery holds {h:.0}% of its original capacity. Runtime is reduced; consider a replacement if it is too short for you.")),
        Some(h) => (Condition::Worn, format!("The battery holds only {h:.0}% of its original capacity. Replacement is recommended.")),
        None => (Condition::Unknown, "Windows did not report capacity numbers for this battery (common on some desktops, VMs and older laptops).".to_string()),
    };
    Ok(BatteryInfo {
        present,
        name: v.get("Name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        charge_percent: num("Charge").map(|c| c as u32),
        status: num("Status").map(|s| status_text(s).to_string()).unwrap_or_default(),
        design_mwh: design,
        full_mwh: full,
        cycles: num("Cycles").filter(|c| *c > 0),
        health_percent: health,
        condition,
        advice,
    })
}

pub fn read() -> Result<BatteryInfo, String> {
    parse_battery(&powershell(SCRIPT)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worn_battery() {
        let b = parse_battery(r#"{"Present":true,"Name":"DELL X","Charge":80,"Status":2,"Full":24000,"Design":50000,"Cycles":612}"#).unwrap();
        assert_eq!(b.condition, Condition::Worn);
        assert!((b.health_percent.unwrap() - 48.0).abs() < 0.01);
        assert_eq!(b.status, "On AC power");
        assert_eq!(b.cycles, Some(612));
    }

    #[test]
    fn good_and_capped_at_100() {
        let b = parse_battery(r#"{"Present":true,"Name":"X","Charge":100,"Status":3,"Full":52000,"Design":50000,"Cycles":null}"#).unwrap();
        assert_eq!(b.condition, Condition::Good);
        assert_eq!(b.health_percent, Some(100.0));
        assert_eq!(b.cycles, None);
    }

    #[test]
    fn desktop_has_no_battery() {
        let b = parse_battery(r#"{"Present":false,"Name":null,"Charge":null,"Status":null,"Full":null,"Design":null,"Cycles":null}"#).unwrap();
        assert!(!b.present);
        assert!(b.advice.contains("desktop"));
    }

    #[test]
    fn missing_capacity_is_unknown_not_a_guess() {
        let b = parse_battery(r#"{"Present":true,"Name":"X","Charge":55,"Status":1,"Full":null,"Design":null,"Cycles":null}"#).unwrap();
        assert_eq!(b.condition, Condition::Unknown);
        assert!(b.health_percent.is_none());
    }
}
