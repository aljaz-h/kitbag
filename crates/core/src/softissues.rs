//! Software problems that cause installs, updates and uninstalls to fail: pending restarts,
//! broken uninstall entries, a disabled installer service and piled-up Java runtimes.

use crate::diag::{Finding, ToolReport};
use crate::disk::Progress;
use crate::platform::{json_items, jstr};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct App {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub has_uninstall: bool,
    /// The uninstaller file named in the entry no longer exists.
    pub uninstall_missing: bool,
    /// The program folder named in the entry no longer exists.
    pub location_missing: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub apps: Vec<App>,
    pub pending: Vec<String>,
    pub installer_service_start: String,
}

pub fn parse(json: &str) -> Result<Facts, String> {
    let t = json.trim().trim_start_matches('\u{feff}');
    if t.is_empty() {
        return Ok(Facts::default());
    }
    let v: Value = serde_json::from_str(t).map_err(|e| format!("could not read the result: {e}"))?;
    let items = |k: &str| json_items(&v.get(k).map(|x| x.to_string()).unwrap_or_default()).unwrap_or_default();
    let flag = |o: &Value, k: &str| o.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
    Ok(Facts {
        apps: items("Apps").iter().map(|a| App { name: jstr(a, "Name"), version: jstr(a, "Version"), publisher: jstr(a, "Publisher"), has_uninstall: flag(a, "HasUninstall"), uninstall_missing: flag(a, "UninstallMissing"), location_missing: flag(a, "LocationMissing") }).filter(|a| !a.name.is_empty()).collect(),
        pending: items("Pending").iter().filter_map(|p| p.as_str().map(str::to_string)).collect(),
        installer_service_start: jstr(&v, "MsiStart"),
    })
}

fn list(names: &[&str], max: usize) -> String {
    let mut s: Vec<String> = names.iter().take(max).map(|n| n.to_string()).collect();
    if names.len() > max {
        s.push(format!("and {} more", names.len() - max));
    }
    s.join(", ")
}

fn is_java(a: &App) -> bool {
    let n = a.name.to_lowercase();
    (n.starts_with("java") && !n.starts_with("javascript")) || n.contains("jdk") || n.contains("jre") || n.starts_with("adoptium") || n.starts_with("openjdk") || n.starts_with("eclipse temurin")
}

pub fn judge(f: &Facts) -> Vec<Finding> {
    let mut v = Vec::new();

    if !f.pending.is_empty() {
        v.push(Finding::warn("A restart is waiting", format!("Pending because of: {}.", f.pending.join(", "))).advice("Restart before installing or uninstalling anything; installers often fail or hang until this is done.").page("Support"));
    } else {
        v.push(Finding::ok("Restart", "Nothing is waiting for a restart."));
    }

    if f.installer_service_start.eq_ignore_ascii_case("Disabled") {
        v.push(Finding::bad("Windows Installer service is disabled", "No .msi installer can run while it is disabled.").advice("Set the Windows Installer service to Manual in Services."));
    }

    let broken: Vec<&str> = f.apps.iter().filter(|a| a.uninstall_missing).map(|a| a.name.as_str()).collect();
    if !broken.is_empty() {
        v.push(
            Finding::warn("Programs that cannot be uninstalled", format!("{} program(s) point to an uninstaller that no longer exists: {}.", broken.len(), list(&broken, 8)))
                .advice("The program was partly deleted. Reinstall it over the top and then uninstall it properly, or use Microsoft's \"Program Install and Uninstall troubleshooter\" to remove the leftover entry.")
                .page("SysSoftware")
                .guide("uninstall-fails"),
        );
    }
    let leftovers: Vec<&str> = f.apps.iter().filter(|a| a.location_missing && !a.uninstall_missing).map(|a| a.name.as_str()).collect();
    if !leftovers.is_empty() {
        v.push(Finding::info("Leftover entries", format!("{} program(s) are listed but their folder is gone: {}.", leftovers.len(), list(&leftovers, 8))).advice("Harmless clutter. Remove them from Settings > Apps if you want a clean list."));
    }

    let java: Vec<&str> = f.apps.iter().filter(|a| is_java(a)).map(|a| a.name.as_str()).collect();
    if java.len() >= 2 {
        v.push(Finding::warn("Several Java runtimes are installed", format!("{} entries: {}.", java.len(), list(&java, 6))).advice("Old Java versions are a security risk. Keep only the version your software needs and remove the rest."));
    }

    let no_uninstall = f.apps.iter().filter(|a| !a.has_uninstall).count();
    if no_uninstall > 0 {
        v.push(Finding::info("Programs with no uninstall option", format!("{no_uninstall} listed program(s) cannot be removed from Settings (this is normal for some drivers and bundled components).")));
    }
    v.push(Finding::info("Installed programs", format!("{} listed.", f.apps.len())));
    v
}

const SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
$keys='HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*','HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
$apps=@(Get-ItemProperty $keys|Where-Object{$_.DisplayName -and -not $_.SystemComponent -and -not $_.ParentKeyName}|ForEach-Object{
$u=[string]$_.UninstallString;$exe=''
if($u -match '^\s*"([^"]+)"'){$exe=$Matches[1]}elseif($u -match '^\s*(\S+\.exe)'){$exe=$Matches[1]}
$miss=$false;if($exe -and $exe -notlike '*msiexec*' -and -not (Test-Path -LiteralPath $exe)){$miss=$true}
$loc=[string]$_.InstallLocation;$lm=$false;if($loc -and $loc.Length -gt 3 -and -not (Test-Path -LiteralPath $loc)){$lm=$true}
[pscustomobject]@{Name=[string]$_.DisplayName;Version=[string]$_.DisplayVersion;Publisher=[string]$_.Publisher;HasUninstall=[bool]($u -or $_.ModifyPath);UninstallMissing=$miss;LocationMissing=$lm}})
$p=@()
if(Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending'){$p+='Windows servicing'}
if(Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired'){$p+='Windows Update'}
if(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -Name PendingFileRenameOperations){$p+='file replacements waiting'}
$msi=[string](Get-Service msiserver).StartType
[pscustomobject]@{Apps=@($apps);Pending=@($p);MsiStart=$msi}|ConvertTo-Json -Compress -Depth 4"#;

pub fn report(_p: &Progress) -> Result<ToolReport, String> {
    if !cfg!(windows) {
        return crate::diag::windows_only();
    }
    let f = parse(&crate::diag::ps_timeout(SCRIPT, 60)?)?;
    let mut r = ToolReport::new("Software problems");
    r.findings = judge(&f);
    r.notes.push("Reads the same install list Windows uses. Visual C++ and .NET runtimes appear many times by design and are not a problem.".into());
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Severity;

    fn app(name: &str) -> App {
        App { name: name.into(), has_uninstall: true, ..Default::default() }
    }

    #[test]
    fn broken_uninstallers_and_pending_restart() {
        let mut broken = app("Old CAD");
        broken.uninstall_missing = true;
        let mut gone = app("Leftover Tool");
        gone.location_missing = true;
        let f = Facts { apps: vec![broken, gone, app("Fine")], pending: vec!["Windows Update".into()], installer_service_start: "Manual".into() };
        let v = judge(&f);
        assert!(v.iter().any(|x| x.title == "A restart is waiting" && x.detail.contains("Windows Update")));
        assert!(v.iter().any(|x| x.title == "Programs that cannot be uninstalled" && x.detail.contains("Old CAD")));
        assert!(v.iter().any(|x| x.title == "Leftover entries" && x.detail.contains("Leftover Tool")));
        assert!(!v.iter().any(|x| x.severity == Severity::Bad));
    }

    #[test]
    fn java_pile_up_and_disabled_installer() {
        let f = Facts { apps: vec![app("Java 8 Update 201"), app("Java(TM) SE Development Kit 11"), app("JavaScript Helper")], installer_service_start: "Disabled".into(), ..Default::default() };
        let v = judge(&f);
        let j = v.iter().find(|x| x.title.starts_with("Several Java")).unwrap();
        assert!(j.detail.starts_with("2 entries"), "{}", j.detail);
        assert!(v.iter().any(|x| x.title == "Windows Installer service is disabled" && x.severity == Severity::Bad));
    }

    #[test]
    fn single_java_is_fine() {
        let v = judge(&Facts { apps: vec![app("Java 8 Update 201")], ..Default::default() });
        assert!(!v.iter().any(|x| x.title.starts_with("Several Java")));
    }

    #[test]
    fn parses_script_output() {
        let j = r#"{"Apps":[{"Name":"A","Version":"1","Publisher":"P","HasUninstall":true,"UninstallMissing":true,"LocationMissing":false}],"Pending":"Windows servicing","MsiStart":"Manual"}"#;
        let f = parse(j).unwrap();
        assert_eq!(f.apps.len(), 1);
        assert!(f.apps[0].uninstall_missing);
        assert_eq!(f.pending, vec!["Windows servicing"]);
        assert_eq!(parse("").unwrap(), Facts::default());
        assert!(parse("x").is_err());
    }
}
