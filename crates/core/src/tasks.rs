//! Scheduled tasks: what runs by itself, when it last ran and whether it worked. Tasks outside
//! `\Microsoft\` are shown by default because that is where leftovers and unwanted entries live.

use crate::platform::{json_items, jstr, powershell};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct TaskInfo {
    pub name: String,
    pub path: String,
    pub state: String,
    pub author: String,
    pub run_as: String,
    pub action: String,
    pub triggers: String,
    pub last_run: String,
    pub last_result: Option<u32>,
    pub last_result_text: String,
    pub next_run: String,
    pub microsoft: bool,
    /// The last run failed (and the task is not disabled).
    pub problem: bool,
    /// The action looks like something to double-check (encoded commands, Temp folders...).
    pub suspicious: bool,
}

fn script(include_microsoft: bool) -> String {
    let filter = if include_microsoft { "$true" } else { "($_.TaskPath -notlike '\\Microsoft\\*')" };
    format!(
        r#"$ErrorActionPreference='SilentlyContinue'
function F($d){{ if($d -and $d.Year -gt 2000){{ $d.ToString('yyyy-MM-dd HH:mm') }} else {{ '' }} }}
@(Get-ScheduledTask | Where-Object {{ {filter} }} | ForEach-Object {{
 $i=Get-ScheduledTaskInfo -TaskName $_.TaskName -TaskPath $_.TaskPath
 [pscustomobject]@{{
  Name=$_.TaskName; Path=$_.TaskPath; State=[string]$_.State; Author=[string]$_.Principal.UserId; Desc=[string]$_.Author
  Action=((@($_.Actions) | ForEach-Object {{ ("$($_.Execute) $($_.Arguments)").Trim() }}) -join ' ; ')
  Triggers=((@($_.Triggers) | ForEach-Object {{ ($_.CimClass.CimClassName -replace '^MSFT_Task','' -replace 'Trigger$','') }}) -join ', ')
  LastRun=(F $i.LastRunTime); NextRun=(F $i.NextRunTime); LastResult=$(if($i){{[int64]$i.LastTaskResult}}else{{$null}})
 }}
}}) | ConvertTo-Json -Compress"#
    )
}

/// Plain-language meaning of a task result code, and whether it counts as a failure.
pub fn explain_result(code: u32) -> (String, bool) {
    let (text, bad) = match code {
        0 => ("Succeeded", false),
        0x41300 => ("Ready to run", false),
        0x41301 => ("Running now", false),
        0x41302 => ("Disabled", false),
        0x41303 => ("Has not run yet", false),
        0x41304 => ("No more runs scheduled", false),
        0x41305 => ("No valid triggers", true),
        0x41306 => ("Stopped by a user", false),
        0x41307 => ("Stopped: no run time left", false),
        0x4130B => ("Run was missed", true),
        0x8004131F => ("Already running, new start skipped", false),
        0x80070002 => ("Program file not found", true),
        0x80070003 => ("Path not found", true),
        0x8007010B => ("Start-in folder is invalid", true),
        0x800710E0 => ("The request was refused by the system", true),
        0x80070005 => ("Access denied", true),
        0xC000013A => ("Closed with Ctrl+C", false),
        0x1 => ("The program reported an error (code 1)", true),
        0x2 => ("The program was not found (code 2)", true),
        0xFFFFFFFF => ("The program crashed or was stopped", true),
        _ => return (format!("Error 0x{code:X}"), true),
    };
    (text.to_string(), bad)
}

/// Things that are legitimate sometimes but worth a second look in a scheduled task.
pub fn looks_suspicious(action: &str) -> bool {
    let a = action.to_lowercase();
    const MARKERS: &[&str] = &[
        "-enc ", "-encodedcommand", "frombase64string", "downloadstring", "downloadfile", "invoke-expression", " iex ", "mshta", "bitsadmin",
        "\\appdata\\local\\temp\\", "\\windows\\temp\\", "\\users\\public\\", "-windowstyle hidden", "-w hidden", "regsvr32 /s /u /i:http",
    ];
    MARKERS.iter().any(|m| a.contains(m))
}

