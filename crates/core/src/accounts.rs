//! Local user accounts and who has administrator rights, with plain warnings.

use crate::platform::{json_items, jstr, powershell};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct Account {
    pub name: String,
    pub enabled: bool,
    pub is_admin: bool,
    pub last_logon: String,
    pub password_required: bool,
    pub password_last_set: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountsReport {
    pub accounts: Vec<Account>,
    /// Members of Administrators that are not local accounts (domain users and groups).
    pub other_admins: Vec<String>,
}

const SCRIPT: &str = r#"$a=@(Get-LocalGroupMember -SID S-1-5-32-544 -ErrorAction SilentlyContinue|ForEach-Object{[pscustomobject]@{Name=$_.Name;Source=[string]$_.PrincipalSource}})
$u=@(Get-LocalUser -ErrorAction SilentlyContinue|ForEach-Object{[pscustomobject]@{Name=$_.Name;Enabled=[bool]$_.Enabled;LastLogon=$(if($_.LastLogon){$_.LastLogon.ToString('s')});PasswordRequired=[bool]$_.PasswordRequired;PasswordLastSet=$(if($_.PasswordLastSet){$_.PasswordLastSet.ToString('s')})}})
[pscustomobject]@{Admins=$a;Users=$u}|ConvertTo-Json -Depth 4 -Compress"#;

fn list_of(v: &Value, k: &str) -> Vec<Value> {
    match v.get(k) {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Null) | None => vec![],
        Some(o) => vec![o.clone()],
    }
}

/// "ACME\\Bob" and "Bob" both match account "Bob".
fn short(name: &str) -> String {
    name.rsplit('\\').next().unwrap_or(name).to_lowercase()
}

pub fn parse_accounts(json: &str, today: &str) -> Result<AccountsReport, String> {
    let items = json_items(json)?;
    let v = items.first().ok_or("no account data")?;
    let admins = list_of(v, "Admins");
    let admin_names: Vec<String> = admins.iter().map(|a| short(&jstr(a, "Name"))).collect();
    let mut accounts: Vec<Account> = list_of(v, "Users")
        .iter()
        .map(|u| {
            let name = jstr(u, "Name");
            let enabled = u["Enabled"].as_bool().unwrap_or(false);
            let password_required = u["PasswordRequired"].as_bool().unwrap_or(true);
            let last_logon = jstr(u, "LastLogon");
            let is_admin = admin_names.contains(&name.to_lowercase());
            let mut warnings = Vec::new();
            if enabled && !password_required {
                warnings.push("No password is required to sign in.".to_string());
            }
            if enabled && name.eq_ignore_ascii_case("Administrator") {
                warnings.push("The built-in Administrator account is enabled; it is a common attack target.".to_string());
            }
            if enabled && last_logon.is_empty() && !is_default_account(&name) {
                warnings.push("Enabled but has never signed in.".to_string());
            } else if enabled && !last_logon.is_empty() && days_between(&last_logon, today).is_some_and(|d| d > 90) {
                warnings.push("Has not signed in for over 90 days.".to_string());
            }
            Account { name, enabled, is_admin, last_logon, password_required, password_last_set: jstr(u, "PasswordLastSet"), warnings }
        })
        .collect();
    accounts.sort_by(|a, b| b.is_admin.cmp(&a.is_admin).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    let local: Vec<String> = accounts.iter().map(|a| a.name.to_lowercase()).collect();
    let other_admins = admins
        .iter()
        .map(|a| jstr(a, "Name"))
        .filter(|n| !local.contains(&short(n)))
        .collect();
    Ok(AccountsReport { accounts, other_admins })
}

fn is_default_account(name: &str) -> bool {
    ["defaultaccount", "guest", "wdagutilityaccount", "administrator"].contains(&name.to_lowercase().as_str())
}

/// Whole days between two "YYYY-MM-DD..." strings (approximate month lengths are fine here).
fn days_between(from: &str, to: &str) -> Option<i64> {
    let p = |s: &str| -> Option<i64> {
        let y: i64 = s.get(0..4)?.parse().ok()?;
        let m: i64 = s.get(5..7)?.parse().ok()?;
        let d: i64 = s.get(8..10)?.parse().ok()?;
        Some(y * 365 + m * 30 + d)
    };
    Some(p(to)? - p(from)?)
}

pub fn list() -> Result<AccountsReport, String> {
    let today = crate::timefmt::today_iso();
    parse_accounts(&powershell(SCRIPT)?, &today)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"Admins":[{"Name":"PC1\\Alice","Source":"Local"},{"Name":"PC1\\Administrator","Source":"Local"},{"Name":"ACME\\Domain Admins","Source":"ActiveDirectory"}],
      "Users":[
       {"Name":"Alice","Enabled":true,"LastLogon":"2026-11-30T08:00:00","PasswordRequired":true,"PasswordLastSet":"2026-01-01T00:00:00"},
       {"Name":"Administrator","Enabled":true,"LastLogon":null,"PasswordRequired":true,"PasswordLastSet":null},
       {"Name":"Bob","Enabled":true,"LastLogon":"2026-01-02T08:00:00","PasswordRequired":false,"PasswordLastSet":null},
       {"Name":"Guest","Enabled":false,"LastLogon":null,"PasswordRequired":false,"PasswordLastSet":null}]}"#;

    #[test]
    fn empty_object_last_logon_means_never() {
        let j = r#"{"Admins":[],"Users":[{"Name":"Dana","Enabled":true,"LastLogon":{},"PasswordRequired":true,"PasswordLastSet":{}}]}"#;
        let r = parse_accounts(j, "2026-12-02").unwrap();
        assert_eq!(r.accounts[0].last_logon, "");
        assert!(r.accounts[0].warnings.iter().any(|w| w.contains("never signed in")));
    }

    #[test]
    fn finds_admins_and_warnings() {
        let r = parse_accounts(SAMPLE, "2026-12-02").unwrap();
        assert_eq!(r.accounts.len(), 4);
        assert!(r.accounts[0].is_admin);
        let alice = r.accounts.iter().find(|a| a.name == "Alice").unwrap();
        assert!(alice.is_admin && alice.warnings.is_empty());
        let admin = r.accounts.iter().find(|a| a.name == "Administrator").unwrap();
        assert!(admin.warnings.iter().any(|w| w.contains("built-in")));
        let bob = r.accounts.iter().find(|a| a.name == "Bob").unwrap();
        assert!(!bob.is_admin);
        assert!(bob.warnings.iter().any(|w| w.contains("No password")));
        assert!(bob.warnings.iter().any(|w| w.contains("90 days")));
        let guest = r.accounts.iter().find(|a| a.name == "Guest").unwrap();
        assert!(guest.warnings.is_empty());
        assert_eq!(r.other_admins, vec!["ACME\\Domain Admins".to_string()]);
    }
}
