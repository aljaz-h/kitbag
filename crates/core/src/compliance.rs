//! Compliance: measure a set of security facts about this PC, then judge them against a
//! baseline (a JSON list of rules). Read only.
//!
//! Every rule ends in one of four results, and the difference matters:
//!
//! * **Pass** / **Fail** - the fact was measured and the rule did (not) hold.
//! * **Unknown** - the fact could not be measured (needs administrator rights, a cmdlet is
//!   missing, PowerShell is locked down, a timeout). Never reported as a failure.
//! * **Not applicable** - the rule does not make sense here (for example a domain check on a
//!   PC that is not in a domain).
//!
//! Exit codes for scripts: 0 = nothing failed or unknown, 1 = at least one failure,
//! 2 = nothing failed but something could not be checked.
//!
//! Collectors avoid parsing translated command output: they use SIDs, CIM, the registry and
//! event IDs, so results do not depend on the Windows display language.

use crate::healthreport::with_timeout;
use crate::platform::{powershell, program_data_dir};
use crate::timefmt;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::path::Path;

pub const DEFAULT_BASELINE: &str = include_str!("../baseline/kitbag-standard.json");

// ---------------------------------------------------------------- facts

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Num(f64),
    Text(String),
    List(Vec<String>),
}

impl Value {
    pub fn show(&self) -> String {
        match self {
            Value::Bool(true) => "yes".into(),
            Value::Bool(false) => "no".into(),
            Value::Num(n) if n.fract() == 0.0 => format!("{}", *n as i64),
            Value::Num(n) => format!("{n:.1}"),
            Value::Text(t) if t.is_empty() => "(none)".into(),
            Value::Text(t) => t.clone(),
            Value::List(l) if l.is_empty() => "(none)".into(),
            Value::List(l) => l.join(", "),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", content = "value", rename_all = "lowercase")]
pub enum FactState {
    Known(Value),
    Unknown(String),
    #[serde(rename = "not_applicable")]
    NotApplicable(String),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fact {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub state: FactState,
}

impl Fact {
    pub fn shown(&self) -> String {
        match &self.state {
            FactState::Known(v) => v.show(),
            FactState::Unknown(r) => format!("unknown: {r}"),
            FactState::NotApplicable(r) => format!("n/a: {r}"),
        }
    }
}

/// (id, label, group). The group decides which collector script measures it.
pub const FACTS: &[(&str, &str, usize)] = &[
    ("bitlocker_system_drive", "System drive encrypted (BitLocker)", 0),
    ("tpm_ready", "TPM present and ready", 0),
    ("secure_boot", "Secure Boot on", 0),
    ("firewall_all_profiles", "Firewall on for all profiles", 1),
    ("av_active", "Antivirus active", 1),
    ("defender_signature_age_days", "Defender signature age (days)", 1),
    ("uac_enabled", "User Account Control on", 1),
    ("smb1_enabled", "SMBv1 enabled", 1),
    ("rdp_enabled", "Remote Desktop enabled", 1),
    ("rdp_nla_ok", "Remote Desktop requires NLA (or is off)", 1),
    ("guest_enabled", "Guest account enabled", 1),
    ("latest_update_age_days", "Days since last Windows update", 2),
    ("local_admins", "Local administrators", 3),
    ("expiring_certs", "Certificates expired or expiring within 30 days", 4),
    ("domain_joined", "Joined to a domain", 5),
    ("domain_name", "Domain", 5),
    ("entra_joined", "Joined to Entra ID", 5),
    ("device_managed", "Joined to a domain or Entra ID", 5),
    ("secure_channel_ok", "Domain secure channel healthy", 5),
    ("time_service_running", "Windows Time service running", 5),
    ("time_source", "Time source", 5),
    ("last_gpo_activity_age_days", "Days since Group Policy activity", 5),
    ("netlogon_failures_7d", "Domain controller connection failures (7 days)", 5),
];

#[cfg(test)]
fn label_of(id: &str) -> &'static str {
    FACTS.iter().find(|f| f.0 == id).map(|f| f.1).unwrap_or("")
}

/// Wraps a collector body. The body sets `$o.<fact>`, `$u.<fact>` (unknown, with a reason)
/// or `$na.<fact>` (not applicable, with a reason).
fn wrap(body: &str) -> String {
    format!(
        "$ErrorActionPreference='Stop'\n$o=[ordered]@{{}};$u=[ordered]@{{}};$na=[ordered]@{{}}\n\
         function Why($e){{ ($e.Exception.Message -split \"`n\")[0].Trim() }}\n{body}\n\
         $o['_unknown']=$u;$o['_na']=$na\n$o|ConvertTo-Json -Depth 4 -Compress"
    )
}

const SCRIPT_0: &str = r#"
try {
  $v = Get-CimInstance -Namespace root/cimv2/security/microsoftvolumeencryption -ClassName Win32_EncryptableVolume -Filter "DriveLetter='$env:SystemDrive'"
  if ($null -eq $v) { $u.bitlocker_system_drive = 'no volume information (needs administrator rights?)' } else { $o.bitlocker_system_drive = ([int]$v.ProtectionStatus -eq 1) }
} catch { $u.bitlocker_system_drive = (Why $_) }
try { $t = Get-Tpm; $o.tpm_ready = [bool]($t.TpmPresent -and $t.TpmReady) } catch { $u.tpm_ready = (Why $_) }
try { $k = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State'; $o.secure_boot = ([int]$k.UEFISecureBootEnabled -eq 1) } catch { $u.secure_boot = 'not reported (legacy BIOS or not supported)' }
"#;

const SCRIPT_1: &str = r#"
try { $p = @(Get-NetFirewallProfile); $o.firewall_all_profiles = ($p.Count -gt 0 -and @($p | Where-Object { "$($_.Enabled)" -ne 'True' }).Count -eq 0) } catch { $u.firewall_all_profiles = (Why $_) }
$def = $null; $defOk = $false
try { $def = Get-MpComputerStatus; $defOk = $true } catch { }
$third = $null
try { $third = @(Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct | Where-Object { $s = [Convert]::ToString([int]$_.productState, 16).PadLeft(6, '0'); $s.Substring(2, 2) -in '10', '11' }).Count } catch { }
if ($defOk -and $def.RealTimeProtectionEnabled) { $o.av_active = $true }
elseif ($null -ne $third) { $o.av_active = ($third -gt 0) }
elseif ($defOk) { $o.av_active = $false }
else { $u.av_active = 'neither Defender nor Security Center could be read' }
if ($defOk -and $def.RealTimeProtectionEnabled) { $o.defender_signature_age_days = [int]$def.AntivirusSignatureAge } else { $na.defender_signature_age_days = 'Defender is not the active antivirus' }
try { $o.uac_enabled = ([int](Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System').EnableLUA -eq 1) } catch { $u.uac_enabled = (Why $_) }
try { $o.smb1_enabled = [bool](Get-SmbServerConfiguration).EnableSMB1Protocol } catch { $u.smb1_enabled = (Why $_) }
try {
  $deny = [int](Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server').fDenyTSConnections
  $o.rdp_enabled = ($deny -eq 0)
  $nla = [int](Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp').UserAuthentication
  $o.rdp_nla_ok = (($deny -ne 0) -or ($nla -eq 1))
} catch { $u.rdp_enabled = (Why $_); $u.rdp_nla_ok = (Why $_) }
try { $g = Get-CimInstance Win32_UserAccount -Filter "LocalAccount=True" | Where-Object { $_.SID -like 'S-1-5-21-*-501' } | Select-Object -First 1; if ($g) { $o.guest_enabled = (-not [bool]$g.Disabled) } else { $u.guest_enabled = 'guest account not found' } } catch { $u.guest_enabled = (Why $_) }
"#;

const SCRIPT_2: &str = r#"
try {
  $h = Get-HotFix | Where-Object InstalledOn | Sort-Object InstalledOn -Descending | Select-Object -First 1
  if ($h) { $o.latest_update_age_days = [int]((Get-Date) - $h.InstalledOn).TotalDays } else { $u.latest_update_age_days = 'Windows reports no installed update dates' }
} catch { $u.latest_update_age_days = (Why $_) }
"#;

const SCRIPT_3: &str = r#"
$names = $null
try { $names = @(Get-LocalGroupMember -SID 'S-1-5-32-544' | ForEach-Object { [string]$_.Name }) } catch { }
if ($null -eq $names) {
  try {
    $gn = (New-Object Security.Principal.SecurityIdentifier('S-1-5-32-544')).Translate([Security.Principal.NTAccount]).Value.Split('\')[1]
    $g = [ADSI]"WinNT://$env:COMPUTERNAME/$gn,group"
    $names = @($g.psbase.Invoke('Members') | ForEach-Object { [string]$_.GetType().InvokeMember('Name', 'GetProperty', $null, $_, $null) })
  } catch { $u.local_admins = (Why $_) }
}
if ($null -ne $names) { $o.local_admins = @($names) }
"#;

const SCRIPT_4: &str = r#"
try {
  $limit = (Get-Date).AddDays(30)
  $list = @()
  foreach ($loc in 'LocalMachine', 'CurrentUser') {
    $st = New-Object System.Security.Cryptography.X509Certificates.X509Store('My', $loc)
    $st.Open('ReadOnly')
    try { $list += @($st.Certificates | Where-Object { $_.NotAfter -lt $limit } | ForEach-Object { $_.Subject + ' (' + $_.NotAfter.ToString('yyyy-MM-dd') + ')' }) } finally { $st.Close() }
  }
  $o.expiring_certs = @($list | Select-Object -First 10)
} catch { $u.expiring_certs = (Why $_) }
"#;

const SCRIPT_5: &str = r#"
$cs = $null
try { $cs = Get-CimInstance Win32_ComputerSystem } catch { $u.domain_joined = (Why $_); $u.domain_name = (Why $_) }
$domain = $false
if ($cs) { $domain = [bool]$cs.PartOfDomain; $o.domain_joined = $domain; if ($domain) { $o.domain_name = [string]$cs.Domain } else { $na.domain_name = 'not in a domain' } }
$entra = $null
try {
  $d = @(& dsregcmd.exe /status 2>$null)
  $m = $d | Where-Object { $_ -match '^\s*AzureAdJoined\s*:\s*(\w+)' } | Select-Object -First 1
  if ($m -and $m -match 'AzureAdJoined\s*:\s*(\w+)') { $entra = ($Matches[1] -eq 'YES') }
} catch { }
if ($null -ne $entra) { $o.entra_joined = $entra } else { $u.entra_joined = 'dsregcmd gave no answer' }
if ($cs -and $null -ne $entra) { $o.device_managed = ($domain -or $entra) } else { $u.device_managed = 'domain or Entra state unknown' }
if (-not $domain) {
  $na.secure_channel_ok = 'not in a domain'; $na.last_gpo_activity_age_days = 'not in a domain'; $na.netlogon_failures_7d = 'not in a domain'
} else {
  try { $o.secure_channel_ok = [bool](Test-ComputerSecureChannel) } catch { $u.secure_channel_ok = (Why $_) }
  try {
    $e = Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-GroupPolicy/Operational'; Id = 1500, 1501, 1502, 1503 } -MaxEvents 1 -ErrorAction SilentlyContinue
    if ($e) { $o.last_gpo_activity_age_days = [int]((Get-Date) - $e.TimeCreated).TotalDays } else { $u.last_gpo_activity_age_days = 'no Group Policy events found' }
  } catch { $u.last_gpo_activity_age_days = (Why $_) }
  try {
    $n = @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'NETLOGON'; Id = 5719, 5722, 5723, 3210; StartTime = (Get-Date).AddDays(-7) } -ErrorAction SilentlyContinue)
    $o.netlogon_failures_7d = $n.Count
  } catch { $u.netlogon_failures_7d = (Why $_) }
}
try {
  $svc = Get-Service w32time
  $o.time_service_running = ("$($svc.Status)" -eq 'Running')
  if ($o.time_service_running) { $o.time_source = [string]((& w32tm.exe /query /source 2>$null) | Select-Object -First 1) } else { $na.time_source = 'time service is not running' }
} catch { $u.time_service_running = (Why $_); $u.time_source = (Why $_) }
"#;

fn script(group: usize) -> String {
    wrap(match group {
        0 => SCRIPT_0,
        1 => SCRIPT_1,
        2 => SCRIPT_2,
        3 => SCRIPT_3,
        4 => SCRIPT_4,
        _ => SCRIPT_5,
    })
}

fn to_value(j: &Json) -> Option<Value> {
    match j {
        Json::Bool(b) => Some(Value::Bool(*b)),
        Json::Number(n) => n.as_f64().map(Value::Num),
        Json::String(s) => Some(Value::Text(s.trim().to_string())),
        Json::Array(a) => Some(Value::List(a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect())),
        _ => None,
    }
}

/// Turn one collector's JSON into facts for the ids it is responsible for.
pub fn parse_group(json: &str, group: usize) -> Vec<Fact> {
    let ids: Vec<&(&str, &str, usize)> = FACTS.iter().filter(|f| f.2 == group).collect();
    let parsed: Result<Json, _> = serde_json::from_str(json.trim().trim_start_matches('\u{feff}'));
    let obj = match parsed {
        Ok(Json::Object(o)) => o,
        _ => {
            let why = json.trim().lines().next().unwrap_or("no answer").chars().take(160).collect::<String>();
            return ids.into_iter().map(|f| Fact { id: f.0.into(), label: f.1.into(), state: FactState::Unknown(format!("the check did not return data ({why})")) }).collect();
        }
    };
    let reason = |bucket: &str, id: &str| obj.get(bucket).and_then(|b| b.get(id)).and_then(|r| r.as_str()).map(|s| s.to_string());
    ids.into_iter()
        .map(|f| {
            let state = if let Some(r) = reason("_na", f.0) {
                FactState::NotApplicable(r)
            } else if let Some(r) = reason("_unknown", f.0) {
                FactState::Unknown(r)
            } else if let Some(v) = obj.get(f.0).and_then(to_value) {
                FactState::Known(v)
            } else {
                FactState::Unknown("not reported".into())
            };
            Fact { id: f.0.into(), label: f.1.into(), state }
        })
        .collect()
}

fn unknown_group(group: usize, why: &str) -> Vec<Fact> {
    FACTS.iter().filter(|f| f.2 == group).map(|f| Fact { id: f.0.into(), label: f.1.into(), state: FactState::Unknown(why.into()) }).collect()
}

/// Measure everything (collectors run in parallel, each limited to 40 seconds).
pub fn collect() -> Vec<Fact> {
    if !cfg!(windows) {
        return (0..6).flat_map(|g| unknown_group(g, "these checks use Windows and are only available on Windows")).collect();
    }
    let handles: Vec<_> = (0..6)
        .map(|g| {
            std::thread::spawn(move || match with_timeout(40, move || powershell(&script(g))) {
                Some(Ok(text)) => parse_group(&text, g),
                Some(Err(e)) => unknown_group(g, &e),
                None => unknown_group(g, "timed out after 40 seconds"),
            })
        })
        .collect();
    let mut all = Vec::new();
    for (g, h) in handles.into_iter().enumerate() {
        all.extend(h.join().unwrap_or_else(|_| unknown_group(g, "the check crashed")));
    }
    all
}

// ---------------------------------------------------------------- baseline

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub title: String,
    pub fact: String,
    pub op: String,
    #[serde(default)]
    pub value: Option<Json>,
    #[serde(default)]
    pub severity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Baseline {
    pub schema: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub rules: Vec<Rule>,
}

pub const OPS: &[&str] = &["is_true", "is_false", "eq", "ne", "ge", "le", "max_len", "min_len", "not_contains"];

fn needs_value(op: &str) -> bool {
    !matches!(op, "is_true" | "is_false")
}

pub fn parse_baseline(text: &str) -> Result<Baseline, String> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("the baseline file is not valid: {e}"))
}

/// Problems in a baseline file (empty = fine). Run before trusting its results.
pub fn validate(b: &Baseline) -> Vec<String> {
    let mut p = Vec::new();
    if b.schema != 1 {
        p.push(format!("schema {} is not supported (this version reads schema 1)", b.schema));
    }
    let mut seen = std::collections::HashSet::new();
    for r in &b.rules {
        if !seen.insert(r.id.clone()) {
            p.push(format!("rule id {:?} is used twice", r.id));
        }
        if !FACTS.iter().any(|f| f.0 == r.fact) {
            p.push(format!("rule {:?}: unknown fact {:?}", r.id, r.fact));
        }
        if !OPS.contains(&r.op.as_str()) {
            p.push(format!("rule {:?}: unknown operator {:?}", r.id, r.op));
        } else if needs_value(&r.op) && r.value.is_none() {
            p.push(format!("rule {:?}: operator {:?} needs a value", r.id, r.op));
        }
        if let Some(s) = &r.severity {
            if !["low", "medium", "high"].contains(&s.as_str()) {
                p.push(format!("rule {:?}: severity must be low, medium or high", r.id));
            }
        }
    }
    p
}

pub fn load_baseline(path: Option<&Path>) -> Result<(Baseline, String), String> {
    let (text, source) = match path {
        Some(p) => (std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?, p.display().to_string()),
        None => match crate::policy::current().text(crate::policy::BASELINE_PATH) {
            Some(p) => (std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))?, format!("{p} (policy)")),
            None => {
                let local = program_data_dir().join("baseline.json");
                match std::fs::read_to_string(&local) {
                    Ok(t) => (t, local.display().to_string()),
                    Err(_) => (DEFAULT_BASELINE.to_string(), "built-in".to_string()),
                }
            }
        },
    };
    let b = parse_baseline(&text)?;
    let problems = validate(&b);
    if !problems.is_empty() {
        return Err(format!("baseline {source} has problems: {}", problems.join("; ")));
    }
    Ok((b, source))
}

// ---------------------------------------------------------------- evaluation

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Pass,
    Fail,
    Unknown,
    NotApplicable,
}

#[derive(Debug, Clone, Serialize)]
pub struct RuleResult {
    pub id: String,
    pub title: String,
    pub severity: String,
    pub outcome: Outcome,
    /// What was measured (or why it was not).
    pub observed: String,
}

fn num_of(j: &Json) -> Option<f64> {
    j.as_f64().or_else(|| j.as_str().and_then(|s| s.trim().parse().ok()))
}

fn same(v: &Value, j: &Json) -> Option<bool> {
    match (v, j) {
        (Value::Bool(a), Json::Bool(b)) => Some(a == b),
        (Value::Num(a), j) => num_of(j).map(|b| (a - b).abs() < 1e-9),
        (Value::Text(a), Json::String(b)) => Some(a.eq_ignore_ascii_case(b)),
        _ => None,
    }
}

pub fn judge(rule: &Rule, state: &FactState) -> (Outcome, String) {
    let v = match state {
        FactState::Unknown(r) => return (Outcome::Unknown, r.clone()),
        FactState::NotApplicable(r) => return (Outcome::NotApplicable, r.clone()),
        FactState::Known(v) => v,
    };
    let observed = v.show();
    let wrong_type = (Outcome::Unknown, format!("{observed} (not the kind of value rule {:?} expects)", rule.id));
    let verdict = |ok: bool| (if ok { Outcome::Pass } else { Outcome::Fail }, observed.clone());
    let rv = rule.value.as_ref();
    match (rule.op.as_str(), v) {
        ("is_true", Value::Bool(b)) => verdict(*b),
        ("is_false", Value::Bool(b)) => verdict(!*b),
        ("eq", v) => match rv.and_then(|j| same(v, j)) {
            Some(ok) => verdict(ok),
            None => wrong_type,
        },
        ("ne", v) => match rv.and_then(|j| same(v, j)) {
            Some(ok) => verdict(!ok),
            None => wrong_type,
        },
        ("ge", Value::Num(n)) => match rv.and_then(num_of) {
            Some(t) => verdict(*n >= t),
            None => wrong_type,
        },
        ("le", Value::Num(n)) => match rv.and_then(num_of) {
            Some(t) => verdict(*n <= t),
            None => wrong_type,
        },
        ("max_len", Value::List(l)) => match rv.and_then(num_of) {
            Some(t) => verdict(l.len() as f64 <= t),
            None => wrong_type,
        },
        ("min_len", Value::List(l)) => match rv.and_then(num_of) {
            Some(t) => verdict(l.len() as f64 >= t),
            None => wrong_type,
        },
        ("not_contains", v) => {
            let hay: Vec<String> = match v {
                Value::List(l) => l.iter().map(|s| s.to_lowercase()).collect(),
                Value::Text(t) => vec![t.to_lowercase()],
                _ => return wrong_type,
            };
            let needles: Vec<String> = match rv {
                Some(Json::String(s)) => vec![s.to_lowercase()],
                Some(Json::Array(a)) => a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect(),
                _ => return wrong_type,
            };
            verdict(!hay.iter().any(|h| needles.iter().any(|n| h.contains(n))))
        }
        _ => wrong_type,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Counts {
    pub pass: usize,
    pub fail: usize,
    pub unknown: usize,
    pub not_applicable: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComplianceReport {
    pub tool: String,
    pub machine: String,
    pub user: String,
    pub time: String,
    pub unix: u64,
    pub baseline: String,
    pub baseline_source: String,
    pub facts: Vec<Fact>,
    pub results: Vec<RuleResult>,
}

pub fn evaluate(b: &Baseline, source: &str, facts: Vec<Fact>) -> ComplianceReport {
    let results = b
        .rules
        .iter()
        .map(|r| {
            let (outcome, observed) = match facts.iter().find(|f| f.id == r.fact) {
                Some(f) => {
                    let (o, text) = judge(r, &f.state);
                    // Say what was measured, so "no" cannot be misread against the rule's wording.
                    let text = if matches!(f.state, FactState::Known(_)) { format!("{}: {text}", f.label) } else { text };
                    (o, text)
                }
                None => (Outcome::Unknown, format!("fact {:?} was not measured", r.fact)),
            };
            RuleResult { id: r.id.clone(), title: r.title.clone(), severity: r.severity.clone().unwrap_or_else(|| "medium".into()), outcome, observed }
        })
        .collect();
    let now = timefmt::now_unix();
    ComplianceReport {
        tool: format!("kitbag {}", env!("CARGO_PKG_VERSION")),
        machine: std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| sysinfo::System::host_name().unwrap_or_default()),
        user: std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default(),
        time: timefmt::display(now),
        unix: now,
        baseline: b.name.clone(),
        baseline_source: source.to_string(),
        facts,
        results,
    }
}

pub fn run(path: Option<&Path>) -> Result<ComplianceReport, String> {
    let (b, source) = load_baseline(path)?;
    let report = evaluate(&b, &source, collect());
    crate::audit::record("compliance", &format!("{} ({})", report.baseline, report.baseline_source), &report.summary_line());
    Ok(report)
}

impl ComplianceReport {
    pub fn counts(&self) -> Counts {
        let n = |o: Outcome| self.results.iter().filter(|r| r.outcome == o).count();
        Counts { pass: n(Outcome::Pass), fail: n(Outcome::Fail), unknown: n(Outcome::Unknown), not_applicable: n(Outcome::NotApplicable) }
    }

    pub fn summary_line(&self) -> String {
        let c = self.counts();
        format!("{} passed, {} failed, {} could not be checked, {} not applicable", c.pass, c.fail, c.unknown, c.not_applicable)
    }

    /// 0 clean, 1 something failed, 2 nothing failed but something could not be checked.
    pub fn exit_code(&self) -> u8 {
        let c = self.counts();
        if c.fail > 0 {
            1
        } else if c.unknown > 0 {
            2
        } else {
            0
        }
    }

    pub fn to_text(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("Compliance report - {}\n", self.machine));
        s.push_str(&format!("Baseline: {} ({})\nChecked: {} by {}\n{}\n\n", self.baseline, self.baseline_source, self.time, self.user, self.summary_line()));
        for (title, o) in [("FAILED", Outcome::Fail), ("COULD NOT BE CHECKED", Outcome::Unknown), ("PASSED", Outcome::Pass), ("NOT APPLICABLE", Outcome::NotApplicable)] {
            let rows: Vec<&RuleResult> = self.results.iter().filter(|r| r.outcome == o).collect();
            if rows.is_empty() {
                continue;
            }
            s.push_str(&format!("{title}\n"));
            for r in rows {
                s.push_str(&format!("  [{:<6}] {} - {}\n", r.severity, r.title, r.observed));
            }
            s.push('\n');
        }
        s.push_str("Measured values\n");
        for f in &self.facts {
            s.push_str(&format!("  {:<52} {}\n", f.label, f.shown()));
        }
        s
    }

    /// File name for a saved JSON copy: `<machine>-<date>.json`.
    pub fn file_name(&self) -> String {
        let clean: String = self.machine.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        format!("{clean}-{}.json", timefmt::file_stamp(self.unix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(op: &str, value: Option<Json>) -> Rule {
        Rule { id: "r".into(), title: "t".into(), fact: "tpm_ready".into(), op: op.into(), value, severity: None }
    }
    fn known(v: Value) -> FactState {
        FactState::Known(v)
    }

    #[test]
    fn built_in_baseline_is_valid() {
        let b = parse_baseline(DEFAULT_BASELINE).unwrap();
        assert!(validate(&b).is_empty(), "{:?}", validate(&b));
        assert!(b.rules.len() >= 15);
    }

    #[test]
    fn every_fact_is_in_exactly_one_group_and_labelled() {
        let mut ids = std::collections::HashSet::new();
        for (id, label, g) in FACTS {
            assert!(ids.insert(*id), "{id} twice");
            assert!(!label.is_empty() && *g <= 5);
            assert_eq!(label_of(id), *label);
        }
    }

    #[test]
    fn validation_finds_mistakes() {
        let b = parse_baseline(r#"{"schema":2,"name":"x","rules":[
            {"id":"a","title":"t","fact":"nope","op":"is_true"},
            {"id":"a","title":"t","fact":"tpm_ready","op":"bigger"},
            {"id":"b","title":"t","fact":"tpm_ready","op":"le"},
            {"id":"c","title":"t","fact":"tpm_ready","op":"is_true","severity":"awful"}]}"#).unwrap();
        let p = validate(&b).join("|");
        for want in ["schema 2", "unknown fact", "used twice", "unknown operator", "needs a value", "severity"] {
            assert!(p.contains(want), "{want} not in {p}");
        }
        assert!(parse_baseline("{").is_err());
    }

    #[test]
    fn operators() {
        let j = |v: i64| Some(Json::from(v));
        assert_eq!(judge(&rule("is_true", None), &known(Value::Bool(true))).0, Outcome::Pass);
        assert_eq!(judge(&rule("is_true", None), &known(Value::Bool(false))).0, Outcome::Fail);
        assert_eq!(judge(&rule("is_false", None), &known(Value::Bool(false))).0, Outcome::Pass);
        assert_eq!(judge(&rule("le", j(7)), &known(Value::Num(7.0))).0, Outcome::Pass);
        assert_eq!(judge(&rule("le", j(7)), &known(Value::Num(8.0))).0, Outcome::Fail);
        assert_eq!(judge(&rule("ge", j(7)), &known(Value::Num(8.0))).0, Outcome::Pass);
        assert_eq!(judge(&rule("eq", j(0)), &known(Value::Num(0.0))).0, Outcome::Pass);
        assert_eq!(judge(&rule("ne", j(0)), &known(Value::Num(0.0))).0, Outcome::Fail);
        assert_eq!(judge(&rule("eq", Some(Json::from("CORP"))), &known(Value::Text("corp".into()))).0, Outcome::Pass);
        let three = Value::List(vec!["a".into(), "b".into(), "c".into()]);
        assert_eq!(judge(&rule("max_len", j(3)), &known(three.clone())).0, Outcome::Pass);
        assert_eq!(judge(&rule("max_len", j(2)), &known(three.clone())).0, Outcome::Fail);
        assert_eq!(judge(&rule("min_len", j(4)), &known(three)).0, Outcome::Fail);
        let admins = Value::List(vec!["PC\\Administrator".into(), "CORP\\Domain Admins".into()]);
        assert_eq!(judge(&rule("not_contains", Some(Json::from(vec!["helpdesk"]))), &known(admins.clone())).0, Outcome::Pass);
        assert_eq!(judge(&rule("not_contains", Some(Json::from("domain admins"))), &known(admins)).0, Outcome::Fail);
    }

    #[test]
    fn unmeasured_is_unknown_never_fail() {
        let (o, why) = judge(&rule("is_true", None), &FactState::Unknown("Access is denied".into()));
        assert_eq!(o, Outcome::Unknown);
        assert_eq!(why, "Access is denied");
        assert_eq!(judge(&rule("is_true", None), &FactState::NotApplicable("not in a domain".into())).0, Outcome::NotApplicable);
        // a number where a yes/no was expected is a rule problem, not a failure
        assert_eq!(judge(&rule("is_true", None), &known(Value::Num(3.0))).0, Outcome::Unknown);
    }

    #[test]
    fn collector_output_is_parsed_with_all_three_states() {
        let json = r#"{"bitlocker_system_drive":true,"tpm_ready":false,"_unknown":{"secure_boot":"not reported (legacy BIOS)"},"_na":{}}"#;
        let f = parse_group(json, 0);
        assert_eq!(f.len(), 3);
        assert_eq!(f[0].state, FactState::Known(Value::Bool(true)));
        assert_eq!(f[1].state, FactState::Known(Value::Bool(false)));
        assert!(matches!(&f[2].state, FactState::Unknown(r) if r.contains("legacy")));
        let na = parse_group(r#"{"domain_joined":false,"_unknown":{},"_na":{"secure_channel_ok":"not in a domain","domain_name":"not in a domain"}}"#, 5);
        assert!(matches!(na.iter().find(|f| f.id == "secure_channel_ok").unwrap().state, FactState::NotApplicable(_)));
        // a fact the script forgot to report is unknown, not false
        assert!(matches!(na.iter().find(|f| f.id == "entra_joined").unwrap().state, FactState::Unknown(_)));
    }

    #[test]
    fn lists_and_garbage() {
        let f = parse_group(r#"{"local_admins":["PC\\Administrator","PC\\marta"],"_unknown":{},"_na":{}}"#, 3);
        assert_eq!(f[0].state, FactState::Known(Value::List(vec!["PC\\Administrator".into(), "PC\\marta".into()])));
        let bad = parse_group("Get-Foo : The term is not recognized", 3);
        assert!(matches!(&bad[0].state, FactState::Unknown(r) if r.contains("did not return data")));
    }

    fn report(rules: Vec<Rule>, facts: Vec<Fact>) -> ComplianceReport {
        let b = Baseline { schema: 1, name: "t".into(), description: String::new(), rules };
        evaluate(&b, "test", facts)
    }
    fn fact(id: &str, s: FactState) -> Fact {
        Fact { id: id.into(), label: label_of(id).into(), state: s }
    }

    #[test]
    fn exit_codes_and_counts() {
        let pass = Rule { fact: "tpm_ready".into(), ..rule("is_true", None) };
        let fail = Rule { id: "f".into(), fact: "secure_boot".into(), ..rule("is_true", None) };
        let unk = Rule { id: "u".into(), fact: "uac_enabled".into(), ..rule("is_true", None) };
        let ok = report(vec![pass.clone()], vec![fact("tpm_ready", known(Value::Bool(true)))]);
        assert_eq!(ok.exit_code(), 0);
        let u = report(vec![pass.clone(), unk.clone()], vec![fact("tpm_ready", known(Value::Bool(true))), fact("uac_enabled", FactState::Unknown("denied".into()))]);
        assert_eq!(u.exit_code(), 2);
        let f = report(vec![pass, fail, unk], vec![fact("tpm_ready", known(Value::Bool(true))), fact("secure_boot", known(Value::Bool(false)))]);
        // a failure outranks an unknown; a rule whose fact was never measured is unknown
        assert_eq!(f.exit_code(), 1);
        let c = f.counts();
        assert_eq!((c.pass, c.fail, c.unknown), (1, 1, 1));
        assert!(f.to_text().contains("FAILED") && f.summary_line().contains("1 failed"));
    }

    #[test]
    fn report_serialises_for_collection() {
        let r = report(vec![rule("is_true", None)], vec![fact("tpm_ready", known(Value::Bool(true))), fact("secure_boot", FactState::Unknown("legacy".into()))]);
        let j = serde_json::to_string(&r).unwrap();
        assert!(j.contains("\"state\":\"known\"") && j.contains("\"state\":\"unknown\"") && j.contains("\"outcome\":\"pass\""));
        assert!(r.file_name().ends_with(".json") && !r.file_name().contains(' '));
    }

    #[test]
    fn collect_never_panics_here() {
        let facts = collect();
        assert_eq!(facts.len(), FACTS.len());
    }
}
