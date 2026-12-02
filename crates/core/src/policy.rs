//! Organisation policy. IT can lock settings through Group Policy / Intune (registry), or with a
//! `kitbag-policy.json` beside the program for portable use. Order of precedence, first one wins:
//!
//! 1. `HKLM\SOFTWARE\Policies\Kitbag` (machine policy)
//! 2. `HKCU\SOFTWARE\Policies\Kitbag` (user policy)
//! 3. `kitbag-policy.json` beside the program, then `%ProgramData%\Kitbag\policy.json`
//!
//! Anything not set by policy falls back to the user's own settings, then to the defaults.
//! The value names below are the single source of truth: a test checks that the ADMX template in
//! `policy/` uses exactly these names.

use crate::platform::{self, Hive, RegValue};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const REG_KEY: &str = r"SOFTWARE\Policies\Kitbag";

pub const READ_ONLY: &str = "ReadOnlyMode";
pub const DISABLE_UPDATE_CHECK: &str = "DisableUpdateCheck";
pub const UPDATE_URL: &str = "UpdateUrl";
pub const PROXY_URL: &str = "ProxyUrl";
pub const DISABLE_NETWORK_LOOKUPS: &str = "DisableNetworkLookups";
pub const AUDIT_PATH: &str = "AuditPath";
pub const BASELINE_PATH: &str = "BaselinePath";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Flag,
    Text,
}

/// Every policy value, and whether it is a yes/no (DWORD) or text (string).
pub const ALL: &[(&str, Kind)] = &[
    (READ_ONLY, Kind::Flag),
    (DISABLE_UPDATE_CHECK, Kind::Flag),
    (UPDATE_URL, Kind::Text),
    (PROXY_URL, Kind::Text),
    (DISABLE_NETWORK_LOOKUPS, Kind::Flag),
    (AUDIT_PATH, Kind::Text),
    (BASELINE_PATH, Kind::Text),
];

#[derive(Debug, Clone, PartialEq)]
pub enum PolicyValue {
    Flag(bool),
    Text(String),
}

/// One layer of policy (for example "Group Policy (machine)") and the values it sets.
pub type Layer = (String, BTreeMap<String, PolicyValue>);

#[derive(Debug, Clone, Default)]
pub struct Policy {
    values: BTreeMap<String, (PolicyValue, String)>,
}

impl Policy {
    /// Combine layers; earlier layers win.
    pub fn resolve(layers: &[Layer]) -> Policy {
        let mut values: BTreeMap<String, (PolicyValue, String)> = BTreeMap::new();
        for (source, map) in layers {
            for (name, v) in map {
                let known = ALL.iter().find(|(n, _)| n == name);
                let right_type = matches!((known.map(|k| k.1), v), (Some(Kind::Flag), PolicyValue::Flag(_)) | (Some(Kind::Text), PolicyValue::Text(_)));
                if right_type && !values.contains_key(name) {
                    if let PolicyValue::Text(t) = v {
                        if t.trim().is_empty() {
                            continue;
                        }
                    }
                    values.insert(name.clone(), (v.clone(), source.clone()));
                }
            }
        }
        Policy { values }
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        match self.values.get(name) {
            Some((PolicyValue::Flag(b), _)) => Some(*b),
            _ => None,
        }
    }

    pub fn text(&self, name: &str) -> Option<String> {
        match self.values.get(name) {
            Some((PolicyValue::Text(t), _)) => Some(t.trim().to_string()),
            _ => None,
        }
    }

    /// Where a value came from, or `None` when policy does not set it (so the user may).
    pub fn source(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(|(_, s)| s.as_str())
    }

    pub fn is_managed(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    pub fn any(&self) -> bool {
        !self.values.is_empty()
    }

    pub fn read_only(&self) -> bool {
        self.flag(READ_ONLY).unwrap_or(false)
    }

    pub fn updates_disabled(&self) -> bool {
        self.flag(DISABLE_UPDATE_CHECK).unwrap_or(false)
    }

    pub fn network_lookups_disabled(&self) -> bool {
        self.flag(DISABLE_NETWORK_LOOKUPS).unwrap_or(false)
    }

    /// Human readable list for the Support page and `kb selfcheck`.
    pub fn describe(&self) -> Vec<(String, String, String)> {
        self.values
            .iter()
            .map(|(k, (v, s))| {
                let shown = match v {
                    PolicyValue::Flag(b) => if *b { "on" } else { "off" }.to_string(),
                    PolicyValue::Text(t) if k == PROXY_URL => crate::http::redact_proxy(t),
                    PolicyValue::Text(t) => t.clone(),
                };
                (k.clone(), shown, s.clone())
            })
            .collect()
    }
}

/// Values from a JSON policy file: booleans and strings only, keys as in [`ALL`].
pub fn parse_json(text: &str) -> BTreeMap<String, PolicyValue> {
    let mut out = BTreeMap::new();
    let Ok(Value::Object(o)) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return out };
    for (k, v) in o {
        match v {
            Value::Bool(b) => {
                out.insert(k, PolicyValue::Flag(b));
            }
            Value::String(s) => {
                out.insert(k, PolicyValue::Text(s));
            }
            _ => {}
        }
    }
    out
}

fn registry_layer(hive: Hive, label: &str) -> Layer {
    let mut map = BTreeMap::new();
    for (name, kind) in ALL {
        match (platform::reg_value(hive, REG_KEY, name), kind) {
            (Some(RegValue::Dword(d)), Kind::Flag) => {
                map.insert(name.to_string(), PolicyValue::Flag(d != 0));
            }
            (Some(RegValue::Text(t)), Kind::Text) => {
                map.insert(name.to_string(), PolicyValue::Text(t));
            }
            _ => {}
        }
    }
    (label.to_string(), map)
}

