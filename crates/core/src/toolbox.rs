//! Toolbox: finds the companion tools a technician usually carries (smartmontools, Sysinternals,
//! LibreHardwareMonitor) next to Kitbag, in a `tools` folder beside it, or on the PATH, and
//! opens them. Kitbag does not include them:
//!
//! * Sysinternals programs may not be redistributed (Microsoft's licence), so you download
//!   them from Microsoft and put them in the `tools` folder on the stick once.
//! * smartmontools and LibreHardwareMonitor are free, but keeping them out keeps Kitbag
//!   small and lets you carry the versions you trust.
//!
//! Only the programs listed here can be started, and only without arguments.

use std::path::{Path, PathBuf};

pub struct Companion {
    pub id: &'static str,
    pub name: &'static str,
    pub purpose: &'static str,
    /// Executable names to look for, best first.
    pub exes: &'static [&'static str],
    /// The maker's official download page.
    pub url: &'static str,
    /// Kitbag page that uses it, if any.
    pub used_by: Option<&'static str>,
    /// Can be started from Kitbag (false for command-line tools such as smartctl).
    pub launchable: bool,
}

pub const COMPANIONS: &[Companion] = &[
    Companion { id: "smartctl", name: "smartctl (smartmontools)", purpose: "Deep drive health data for SMART details and Drive & battery trends.", exes: &["smartctl.exe", "smartctl"], url: "https://www.smartmontools.org/wiki/Download", used_by: Some("DiskSmart"), launchable: false },
    Companion { id: "procexp", name: "Process Explorer (Sysinternals)", purpose: "A much more detailed task manager: what each process loads and which files it holds.", exes: &["procexp64.exe", "procexp.exe"], url: "https://learn.microsoft.com/sysinternals/downloads/process-explorer", used_by: Some("SysProcs"), launchable: true },
    Companion { id: "autoruns", name: "Autoruns (Sysinternals)", purpose: "Every place a program can start from, far beyond the normal start-up list.", exes: &["autoruns64.exe", "autoruns.exe"], url: "https://learn.microsoft.com/sysinternals/downloads/autoruns", used_by: Some("SysStartup"), launchable: true },
    Companion { id: "tcpview", name: "TCPView (Sysinternals)", purpose: "Live list of network connections and which program owns each.", exes: &["Tcpview64.exe", "tcpview.exe"], url: "https://learn.microsoft.com/sysinternals/downloads/tcpview", used_by: Some("NetListen"), launchable: true },
    Companion { id: "procmon", name: "Process Monitor (Sysinternals)", purpose: "Records every file, registry and network action: the tool for \"why does this program fail?\".", exes: &["Procmon64.exe", "Procmon.exe"], url: "https://learn.microsoft.com/sysinternals/downloads/procmon", used_by: None, launchable: true },
    Companion { id: "rammap", name: "RAMMap (Sysinternals)", purpose: "Shows exactly what is using the memory.", exes: &["RAMMap64.exe", "RAMMap.exe"], url: "https://learn.microsoft.com/sysinternals/downloads/rammap", used_by: None, launchable: true },
    Companion { id: "lhm", name: "LibreHardwareMonitor", purpose: "Reads temperature and fan sensors. Kitbag's Temperatures page picks it up while it runs.", exes: &["LibreHardwareMonitor.exe"], url: "https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases", used_by: Some("SysTemps"), launchable: true },
];

/// Folders searched, in order: beside Kitbag, `tools` beside Kitbag, then the PATH.
pub fn search_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = crate::platform::exe_dir() {
        v.push(d.join("tools"));
        v.push(d);
    }
    if let Some(path) = std::env::var_os("PATH") {
        v.extend(std::env::split_paths(&path));
    }
    v
}

/// Look for any of `exes` (case-insensitive file name) in `dirs`.
pub fn find_in(exes: &[&str], dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        let names: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| (e.file_name().to_string_lossy().to_lowercase(), e.path()))
            .collect();
        for wanted in exes {
            if let Some((_, p)) = names.iter().find(|(n, _)| *n == wanted.to_lowercase()) {
                return Some(p.clone());
            }
        }
    }
    None
}

pub fn find(c: &Companion) -> Option<PathBuf> {
    if c.id == "smartctl" {
        if let Some(p) = crate::smart::find_smartctl() {
            return Some(p);
        }
    }
    find_in(c.exes, &search_dirs())
}

pub fn companion(id: &str) -> Option<&'static Companion> {
    COMPANIONS.iter().find(|c| c.id == id)
}

/// Start a listed companion. It cannot be given arguments.
pub fn launch(id: &str) -> Result<PathBuf, String> {
    let c = companion(id).ok_or_else(|| format!("unknown tool: {id}"))?;
    if !c.launchable {
        return Err(format!(
            "{} is a command-line tool used by Kitbag; it cannot be opened on its own.",
            c.name
        ));
    }
    let path = find(c).ok_or_else(|| {
        format!(
            "{} was not found. Put it in the tools folder next to Kitbag.",
            c.name
        )
    })?;
    std::process::Command::new(&path)
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", path.display()))?;
    crate::audit::record("launch", &c.name.to_string(), "started");
    Ok(path)
}

/// The folder to put tools in: `tools` beside Kitbag.
pub fn tools_folder() -> Option<PathBuf> {
    crate::platform::exe_dir().map(|d| d.join("tools"))
}

pub fn is_inside(dir: &Path, file: &Path) -> bool {
    file.parent().is_some_and(|p| p == dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_consistent() {
        let mut ids: Vec<&str> = COMPANIONS.iter().map(|c| c.id).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
        for c in COMPANIONS {
            assert!(
                c.url.starts_with("https://"),
                "{} needs an https link",
                c.id
            );
            assert!(!c.exes.is_empty());
        }
    }

    #[test]
    fn finds_files_case_insensitively_and_prefers_earlier_names() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("PROCEXP.EXE"), b"x").unwrap();
        std::fs::write(d.path().join("procexp64.exe"), b"x").unwrap();
        let found = find_in(&["procexp64.exe", "procexp.exe"], &[d.path().to_path_buf()]).unwrap();
        assert_eq!(
            found.file_name().unwrap().to_string_lossy().to_lowercase(),
            "procexp64.exe"
        );
        assert!(find_in(&["nothing.exe"], &[d.path().to_path_buf()]).is_none());
        assert!(find_in(&["procexp.exe"], &[d.path().join("missing")]).is_none());
    }

    #[test]
    fn only_listed_launchable_tools_start() {
        assert!(launch("cmd").unwrap_err().contains("unknown"));
        assert!(launch("smartctl").unwrap_err().contains("command-line"));
    }
}
