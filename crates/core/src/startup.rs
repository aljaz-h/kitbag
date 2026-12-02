//! Programs that start with Windows (registry Run keys and Startup folders).

use crate::platform::{json_items, jstr, powershell};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
    pub location: String,
    pub user: String,
    /// "All users" or "This user", from where the entry lives.
    pub scope: String,
    /// The program the entry launches no longer exists (a leftover from an uninstall).
    pub target_missing: bool,
}

const SCRIPT: &str = "@(Get-CimInstance Win32_StartupCommand | Select-Object Name,Command,Location,User) | ConvertTo-Json -Compress";

/// The program path inside a startup command line: quoted, or up to the first `.exe`.
pub fn exe_path_of(cmd: &str) -> Option<String> {
    let c = cmd.trim();
    if let Some(rest) = c.strip_prefix('"') {
        return rest.split('"').next().map(|s| s.to_string()).filter(|s| !s.is_empty());
    }
    let lower = c.to_lowercase();
    let end = lower.find(".exe")? + 4;
    Some(c[..end].to_string())
}

fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(j) => {
                let name = &after[..j];
                out.push_str(&std::env::var(name).unwrap_or_else(|_| format!("%{name}%")));
                rest = &after[j + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn parse_startup(json: &str) -> Result<Vec<StartupItem>, String> {
    let mut items: Vec<StartupItem> = json_items(json)?
        .iter()
        .map(|v| {
            let location = jstr(v, "Location");
            let command = jstr(v, "Command");
            let user = jstr(v, "User");
            let scope = if location.to_uppercase().starts_with("HKLM") || user.to_lowercase().contains("public") {
                "All users"
            } else {
                "This user"
            };
            let target_missing = exe_path_of(&command)
                .map(|p| {
                    let p = expand_env(&p);
                    p.contains(':') && !p.contains('%') && !std::path::Path::new(&p).exists()
                })
                .unwrap_or(false);
            StartupItem { name: jstr(v, "Name"), command, location, user, scope: scope.into(), target_missing }
        })
        .collect();
    items.sort_by_key(|i| i.name.to_lowercase());
    Ok(items)
}

pub fn list() -> Result<Vec<StartupItem>, String> {
    parse_startup(&powershell(SCRIPT)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_program_in_a_command() {
        assert_eq!(exe_path_of(r#""C:\Program Files\App\app.exe" --silent"#).as_deref(), Some(r"C:\Program Files\App\app.exe"));
        assert_eq!(exe_path_of(r"C:\Tools\x.exe /min").as_deref(), Some(r"C:\Tools\x.exe"));
        assert_eq!(exe_path_of("rundll32 foo"), None);
    }

    #[test]
    fn parses_one_or_many_and_flags_missing() {
        let one = r#"{"Name":"Updater","Command":"\"C:\\Nope\\gone.exe\" /bg","Location":"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run","User":"Public"}"#;
        let v = parse_startup(one).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].scope, "All users");
        assert!(v[0].target_missing);
        let many = format!("[{one},{one}]");
        assert_eq!(parse_startup(&many).unwrap().len(), 2);
        assert!(parse_startup("").unwrap().is_empty());
    }
}
