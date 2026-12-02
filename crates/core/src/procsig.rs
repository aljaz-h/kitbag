//! Running program check: looks at the digital signature and location of every running
//! program and points out the ones that deserve a second look.
//!
//! This is a sanity check, not an antivirus. It does not know what is malware: it finds
//! programs that were modified after signing, programs pretending to be Windows files, and
//! unsigned programs running from folders where malware usually hides. Many harmless
//! programs are unsigned, so those are reported as "check", not as problems.

use crate::diag::{Finding, Table, ToolReport};
use crate::disk::Progress;
use crate::platform::{json_items, jstr};

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub name: String,
    pub path: String,
    /// Valid, NotSigned, HashMismatch, NotTrusted, UnknownError ...
    pub status: String,
    pub signer: String,
}

pub fn parse(json: &str) -> Result<Vec<Item>, String> {
    let t = json.trim().trim_start_matches('\u{feff}');
    if t.is_empty() {
        return Ok(vec![]);
    }
    let v: serde_json::Value = serde_json::from_str(t).map_err(|e| format!("could not read the result: {e}"))?;
    let items = json_items(&v.get("Items").map(|x| x.to_string()).unwrap_or_default())?;
    Ok(items.iter().map(|i| Item { name: jstr(i, "Name"), path: jstr(i, "Path"), status: jstr(i, "Status"), signer: jstr(i, "Signer") }).filter(|i| !i.path.is_empty()).collect())
}

/// Windows programs that malware likes to imitate.
const SYSTEM_NAMES: &[&str] = &["svchost", "lsass", "csrss", "winlogon", "services", "smss", "wininit", "spoolsv", "taskhostw", "dllhost", "conhost", "runtimebroker", "searchindexer", "fontdrvhost", "dwm", "audiodg", "sihost", "ctfmon"];

const RISKY_FOLDERS: &[&str] = &["\\appdata\\local\\temp\\", "\\temp\\", "\\users\\public\\", "\\downloads\\", "\\$recycle.bin\\", "\\programdata\\", "\\appdata\\roaming\\"];

fn norm(p: &str) -> String {
    p.replace('/', "\\").to_lowercase()
}

fn in_windows_dir(path: &str, windir: &str) -> bool {
    let w = norm(windir);
    !w.is_empty() && norm(path).starts_with(&format!("{}\\", w.trim_end_matches('\\')))
}

pub fn judge(items: &[Item], windir: &str) -> Vec<Finding> {
    let mut v = Vec::new();
    let mut impostors = vec![];
    let mut tampered = vec![];
    let mut untrusted = vec![];
    let mut risky_unsigned = vec![];
    let mut other_unsigned = 0;

    for i in items {
        let np = norm(&i.path);
        let stem = norm(&i.name).trim_end_matches(".exe").to_string();
        let in_win = in_windows_dir(&i.path, windir);
        let status = i.status.to_lowercase();

        if SYSTEM_NAMES.contains(&stem.as_str()) && !in_win {
            impostors.push(format!("{} ({})", i.name, i.path));
            continue;
        }
        match status.as_str() {
            "hashmismatch" => tampered.push(format!("{} ({})", i.name, i.path)),
            "nottrusted" | "unknownerror" | "incompatible" if !in_win => untrusted.push(format!("{} ({})", i.name, i.path)),
            "notsigned" if !in_win => {
                if RISKY_FOLDERS.iter().any(|f| np.contains(f)) {
                    risky_unsigned.push(format!("{} ({})", i.name, i.path));
                } else {
                    other_unsigned += 1;
                }
            }
            _ => {}
        }
    }

    let fmt = |l: &[String]| {
        let mut s = l.iter().take(5).cloned().collect::<Vec<_>>().join("; ");
        if l.len() > 5 {
            s.push_str(&format!("; and {} more", l.len() - 5));
        }
        s
    };
    if !impostors.is_empty() {
        v.push(Finding::bad("Programs pretending to be part of Windows", format!("These have the name of a Windows program but run from the wrong place: {}.", fmt(&impostors))).advice("This is a classic malware trick. Do not delete anything yet: scan the PC with an antivirus or Microsoft Defender Offline, and check the file's properties.").page("SysSecurity").guide("malware"));
    }
    if !tampered.is_empty() {
        v.push(Finding::bad("Programs changed after they were signed", format!("{}.", fmt(&tampered))).advice("The file no longer matches its signature: it was modified, damaged, or infected. Reinstall the program from its maker, and scan the PC.").page("SysSecurity").guide("malware"));
    }
    if !untrusted.is_empty() {
        v.push(Finding::warn("Programs with a signature Windows does not trust", format!("{}.", fmt(&untrusted))).advice("The certificate is expired, revoked or unknown. Check that the program is one you installed; update it if so.").guide("malware"));
    }
    if !risky_unsigned.is_empty() {
        v.push(Finding::warn("Unsigned programs running from user folders", format!("{}.", fmt(&risky_unsigned))).advice("Plenty of small tools are unsigned, so this is not proof of anything. If you do not know a program, look up its name, and scan the PC.").guide("malware"));
    }
    if other_unsigned > 0 {
        v.push(Finding::info("Other unsigned programs", format!("{other_unsigned} unsigned program(s) run from normal install folders. Common for small or older software.")));
    }
    if !items.is_empty()
        && items
            .iter()
            .all(|i| i.status.is_empty() || i.status.eq_ignore_ascii_case("unreadable"))
    {
        let why = items.iter().map(|i| i.signer.trim()).find(|t| !t.is_empty()).map(|t| format!(" Windows said: {t}")).unwrap_or_default();
        return vec![Finding::unknown("Program signatures", format!("Windows did not return signature information for any program, so nothing could be judged. The signature check may be blocked on this PC.{why}"))];
    }
    if v.iter().all(|f| f.severity > crate::diag::Severity::Warn) {
        v.insert(0, Finding::ok("Running programs", format!("{} program(s) checked: nothing suspicious in their signatures or locations.", items.len())));
    }
    v
}

const SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
$m=[Environment]::GetEnvironmentVariable('PSModulePath','Machine'); if($m){$env:PSModulePath=$m}
Import-Module Microsoft.PowerShell.Security
$paths=@(Get-Process|Where-Object{$_.Path}|Group-Object Path|Select-Object -First 150|ForEach-Object{[pscustomobject]@{Name=$_.Group[0].ProcessName;Path=$_.Name}})
$items=@($paths|ForEach-Object{$s=Get-AuthenticodeSignature -LiteralPath $_.Path -ErrorVariable ev;[pscustomobject]@{Name=$_.Name;Path=$_.Path;Status=$(if($s){[string]$s.Status}else{'Unreadable'});Signer=$(if($s){[string]$s.SignerCertificate.Subject}else{[string]($ev|Select-Object -First 1)})}})
[pscustomobject]@{Items=@($items)}|ConvertTo-Json -Compress -Depth 4"#;

pub fn report(_p: &Progress) -> Result<ToolReport, String> {
    if !cfg!(windows) {
        return crate::diag::windows_only();
    }
    let items = parse(&crate::diag::ps_timeout(SCRIPT, 150)?)?;
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let mut r = ToolReport::new("Running program check");
    r.findings = judge(&items, &windir);
    let mut t = Table::new("Programs outside the Windows folder", &["Program", "Signature", "Signed by", "Location"]);
    t.rows = items
        .iter()
        .filter(|i| !in_windows_dir(&i.path, &windir))
        .map(|i| vec![i.name.clone(), i.status.clone(), i.signer.split(',').find(|p| p.trim_start().starts_with("CN=")).map(|p| p.trim().trim_start_matches("CN=").to_string()).unwrap_or_default(), i.path.clone()])
        .collect();
    t.rows.sort_by(|a, b| a[1].cmp(&b[1]));
    r.tables.push(t);
    r.notes.push("This checks signatures and locations only. It is not an antivirus and cannot tell you a program is safe; use it to decide what to look at more closely.".into());
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Severity;

    fn item(name: &str, path: &str, status: &str) -> Item {
        Item { name: name.into(), path: path.into(), status: status.into(), signer: String::new() }
    }

    const WIN: &str = "C:\\Windows";

    #[test]
    fn clean_machine() {
        let v = judge(&[item("explorer", "C:\\Windows\\explorer.exe", "Valid"), item("chrome", "C:\\Program Files\\Google\\Chrome\\chrome.exe", "Valid")], WIN);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].severity, Severity::Ok);
    }

    #[test]
    fn catches_an_impostor_but_not_the_real_one() {
        let v = judge(&[item("svchost", "C:\\Windows\\System32\\svchost.exe", "Valid"), item("svchost", "C:\\Users\\bob\\AppData\\Roaming\\svchost.exe", "NotSigned")], WIN);
        let bad: Vec<_> = v.iter().filter(|f| f.severity == Severity::Bad).collect();
        assert_eq!(bad.len(), 1);
        assert!(bad[0].detail.contains("AppData"));
        assert!(!bad[0].detail.contains("System32"));
    }

    #[test]
    fn tampering_is_a_problem_unsigned_in_user_folders_is_a_check() {
        let v = judge(
            &[
                item("tool", "C:\\Program Files\\Tool\\tool.exe", "HashMismatch"),
                item("dropper", "C:\\Users\\bob\\Downloads\\dropper.exe", "NotSigned"),
                item("small", "C:\\Program Files\\Small\\small.exe", "NotSigned"),
            ],
            WIN,
        );
        assert!(v.iter().any(|f| f.severity == Severity::Bad && f.title.contains("changed after")));
        assert!(v.iter().any(|f| f.severity == Severity::Warn && f.detail.contains("dropper.exe")));
        assert!(v.iter().any(|f| f.severity == Severity::Info && f.detail.starts_with("1 unsigned")));
        assert!(!v.iter().any(|f| f.severity == Severity::Ok));
    }

    #[test]
    fn unsigned_files_inside_windows_are_not_flagged() {
        // Catalog-signed system files can look unsigned to a simple check.
        let v = judge(&[item("somedriverhost", "C:\\Windows\\System32\\x.exe", "NotSigned")], WIN);
        assert!(v.iter().all(|f| f.severity == Severity::Ok));
    }

    #[test]
    fn parses_and_tolerates_empty() {
        let items = parse(r#"{"Items":{"Name":"a","Path":"C:\\a.exe","Status":"Valid","Signer":"CN=Acme"}}"#).unwrap();
        assert_eq!(items.len(), 1);
        assert!(parse("").unwrap().is_empty());
        assert!(parse("junk").is_err());
        assert!(parse(r#"{"Items":[]}"#).unwrap().is_empty());
    }
}
