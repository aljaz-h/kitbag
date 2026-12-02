//! One-page security health check: antivirus, firewall, disk encryption, updates, restart,
//! activation, Secure Boot and TPM. Read only; some items need administrator rights.

use crate::platform::{json_items, powershell};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Status {
    Good,
    Warning,
    Bad,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct SecurityCheck {
    pub name: String,
    pub status: Status,
    pub detail: String,
}

const SCRIPT: &str = r#"$o=[ordered]@{}
try{$m=Get-MpComputerStatus -ErrorAction Stop;$o.Defender=@{Enabled=[bool]$m.AntivirusEnabled;Realtime=[bool]$m.RealTimeProtectionEnabled;SigAge=[int]$m.AntivirusSignatureAge}}catch{$o.Defender=$null}
try{$o.AvProducts=@(Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct -ErrorAction Stop|ForEach-Object{[string]$_.displayName})}catch{$o.AvProducts=@()}
try{$o.Firewall=@(Get-NetFirewallProfile -ErrorAction Stop|ForEach-Object{@{Name=[string]$_.Name;Enabled=[bool]$_.Enabled}})}catch{$o.Firewall=@()}
try{$o.BitLocker=@(Get-BitLockerVolume -ErrorAction Stop|ForEach-Object{@{Mount=[string]$_.MountPoint;Protected=([string]$_.ProtectionStatus -eq 'On')}})}catch{$o.BitLocker=$null}
try{$h=Get-HotFix -ErrorAction Stop|Where-Object InstalledOn|Sort-Object InstalledOn -Descending|Select-Object -First 1;$o.LastHotfixDays=$(if($h){[int]((Get-Date)-$h.InstalledOn).TotalDays}else{$null})}catch{$o.LastHotfixDays=$null}
$o.RebootPending=[bool]((Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending') -or (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired'))
try{$l=Get-CimInstance SoftwareLicensingProduct -Filter "PartialProductKey IS NOT NULL AND Name LIKE 'Windows%'" -ErrorAction Stop|Select-Object -First 1;$o.Activation=$(if($l){[int]$l.LicenseStatus}else{$null})}catch{$o.Activation=$null}
try{$o.SecureBoot=[bool](Confirm-SecureBootUEFI -ErrorAction Stop)}catch{$o.SecureBoot=$null}
try{$t=Get-Tpm -ErrorAction Stop;$o.Tpm=@{Present=[bool]$t.TpmPresent;Ready=[bool]$t.TpmReady}}catch{$o.Tpm=$null}
$o|ConvertTo-Json -Depth 5 -Compress"#;

fn check(name: &str, status: Status, detail: impl Into<String>) -> SecurityCheck {
    SecurityCheck { name: name.into(), status, detail: detail.into() }
}

fn arr(v: &Value, k: &str) -> Vec<Value> {
    match v.get(k) {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Null) | None => vec![],
        Some(o) => vec![o.clone()],
    }
}