fn file_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = platform::exe_dir() {
        v.push(d.join("kitbag-policy.json"));
    }
    v.push(platform::program_data_dir().join("policy.json"));
    v
}

fn load() -> Policy {
    let mut layers = vec![registry_layer(Hive::LocalMachine, "Group Policy (computer)"), registry_layer(Hive::CurrentUser, "Group Policy (user)")];
    for p in file_candidates() {
        if let Ok(t) = std::fs::read_to_string(&p) {
            layers.push((format!("policy file {}", p.display()), parse_json(&t)));
        }
    }
    Policy::resolve(&layers)
}

/// The policy in force. Read once per run.
pub fn current() -> &'static Policy {
    static P: OnceLock<Policy> = OnceLock::new();
    P.get_or_init(load)
}

/// Gate for anything that changes the computer. Returns an error (and records it in the audit
/// log) when read-only mode is on. Called inside the code that makes the change, so the command
/// line cannot bypass what the window blocks.
pub fn require_changes_allowed(what: &str) -> Result<(), String> {
    match blocked_message(current()) {
        Some(msg) => {
            crate::audit::record("blocked", what, "refused: read-only mode");
            Err(msg)
        }
        None => Ok(()),
    }
}

/// The refusal text when `p` is in read-only mode, `None` when changes are allowed.
pub fn blocked_message(p: &Policy) -> Option<String> {
    p.read_only().then(|| {
        let by = p.source(READ_ONLY).unwrap_or("policy");
        format!("Blocked: read-only mode is on ({by}). Nothing was changed.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(name: &str, items: &[(&str, PolicyValue)]) -> Layer {
        (name.to_string(), items.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
    }

    #[test]
    fn earlier_layers_win_and_source_is_kept() {
        let p = Policy::resolve(&[
            layer("machine", &[(READ_ONLY, PolicyValue::Flag(true))]),
            layer("user", &[(READ_ONLY, PolicyValue::Flag(false)), (PROXY_URL, PolicyValue::Text("http://p:8080".into()))]),
        ]);
        assert!(p.read_only());
        assert_eq!(p.source(READ_ONLY), Some("machine"));
        assert_eq!(p.text(PROXY_URL).as_deref(), Some("http://p:8080"));
        assert_eq!(p.source(PROXY_URL), Some("user"));
        assert!(!p.is_managed(UPDATE_URL));
    }

    #[test]
    fn wrong_types_unknown_names_and_blank_text_are_ignored() {
        let p = Policy::resolve(&[layer(
            "x",
            &[(READ_ONLY, PolicyValue::Text("yes".into())), ("Nonsense", PolicyValue::Flag(true)), (PROXY_URL, PolicyValue::Text("  ".into()))],
        )]);
        assert!(!p.any());
        assert!(!p.read_only());
    }

    #[test]
    fn read_only_blocks_and_says_who_decided() {
        let ro = Policy::resolve(&[layer("Group Policy (computer)", &[(READ_ONLY, PolicyValue::Flag(true))])]);
        let msg = blocked_message(&ro).unwrap();
        assert!(msg.contains("read-only") && msg.contains("Group Policy (computer)"));
        assert!(blocked_message(&Policy::default()).is_none());
        let off = Policy::resolve(&[layer("x", &[(READ_ONLY, PolicyValue::Flag(false))])]);
        assert!(blocked_message(&off).is_none());
    }

    #[test]
    fn json_file_parses_flags_and_text_only() {
        let m = parse_json("\u{feff}{\"ReadOnlyMode\": true, \"UpdateUrl\": \"https://x/latest.json\", \"Bad\": 5, \"Arr\": [1]}");
        assert_eq!(m.get(READ_ONLY), Some(&PolicyValue::Flag(true)));
        assert_eq!(m.get(UPDATE_URL), Some(&PolicyValue::Text("https://x/latest.json".into())));
        assert!(!m.contains_key("Bad") && !m.contains_key("Arr"));
        assert!(parse_json("not json").is_empty());
    }

    #[test]
    fn proxy_password_is_hidden_in_descriptions() {
        let p = Policy::resolve(&[layer("x", &[(PROXY_URL, PolicyValue::Text("http://user:secret@proxy:3128".into()))])]);
        let d = p.describe();
        assert!(!d[0].1.contains("secret"), "{d:?}");
    }

    /// The ADMX template must use exactly the value names the program reads, and every
    /// string it references must exist in the ADML. A mismatch fails silently in GPMC.
    #[test]
    fn admx_matches_the_code() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../policy");
        let admx = std::fs::read_to_string(dir.join("kitbag.admx")).expect("policy/kitbag.admx");
        let adml = std::fs::read_to_string(dir.join("en-US").join("kitbag.adml")).expect("policy/en-US/kitbag.adml");

        let mut names: Vec<String> = Vec::new();
        for part in admx.split("valueName=\"").skip(1) {
            if let Some(n) = part.split('"').next() {
                names.push(n.to_string());
            }
        }
        for (name, _) in ALL {
            assert!(names.iter().any(|n| n == name), "{name} missing from kitbag.admx");
        }
        for n in &names {
            assert!(ALL.iter().any(|(a, _)| a == n), "kitbag.admx sets {n}, which the program does not read");
        }
        assert!(admx.contains(REG_KEY), "registry key differs");

        for part in admx.split("$(string.").skip(1) {
            let id = part.split(')').next().unwrap();
            assert!(adml.contains(&format!("<string id=\"{id}\">")), "string {id} missing from kitbag.adml");
        }
        for part in admx.split("$(presentation.").skip(1) {
            let id = part.split(')').next().unwrap();
            assert!(adml.contains(&format!("<presentation id=\"{id}\">")), "presentation {id} missing from kitbag.adml");
        }
    }
}
