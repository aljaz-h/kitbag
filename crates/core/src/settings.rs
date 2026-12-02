//! Small persistent settings: pinned (favourite) tools and recently used tools. Stored next to the
//! program when that folder is writable (portable use from a USB stick), otherwise in the user's
//! profile. A missing or damaged file just means defaults; it never stops the program.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    #[serde(default)]
    pub favourites: Vec<String>,
    #[serde(default)]
    pub recents: Vec<String>,
    /// Web proxy for the few internet lookups, e.g. `http://proxy:8080`. Policy overrides it.
    #[serde(default)]
    pub proxy: Option<String>,
    /// Look for a newer version when Kitbag starts (at most once a day). Off by default.
    #[serde(default)]
    pub check_updates_on_start: bool,
    /// Unix time of the last update check, and what it found.
    #[serde(default)]
    pub last_update_check: u64,
    #[serde(default)]
    pub last_update_result: Option<String>,
}

const FILE: &str = "kitbag-settings.json";
const MAX_RECENTS: usize = 6;

/// Places to keep the file, best first: beside the program, then the user's profile.
pub fn candidate_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if !crate::platform::installed() {
        if let Some(dir) = crate::platform::exe_dir() {
            v.push(dir.join(FILE));
        }
    }
    #[cfg(windows)]
    if let Ok(a) = std::env::var("APPDATA") {
        v.push(PathBuf::from(a).join("Kitbag").join(FILE));
    }
    #[cfg(not(windows))]
    if let Ok(h) = std::env::var("HOME") {
        v.push(PathBuf::from(h).join(".config").join("kitbag").join(FILE));
    }
    v
}

impl Settings {
    pub fn load_from(path: &Path) -> Settings {
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    /// Load from the first place that has a file; defaults if none does.
    pub fn load() -> Settings {
        candidate_paths().iter().find(|p| p.exists()).map(|p| Settings::load_from(p)).unwrap_or_default()
    }

    /// Save to the first place that accepts it. Errors are ignored by callers: settings are a convenience.
    pub fn save(&self) -> Result<(), String> {
        let mut last = "no place to save settings".to_string();
        for p in candidate_paths() {
            match self.save_to(&p) {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    pub fn is_favourite(&self, id: &str) -> bool {
        self.favourites.iter().any(|f| f == id)
    }

    pub fn toggle_favourite(&mut self, id: &str) {
        if self.is_favourite(id) {
            self.favourites.retain(|f| f != id);
        } else {
            self.favourites.push(id.to_string());
        }
    }

    /// Move `id` to the front of the recent list.
    pub fn touch_recent(&mut self, id: &str) {
        self.recents.retain(|r| r != id);
        self.recents.insert(0, id.to_string());
        self.recents.truncate(MAX_RECENTS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join(FILE);
        let mut s = Settings::default();
        s.toggle_favourite("SysHardware");
        s.touch_recent("NetPing");
        s.save_to(&p).unwrap();
        assert_eq!(Settings::load_from(&p), s);
    }

    #[test]
    fn missing_or_corrupt_files_give_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load_from(&dir.path().join("nope.json")), Settings::default());
        let p = dir.path().join(FILE);
        std::fs::write(&p, "{ this is not json").unwrap();
        assert_eq!(Settings::load_from(&p), Settings::default());
        std::fs::write(&p, "{\"favourites\":[\"A\"]}").unwrap();
        assert_eq!(Settings::load_from(&p).favourites, vec!["A"]);
    }

    #[test]
    fn favourites_toggle_and_recents_are_capped_and_deduped() {
        let mut s = Settings::default();
        s.toggle_favourite("A");
        assert!(s.is_favourite("A"));
        s.toggle_favourite("A");
        assert!(!s.is_favourite("A"));
        for i in 0..10 {
            s.touch_recent(&format!("P{i}"));
        }
        s.touch_recent("P5");
        assert_eq!(s.recents.len(), MAX_RECENTS);
        assert_eq!(s.recents[0], "P5");
        assert_eq!(s.recents.iter().filter(|r| *r == "P5").count(), 1);
    }
}