/// Turn the raw facts into checks with plain-language verdicts.
pub fn evaluate(json: &str) -> Result<Vec<SecurityCheck>, String> {
    let items = json_items(json)?;
    let v = items.first().ok_or("no security data")?;
    let mut out = Vec::new();

    // Antivirus
    let av: Vec<String> = arr(v, "AvProducts").iter().filter_map(|x| x.as_str().map(String::from)).collect();
    match v.get("Defender").filter(|d| d.is_object()) {
        Some(d) => {
            let enabled = d["Enabled"].as_bool().unwrap_or(false);
            let rt = d["Realtime"].as_bool().unwrap_or(false);
            let age = d["SigAge"].as_i64().unwrap_or(0);
            if enabled && rt {
                if age > 7 {
                    out.push(check("Antivirus", Status::Warning, format!("Microsoft Defender is on, but its definitions are {age} days old.")));
                } else {
                    out.push(check("Antivirus", Status::Good, "Microsoft Defender is on with real-time protection and current definitions."));
                }
            } else if av.iter().any(|a| !a.to_lowercase().contains("defender")) {
                out.push(check("Antivirus", Status::Good, format!("Protected by {} (Defender is off, as expected with another antivirus).", av.join(", "))));
            } else {
                out.push(check("Antivirus", Status::Bad, "Microsoft Defender is turned off and no other antivirus was found."));
            }
        }
        None if !av.is_empty() => out.push(check("Antivirus", Status::Good, format!("Protected by {}.", av.join(", ")))),
        None => out.push(check("Antivirus", Status::Unknown, "Could not read antivirus status (needs administrator rights, or no antivirus is installed).")),
    }

    // Firewall
    let fw = arr(v, "Firewall");
    if fw.is_empty() {
        out.push(check("Firewall", Status::Unknown, "Could not read firewall status."));
    } else {
        let off: Vec<String> = fw.iter().filter(|p| !p["Enabled"].as_bool().unwrap_or(false)).filter_map(|p| p["Name"].as_str().map(String::from)).collect();
        if off.is_empty() {
            out.push(check("Firewall", Status::Good, "Windows Firewall is on for all network profiles."));
        } else {
            out.push(check("Firewall", Status::Bad, format!("Windows Firewall is off for: {}.", off.join(", "))));
        }
    }

    // BitLocker
    match v.get("BitLocker").filter(|b| b.is_array()) {
        None => out.push(check("Disk encryption", Status::Unknown, "Could not read BitLocker status (needs administrator rights, or this Windows edition has no BitLocker).")),
        Some(b) => {
            let vols = b.as_array().cloned().unwrap_or_default();
            let unprotected: Vec<String> = vols.iter().filter(|x| !x["Protected"].as_bool().unwrap_or(false)).filter_map(|x| x["Mount"].as_str().map(String::from)).collect();
            if vols.is_empty() || unprotected.len() == vols.len() {
                out.push(check("Disk encryption", Status::Warning, "BitLocker is not protecting any drive. A lost laptop would expose its data."));
            } else if unprotected.is_empty() {
                out.push(check("Disk encryption", Status::Good, "BitLocker protects all drives."));
            } else {
                out.push(check("Disk encryption", Status::Warning, format!("Not encrypted: {}.", unprotected.join(", "))));
            }
        }
    }

    // Updates
    match v.get("LastHotfixDays").and_then(|d| d.as_i64()) {
        Some(d) if d <= 45 => out.push(check("Windows updates", Status::Good, format!("The last update was installed {d} days ago."))),
        Some(d) if d <= 90 => out.push(check("Windows updates", Status::Warning, format!("The last update was installed {d} days ago. Check Windows Update."))),
        Some(d) => out.push(check("Windows updates", Status::Bad, format!("The last update was installed {d} days ago. The PC is likely missing security fixes."))),
        None => out.push(check("Windows updates", Status::Unknown, "Could not tell when updates were last installed.")),
    }

    // Restart
    if v["RebootPending"].as_bool().unwrap_or(false) {
        out.push(check("Pending restart", Status::Warning, "Windows is waiting for a restart to finish installing updates."));
    } else {
        out.push(check("Pending restart", Status::Good, "No restart is pending."));
    }

    // Activation
    match v.get("Activation").and_then(|a| a.as_i64()) {
        Some(1) => out.push(check("Windows activation", Status::Good, "Windows is activated.")),
        Some(n) => out.push(check("Windows activation", Status::Warning, format!("Windows is not fully activated (license status {n})."))),
        None => out.push(check("Windows activation", Status::Unknown, "Could not read the activation status.")),
    }

    // Secure Boot, TPM
    match v.get("SecureBoot").and_then(|b| b.as_bool()) {
        Some(true) => out.push(check("Secure Boot", Status::Good, "Secure Boot is on.")),
        Some(false) => out.push(check("Secure Boot", Status::Warning, "Secure Boot is off.")),
        None => out.push(check("Secure Boot", Status::Unknown, "Not available (older BIOS mode, a virtual machine, or needs administrator rights).")),
    }
    match v.get("Tpm").filter(|t| t.is_object()) {
        Some(t) if t["Present"].as_bool().unwrap_or(false) && t["Ready"].as_bool().unwrap_or(false) => out.push(check("TPM chip", Status::Good, "A TPM is present and ready.")),
        Some(t) if t["Present"].as_bool().unwrap_or(false) => out.push(check("TPM chip", Status::Warning, "A TPM is present but not ready.")),
        Some(_) => out.push(check("TPM chip", Status::Warning, "No TPM found (Windows 11 requires one).")),
        None => out.push(check("TPM chip", Status::Unknown, "Could not read TPM status (needs administrator rights).")),
    }
    Ok(out)
}

