//! Windows services (read only): what is running, and which automatic ones are not.

use crate::platform::{json_items, jstr, powershell};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ServiceInfo {
    pub name: String,
    pub display_name: String,
    pub state: String,
    pub start_mode: String,
    pub account: String,
    /// Set to start automatically but not running: sometimes a real fault.
    pub problem: bool,
}

const SCRIPT: &str = "@(Get-CimInstance Win32_Service | Select-Object Name,DisplayName,State,StartMode,StartName) | ConvertTo-Json -Compress";

pub fn parse_services(json: &str) -> Result<Vec<ServiceInfo>, String> {
    let mut v: Vec<ServiceInfo> = json_items(json)?
        .iter()
        .map(|x| {
            let state = jstr(x, "State");
            let start_mode = jstr(x, "StartMode");
            let problem = start_mode.eq_ignore_ascii_case("Auto") && !state.eq_ignore_ascii_case("Running");
            ServiceInfo {
                name: jstr(x, "Name"),
                display_name: jstr(x, "DisplayName"),
                state,
                start_mode,
                account: jstr(x, "StartName"),
                problem,
            }
        })
        .collect();
    v.sort_by_key(|s| s.display_name.to_lowercase());
    Ok(v)
}

pub fn list() -> Result<Vec<ServiceInfo>, String> {
    parse_services(&powershell(SCRIPT)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_automatic_but_stopped() {
        let j = r#"[{"Name":"Spooler","DisplayName":"Print Spooler","State":"Stopped","StartMode":"Auto","StartName":"LocalSystem"},
                    {"Name":"Dnscache","DisplayName":"DNS Client","State":"Running","StartMode":"Auto","StartName":"NT AUTHORITY\\NetworkService"},
                    {"Name":"Fax","DisplayName":"Fax","State":"Stopped","StartMode":"Manual","StartName":"LocalSystem"}]"#;
        let v = parse_services(j).unwrap();
        assert_eq!(v.len(), 3);
        assert_eq!(v.iter().filter(|s| s.problem).count(), 1);
        assert_eq!(v.iter().find(|s| s.problem).unwrap().name, "Spooler");
        assert_eq!(v[0].display_name, "DNS Client");
    }
}