pub fn parse_tasks(json: &str) -> Result<Vec<TaskInfo>, String> {
    let mut out = Vec::new();
    for v in json_items(json)? {
        let name = jstr(&v, "Name");
        if name.is_empty() {
            continue;
        }
        let path = jstr(&v, "Path");
        let state = jstr(&v, "State");
        let last_result = v.get("LastResult").and_then(Value::as_i64).map(|n| n as u32);
        let never_run = jstr(&v, "LastRun").is_empty();
        let (last_result_text, failed) = match last_result {
            Some(c) => explain_result(c),
            None => ("Unknown".to_string(), false),
        };
        let microsoft = path.to_lowercase().starts_with("\\microsoft\\");
        let action = jstr(&v, "Action");
        out.push(TaskInfo {
            suspicious: !microsoft && looks_suspicious(&action),
            problem: failed && state != "Disabled" && !never_run,
            name,
            path,
            state,
            author: jstr(&v, "Desc"),
            run_as: jstr(&v, "Author"),
            action,
            triggers: jstr(&v, "Triggers"),
            last_run: jstr(&v, "LastRun"),
            last_result,
            last_result_text,
            next_run: jstr(&v, "NextRun"),
            microsoft,
        });
    }
    out.sort_by(|a, b| (b.suspicious, b.problem).cmp(&(a.suspicious, a.problem)).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

pub fn list(include_microsoft: bool) -> Result<Vec<TaskInfo>, String> {
    parse_tasks(&powershell(&script(include_microsoft))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
 {"Name":"GoogleUpdateTaskMachineCore","Path":"\\","State":"Ready","Author":"SYSTEM","Desc":"Google LLC","Action":"\"C:\\Program Files (x86)\\Google\\Update\\GoogleUpdate.exe\" /c","Triggers":"Logon, Time","LastRun":"2026-11-30 09:00","NextRun":"2026-12-01 09:00","LastResult":0},
 {"Name":"Backup","Path":"\\Acme\\","State":"Ready","Author":"bob","Desc":"","Action":"D:\\scripts\\backup.cmd","Triggers":"Daily","LastRun":"2026-11-30 02:00","NextRun":"","LastResult":2147942402},
 {"Name":"Updater","Path":"\\","State":"Ready","Author":"bob","Desc":"","Action":"powershell.exe -WindowStyle Hidden -enc SQBFAFgA","Triggers":"Logon","LastRun":"","NextRun":"","LastResult":267011},
 {"Name":"Old","Path":"\\","State":"Disabled","Author":"x","Desc":"","Action":"C:\\old.exe","Triggers":"","LastRun":"2020-01-01 00:00","NextRun":"","LastResult":1},
 {"Name":"MsTask","Path":"\\Microsoft\\Windows\\X\\","State":"Ready","Author":"SYSTEM","Desc":"","Action":"powershell -enc AAA","Triggers":"","LastRun":"2026-11-30 00:00","NextRun":"","LastResult":0}
]"#;

    #[test]
    fn parses_and_flags() {
        let t = parse_tasks(SAMPLE).unwrap();
        assert_eq!(t.len(), 5);
        let by = |n: &str| t.iter().find(|x| x.name == n).unwrap();
        assert!(by("Backup").problem);
        assert_eq!(by("Backup").last_result_text, "Program file not found");
        assert!(by("Updater").suspicious);
        assert!(!by("Updater").problem, "a task that never ran is not a failure");
        assert!(!by("Old").problem, "disabled tasks are not problems");
        assert!(!by("MsTask").suspicious, "Microsoft's own tasks are not flagged");
        assert!(!by("GoogleUpdateTaskMachineCore").problem);
    }

    #[test]
    fn suspicious_sorted_first() {
        let t = parse_tasks(SAMPLE).unwrap();
        assert_eq!(t[0].name, "Updater");
        assert_eq!(t[1].name, "Backup");
    }

    #[test]
    fn result_codes() {
        assert_eq!(explain_result(0), ("Succeeded".to_string(), false));
        assert!(explain_result(0x41303).0.contains("not run"));
        assert!(explain_result(0xDEADBEEF).1);
        assert!(explain_result(0xDEADBEEF).0.starts_with("Error 0x"));
    }

    #[test]
    fn empty_and_single_object() {
        assert!(parse_tasks("").unwrap().is_empty());
        let one = r#"{"Name":"A","Path":"\\","State":"Ready","LastResult":null}"#;
        assert_eq!(parse_tasks(one).unwrap().len(), 1);
    }

    #[test]
    fn script_filters_microsoft_by_default() {
        assert!(script(false).contains("notlike"));
        assert!(!script(true).contains("notlike"));
    }
}