pub fn run() -> Result<Vec<SecurityCheck>, String> {
    evaluate(&powershell(SCRIPT)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(v: &'a [SecurityCheck], name: &str) -> &'a SecurityCheck {
        v.iter().find(|c| c.name == name).unwrap()
    }

    #[test]
    fn healthy_machine() {
        let j = r#"{"Defender":{"Enabled":true,"Realtime":true,"SigAge":1},"AvProducts":["Windows Defender"],
          "Firewall":[{"Name":"Domain","Enabled":true},{"Name":"Private","Enabled":true},{"Name":"Public","Enabled":true}],
          "BitLocker":[{"Mount":"C:","Protected":true}],"LastHotfixDays":12,"RebootPending":false,"Activation":1,
          "SecureBoot":true,"Tpm":{"Present":true,"Ready":true}}"#;
        let r = evaluate(j).unwrap();
        assert_eq!(r.len(), 8);
        assert!(r.iter().all(|c| c.status == Status::Good), "{r:?}");
    }

    #[test]
    fn problems_are_called_out() {
        let j = r#"{"Defender":{"Enabled":false,"Realtime":false,"SigAge":30},"AvProducts":[],
          "Firewall":[{"Name":"Public","Enabled":false},{"Name":"Private","Enabled":true}],
          "BitLocker":[{"Mount":"C:","Protected":false}],"LastHotfixDays":200,"RebootPending":true,"Activation":5,
          "SecureBoot":false,"Tpm":{"Present":false,"Ready":false}}"#;
        let r = evaluate(j).unwrap();
        assert_eq!(find(&r, "Antivirus").status, Status::Bad);
        assert_eq!(find(&r, "Firewall").status, Status::Bad);
        assert!(find(&r, "Firewall").detail.contains("Public"));
        assert_eq!(find(&r, "Disk encryption").status, Status::Warning);
        assert_eq!(find(&r, "Windows updates").status, Status::Bad);
        assert_eq!(find(&r, "Pending restart").status, Status::Warning);
        assert_eq!(find(&r, "Windows activation").status, Status::Warning);
        assert_eq!(find(&r, "TPM chip").status, Status::Warning);
    }

    #[test]
    fn third_party_antivirus_is_fine_and_missing_data_is_unknown() {
        let j = r#"{"Defender":{"Enabled":false,"Realtime":false,"SigAge":0},"AvProducts":["ESET Endpoint"],"Firewall":[],
          "BitLocker":null,"LastHotfixDays":null,"RebootPending":false,"Activation":null,"SecureBoot":null,"Tpm":null}"#;
        let r = evaluate(j).unwrap();
        assert_eq!(find(&r, "Antivirus").status, Status::Good);
        assert_eq!(find(&r, "Firewall").status, Status::Unknown);
        assert_eq!(find(&r, "Disk encryption").status, Status::Unknown);
        assert_eq!(find(&r, "Windows updates").status, Status::Unknown);
        assert_eq!(find(&r, "Secure Boot").status, Status::Unknown);
    }
}
