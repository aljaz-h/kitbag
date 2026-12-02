//! Installed programs, and which of them have updates available (via winget; read only).

use crate::platform::{json_items, jstr, powershell, run_capture};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Program {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub installed: String,
    pub size_mb: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Update {
    pub name: String,
    pub id: String,
    pub current: String,
    pub available: String,
    pub source: String,
}

const SCRIPT: &str = r#"$p='HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*','HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
@(Get-ItemProperty $p -ErrorAction SilentlyContinue|Where-Object{$_.DisplayName -and -not $_.SystemComponent -and -not $_.ParentKeyName}|ForEach-Object{[pscustomobject]@{Name=[string]$_.DisplayName;Version=[string]$_.DisplayVersion;Publisher=[string]$_.Publisher;Installed=[string]$_.InstallDate;SizeKb=$_.EstimatedSize}})|ConvertTo-Json -Compress"#;

fn pretty_date(d: &str) -> String {
    if d.len() == 8 && d.chars().all(|c| c.is_ascii_digit()) {
        format!("{}-{}-{}", &d[0..4], &d[4..6], &d[6..8])
    } else {
        d.to_string()
    }
}

pub fn parse_programs(json: &str) -> Result<Vec<Program>, String> {
    let mut v: Vec<Program> = json_items(json)?
        .iter()
        .map(|p| Program {
            name: jstr(p, "Name").trim().to_string(),
            version: jstr(p, "Version"),
            publisher: jstr(p, "Publisher"),
            installed: pretty_date(&jstr(p, "Installed")),
            size_mb: p.get("SizeKb").and_then(|s| s.as_u64()).map(|kb| kb / 1024).filter(|m| *m > 0),
        })
        .filter(|p| !p.name.is_empty())
        .collect();
    v.sort_by_key(|p| (p.name.to_lowercase(), p.version.clone()));
    v.dedup_by(|a, b| a.name == b.name && a.version == b.version);
    Ok(v)
}

pub fn installed() -> Result<Vec<Program>, String> {
    parse_programs(&powershell(SCRIPT)?)
}

/// Parse the table printed by `winget upgrade`. Columns are located from the header line,
/// and progress-spinner noise (carriage-return updates) is discarded.
pub fn parse_winget_upgrades(text: &str) -> Vec<Update> {
    let lines: Vec<String> = text
        .split('\n')
        .map(|l| l.rsplit('\r').find(|s| !s.trim().is_empty()).unwrap_or("").trim_end().to_string())
        .collect();
    let Some(h) = lines.iter().position(|l| l.starts_with("Name") && l.contains("Id") && l.contains("Version") && l.contains("Available")) else {
        return vec![];
    };
    let header: Vec<char> = lines[h].chars().collect();
    let col = |name: &str| -> Option<usize> {
        let s: String = header.iter().collect();
        s.find(name).map(|byte| s[..byte].chars().count())
    };
    let (Some(c_id), Some(c_ver), Some(c_av)) = (col("Id"), col("Version"), col("Available")) else { return vec![] };
    let c_src = col("Source");
    let cut = |chars: &[char], from: usize, to: usize| -> String {
        chars.iter().skip(from).take(to.saturating_sub(from)).collect::<String>().trim().to_string()
    };
    let mut out = Vec::new();
    for l in lines.iter().skip(h + 1) {
        let t = l.trim();
        if t.is_empty() || t.chars().all(|c| c == '-') {
            continue;
        }
        if t.contains("upgrades available") || t.contains("upgrade available") || t.starts_with("The following packages") {
            break;
        }
        let chars: Vec<char> = l.chars().collect();
        let end = c_src.unwrap_or(chars.len().max(c_av + 1));
        let u = Update {
            name: cut(&chars, 0, c_id),
            id: cut(&chars, c_id, c_ver),
            current: cut(&chars, c_ver, c_av),
            available: cut(&chars, c_av, end.max(c_av)),
            source: c_src.map(|s| cut(&chars, s, chars.len().max(s))).unwrap_or_default(),
        };
        if !u.name.is_empty() && !u.id.is_empty() {
            out.push(u);
        }
    }
    out
}

pub fn updates() -> Result<Vec<Update>, String> {
    #[cfg(windows)]
    {
        let out = run_capture("winget", &["upgrade", "--include-unknown", "--accept-source-agreements", "--disable-interactivity"])
            .map_err(|_| "winget was not found. It comes with \"App Installer\" on Windows 10 (1809+) and Windows 11.".to_string())?;
        Ok(parse_winget_upgrades(&out))
    }
    #[cfg(not(windows))]
    {
        let _ = run_capture;
        Err("Update checks use winget and are only available on Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_dedupe_and_format() {
        let j = r#"[{"Name":"7-Zip","Version":"23.01","Publisher":"Igor Pavlov","Installed":"20240105","SizeKb":5120},
                    {"Name":"7-Zip","Version":"23.01","Publisher":"Igor Pavlov","Installed":"20240105","SizeKb":5120},
                    {"Name":"Zoom","Version":"6","Publisher":"Zoom","Installed":"","SizeKb":null}]"#;
        let v = parse_programs(j).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].installed, "2024-01-05");
        assert_eq!(v[0].size_mb, Some(5));
        assert_eq!(v[1].size_mb, None);
    }

    const WINGET: &str = "\r   - \r   \\ \rName                      Id                     Version   Available Source\n----------------------------------------------------------------------\nGoogle Chrome             Google.Chrome          120.0.1   121.0.2   winget\nVisual Studio Code        Microsoft.VisualStudioCode 1.84  1.85.1    winget\n2 upgrades available.\n";

    #[test]
    fn parses_winget_table() {
        let u = parse_winget_upgrades(WINGET);
        assert_eq!(u.len(), 2, "{u:?}");
        assert_eq!(u[0].name, "Google Chrome");
        assert_eq!(u[0].id, "Google.Chrome");
        assert_eq!(u[0].current, "120.0.1");
        assert_eq!(u[0].available, "121.0.2");
        assert_eq!(u[0].source, "winget");
    }

    #[test]
    fn no_table_means_no_updates() {
        assert!(parse_winget_upgrades("No installed package found matching input criteria.").is_empty());
    }
}
