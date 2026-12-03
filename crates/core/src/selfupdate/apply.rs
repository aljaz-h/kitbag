//! Replacing a portable copy of Kitbag, safely.
//!
//! Layout inside the program folder while an update is in progress:
//!
//! ```text
//! .kitbag-update/
//!   new/          the unpacked, verified update
//!   backup/       the files that were replaced (the old exe here still runs)
//!   rejected/     new files moved out of the way during a rollback
//!   journal.json  what was planned and how far it got (written atomically)
//!   started       marker the new version writes once it is up
//! ```
//!
//! A running exe on Windows cannot be overwritten but *can* be renamed, so every replaced file
//! is first renamed into `backup/` and the new file renamed into place (same volume, so each
//! step is atomic). The journal records the plan before anything is touched; `recover` reads it
//! after a crash, kill or power cut and puts the old files back. User data (settings, notes,
//! snapshots, reports, audit log, `fixes\`) and existing policy files are never touched.

use super::extract::Extracted;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const STAGE: &str = ".kitbag-update";
const JOURNAL: &str = "journal.json";
const STARTED: &str = "started";
/// How long a new version gets to report that it started. Generous: a first run of a freshly
/// written exe is often scanned by antivirus for a minute or more before it starts.
pub const START_WAIT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, PartialEq)]
pub enum ApplyError {
    /// The program folder can't be written to (needs administrator rights, or is read-only).
    NotWritable(String),
    /// Files that are open in another program.
    InUse(Vec<String>),
    Failed(String),
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApplyError::NotWritable(w) => write!(f, "Kitbag's folder can't be written to ({w}). Restart Kitbag as administrator, or update by hand."),
            ApplyError::InUse(v) => write!(f, "These files are in use: {}. Close the programs using them (another Kitbag window, kb, or a tool such as smartctl) and try again.", v.join(", ")),
            ApplyError::Failed(w) => write!(f, "{w}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Applying,
    Applied,
    Confirmed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    /// Path relative to the program folder, `/` separated.
    pub target: String,
    /// The target existed and was moved to `backup/<target>`.
    pub existed: bool,
    pub new_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Journal {
    pub state: State,
    pub from: String,
    pub to: String,
    pub entries: Vec<Entry>,
    /// Folders this update created, removed again on rollback when empty.
    #[serde(default)]
    pub dirs: Vec<String>,
}

/// One file to install: `from` (relative to `new/`) goes to `target` (relative to the folder).
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub from: String,
    pub target: String,
    pub sha256: String,
}

/// Test hooks. `fail_at` makes the n-th file operation fail (a normal error, so rollback runs);
/// `kill_at` stops dead at the n-th operation like a killed process or power cut would.
#[derive(Debug, Clone, Copy, Default)]
pub struct Hooks {
    pub fail_at: Option<usize>,
    pub kill_at: Option<usize>,
}

fn p(root: &Path, rel: &str) -> PathBuf {
    root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))
}

pub fn stage_dir(app: &Path) -> PathBuf {
    app.join(STAGE)
}

/// The program folder, also when running a backed-up copy from `.kitbag-update/backup`.
pub fn app_dir_for(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    if dir.file_name().map(|n| n == "backup").unwrap_or(false) {
        let up = dir.parent()?;
        if up.file_name().map(|n| n == STAGE).unwrap_or(false) {
            return up.parent().map(Path::to_path_buf);
        }
    }
    Some(dir.to_path_buf())
}

pub fn running_from_backup(exe: &Path) -> bool {
    app_dir_for(exe).map(|a| exe.parent() != Some(a.as_path())).unwrap_or(false)
}

// ---- what to install where --------------------------------------------------------------

/// The existing `kb` executable in `app`: `kb.exe`, or the old versioned `kb-<ver>.exe`.
pub fn find_kb_name(app: &Path) -> Option<String> {
    if app.join("kb.exe").exists() {
        return Some("kb.exe".into());
    }
    let mut found: Vec<String> = std::fs::read_dir(app)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("kb-") && n.to_ascii_lowercase().ends_with(".exe"))
        .collect();
    found.sort();
    found.pop()
}

/// The existing window program in `app`: `kitbag.exe`, or the old versioned `kitbag-<ver>.exe`.
/// Used when `kb` does the update and cannot know what the user may have renamed.
pub fn find_gui_name(app: &Path) -> String {
    if app.join("kitbag.exe").exists() {
        return "kitbag.exe".into();
    }
    let mut found: Vec<String> = std::fs::read_dir(app)
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with("kitbag-") && n.to_ascii_lowercase().ends_with(".exe")).collect())
        .unwrap_or_default();
    found.sort();
    found.pop().unwrap_or_else(|| "kitbag.exe".into())
}

/// Work out where each unpacked file goes. A renamed program keeps its name; files that must not
/// be overwritten are dropped from the plan.
pub fn plan(app: &Path, current_exe_name: &str, files: &[Extracted]) -> Result<Vec<Item>, String> {
    if !files.iter().any(|f| f.rel == "kitbag.exe") {
        return Err("the update does not contain kitbag.exe".into());
    }
    let kb_name = find_kb_name(app).unwrap_or_else(|| "kb.exe".into());
    let mut items = Vec::new();
    for f in files {
        let target = match f.rel.as_str() {
            "kitbag.exe" => current_exe_name.to_string(),
            "kb.exe" => kb_name.clone(),
            other => other.to_string(),
        };
        let lower = target.to_ascii_lowercase();
        let exists = p(app, &target).exists();
        let protected = lower.starts_with(".kitbag-update")
            || lower.starts_with("fixes/")
            || lower == "kitbag.installed"
            || (lower.starts_with("kitbag-") && !lower.ends_with(".exe"));
        let sample_only = lower.starts_with("policy/");
        if protected || (sample_only && exists) {
            continue; // never overwrite user data, settings or an existing policy file
        }
        items.push(Item { from: f.rel.clone(), target, sha256: f.sha256.clone() });
    }
    // Programs last, the running one very last, so a failure leaves the program startable.
    items.sort_by_key(|i| (i.target == current_exe_name, i.target.to_ascii_lowercase().ends_with(".exe")));
    Ok(items)
}

// ---- checks before touching anything ----------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub pid: u32,
    pub path: String,
}

/// Other programs running from this folder (another Kitbag, `kb`, or something under `tools\`).
pub fn others_running(app: &Path) -> Vec<Running> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    let me = std::process::id();
    let root = app.canonicalize().unwrap_or_else(|_| app.to_path_buf());
    let mut v = Vec::new();
    for (pid, proc_) in sys.processes() {
        if pid.as_u32() == me {
            continue;
        }
        if let Some(exe) = proc_.exe() {
            let exe = exe.canonicalize().unwrap_or_else(|_| exe.to_path_buf());
            if exe.starts_with(&root) && !exe.starts_with(root.join(STAGE)) {
                v.push(Running { pid: pid.as_u32(), path: exe.display().to_string() });
            }
        }
    }
    v.sort_by_key(|r| r.pid);
    v
}

pub fn describe_running(app: &Path, r: &[Running]) -> Vec<String> {
    r.iter()
        .map(|x| {
            let rel = Path::new(&x.path).strip_prefix(app.canonicalize().unwrap_or_else(|_| app.to_path_buf())).map(|p| p.display().to_string()).unwrap_or_else(|_| x.path.clone());
            format!("{rel} (process {})", x.pid)
        })
        .collect()
}

/// Can we create files in the program folder?
pub fn check_writable(app: &Path) -> Result<(), ApplyError> {
    let stage = stage_dir(app);
    std::fs::create_dir_all(&stage).map_err(|e| ApplyError::NotWritable(e.to_string()))?;
    let probe = stage.join(format!("probe-{}", std::process::id()));
    std::fs::write(&probe, b"x").map_err(|e| ApplyError::NotWritable(e.to_string()))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

// ---- journal ---------------------------------------------------------------------------

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        io::Write::write_all(&mut f, bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

fn save(app: &Path, j: &Journal) -> io::Result<()> {
    write_atomic(&stage_dir(app).join(JOURNAL), serde_json::to_string_pretty(j).unwrap().as_bytes())
}

pub fn load(app: &Path) -> Option<Journal> {
    serde_json::from_str(&std::fs::read_to_string(stage_dir(app).join(JOURNAL)).ok()?).ok()
}

/// Retry a file operation that fails because antivirus or the indexer has the file open.
fn retry<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut delay = 150u64;
    let mut last = None;
    for _ in 0..7 {
        match op() {
            Ok(v) => return Ok(v),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(e),
            Err(e) => {
                last = Some(e);
                std::thread::sleep(Duration::from_millis(if cfg!(test) { 1 } else { delay }));
                delay = (delay * 2).min(2000);
            }
        }
    }
    Err(last.unwrap())
}

// ---- applying --------------------------------------------------------------------------

/// Move the verified files in `new/` into place. On any failure everything is put back.
pub fn apply(app: &Path, from: &str, to: &str, items: &[Item], hooks: Hooks) -> Result<(), ApplyError> {
    check_writable(app)?;
    let stage = stage_dir(app);
    let (newd, backup) = (stage.join("new"), stage.join("backup"));
    if load(app).is_some() {
        return Err(ApplyError::Failed("an earlier update did not finish; restart Kitbag so it can be tidied up first".into()));
    }
    // Every new file must still match what was verified, right before it goes in.
    for it in items {
        let src = p(&newd, &it.from);
        let sum = std::fs::read(&src).map(|b| format!("{:x}", Sha256::digest(&b))).map_err(|e| ApplyError::Failed(format!("{} is missing from the update: {e}", it.from)))?;
        if sum != it.sha256 {
            return Err(ApplyError::Failed(format!("{} changed after it was checked, so nothing was installed", it.from)));
        }
    }
    let mut journal = Journal {
        state: State::Applying,
        from: from.into(),
        to: to.into(),
        entries: items.iter().map(|i| Entry { target: i.target.clone(), existed: p(app, &i.target).exists(), new_sha256: i.sha256.clone() }).collect(),
        dirs: Vec::new(),
    };
    for it in items {
        let mut d = Path::new(&it.target).parent();
        while let Some(dir) = d {
            if dir.as_os_str().is_empty() {
                break;
            }
            let rel = dir.to_string_lossy().replace('\\', "/");
            if !app.join(dir).exists() && !journal.dirs.contains(&rel) {
                journal.dirs.push(rel);
            }
            d = dir.parent();
        }
    }
    save(app, &journal).map_err(|e| ApplyError::Failed(format!("could not write the update journal: {e}")))?;

    let mut op = 0usize;
    // Test hook: `usize::MAX` means "at the very last operation" (the new program being moved in).
    let total_ops: usize = journal.entries.iter().map(|e| if e.existed { 2 } else { 1 }).sum();
    let kill_at = match hooks.kill_at {
        Some(usize::MAX) => Some(total_ops),
        other => other,
    };
    let step = |op: &mut usize| -> io::Result<()> {
        *op += 1;
        if kill_at == Some(*op) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "KILLED"));
        }
        if hooks.fail_at == Some(*op) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "injected failure"));
        }
        Ok(())
    };
    let result: Result<(), (String, io::Error)> = (|| {
        for (it, e) in items.iter().zip(&journal.entries) {
            let target = p(app, &it.target);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|er| (it.target.clone(), er))?;
            }
            if e.existed {
                let b = p(&backup, &it.target);
                if let Some(parent) = b.parent() {
                    std::fs::create_dir_all(parent).map_err(|er| (it.target.clone(), er))?;
                }
                step(&mut op).map_err(|er| (it.target.clone(), er))?;
                retry(|| std::fs::rename(&target, &b)).map_err(|er| (it.target.clone(), er))?;
            }
            step(&mut op).map_err(|er| (it.target.clone(), er))?;
            retry(|| std::fs::rename(p(&newd, &it.from), &target)).map_err(|er| (it.target.clone(), er))?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            journal.state = State::Applied;
            save(app, &journal).map_err(|e| ApplyError::Failed(format!("could not update the journal: {e}")))?;
            Ok(())
        }
        Err((file, e)) if e.to_string() == "KILLED" => Err(ApplyError::Failed(format!("stopped while replacing {file} (simulated kill)"))),
        Err((file, e)) => {
            let rb = rollback(app);
            let busy = matches!(e.kind(), io::ErrorKind::PermissionDenied) || e.raw_os_error() == Some(32) || e.raw_os_error() == Some(5);
            let tail = match rb {
                Ok(()) => "The previous version was restored.".to_string(),
                Err(re) => format!("Restoring the previous version also failed ({re}); see the recovery steps in the guide."),
            };
            if busy && e.to_string() != "injected failure" {
                Err(ApplyError::InUse(vec![format!("{file} ({e}). {tail}")]))
            } else {
                Err(ApplyError::Failed(format!("could not replace {file}: {e}. {tail}")))
            }
        }
    }
}

/// Put every replaced file back and remove what the update added. Safe to run more than once.
pub fn rollback(app: &Path) -> Result<(), String> {
    let Some(j) = load(app) else { return Ok(()) };
    let stage = stage_dir(app);
    let (backup, rejected) = (stage.join("backup"), stage.join("rejected"));
    let mut problems = Vec::new();
    for e in j.entries.iter().rev() {
        let target = p(app, &e.target);
        let b = p(&backup, &e.target);
        if e.existed {
            if !b.exists() {
                continue; // never moved: the original is still in place
            }
            if target.exists() {
                // New file (possibly running): move it aside rather than delete it.
                let aside = p(&rejected, &e.target);
                if let Some(parent) = aside.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::remove_file(&aside);
                if let Err(er) = retry(|| std::fs::rename(&target, &aside)) {
                    problems.push(format!("{}: {er}", e.target));
                    continue;
                }
            }
            if let Err(er) = retry(|| std::fs::rename(&b, &target)) {
                problems.push(format!("{}: {er}", e.target));
            }
        } else if target.exists() {
            let same = std::fs::read(&target).map(|b| format!("{:x}", Sha256::digest(&b)) == e.new_sha256).unwrap_or(false);
            if same {
                if let Err(er) = retry(|| std::fs::remove_file(&target)) {
                    problems.push(format!("{}: {er}", e.target));
                }
            }
        }
    }
    for d in j.dirs.iter().rev() {
        let _ = std::fs::remove_dir(p(app, d)); // only succeeds when empty
    }
    if problems.is_empty() {
        let _ = std::fs::remove_file(stage.join(JOURNAL));
        let _ = std::fs::remove_dir_all(stage.join("new"));
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

// ---- after a crash, and after the restart ---------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Recovery {
    Nothing,
    /// A half-done update was undone.
    RolledBack(String),
    /// The new version is running for the first time and has confirmed the update.
    Confirmed(String),
    /// Something that needs a person (see the message).
    Problem(String),
}

/// Call at every start. `running` is this program's own version.
pub fn recover(app: &Path, running: &str, from_backup_copy: bool) -> Recovery {
    let Some(j) = load(app) else { return Recovery::Nothing };
    match j.state {
        State::Applying => match rollback(app) {
            Ok(()) => Recovery::RolledBack(format!("An update to {} was interrupted. The previous files were put back.", j.to)),
            Err(e) => Recovery::Problem(format!("An update to {} was interrupted and could not be undone automatically: {e}", j.to)),
        },
        State::Applied if from_backup_copy => match rollback(app) {
            Ok(()) => Recovery::RolledBack(format!("Version {} did not start properly, so the previous version was restored.", j.to)),
            Err(e) => Recovery::Problem(format!("Could not restore the previous version: {e}")),
        },
        State::Applied if running == j.to => {
            let mut j = j;
            j.state = State::Confirmed;
            let _ = save(app, &j);
            let _ = std::fs::write(stage_dir(app).join(STARTED), &j.to);
            Recovery::Confirmed(j.to)
        }
        State::Applied => Recovery::Nothing,
        State::Confirmed => Recovery::Nothing,
    }
}

/// Remove the leftovers of a confirmed update. Files still locked are left for the next start.
pub fn cleanup(app: &Path) {
    let Some(j) = load(app) else {
        // No journal: only leftovers (a failed download or probe) can be here.
        let s = stage_dir(app);
        if s.exists() && !s.join("new").exists() && !s.join("backup").exists() {
            let _ = std::fs::remove_dir_all(&s);
        }
        return;
    };
    if j.state != State::Confirmed {
        return;
    }
    let s = stage_dir(app);
    for d in ["new", "backup", "rejected"] {
        let _ = std::fs::remove_dir_all(s.join(d));
    }
    if !s.join("backup").exists() {
        let _ = std::fs::remove_file(s.join(JOURNAL));
        let _ = std::fs::remove_file(s.join(STARTED));
        let _ = std::fs::remove_dir(&s);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StartOutcome {
    Started,
    /// The new program ended without confirming (a crash).
    Exited(Option<i32>),
    TimedOut,
}

/// Wait for the freshly started new version to confirm itself.
pub fn wait_for_start(app: &Path, to: &str, child: &mut std::process::Child, timeout: Duration) -> StartOutcome {
    let marker = stage_dir(app).join(STARTED);
    let t0 = std::time::Instant::now();
    loop {
        if std::fs::read_to_string(&marker).map(|s| s.trim() == to).unwrap_or(false) {
            return StartOutcome::Started;
        }
        if let Ok(Some(status)) = child.try_wait() {
            // It may have confirmed just before exiting normally.
            if std::fs::read_to_string(&marker).map(|s| s.trim() == to).unwrap_or(false) {
                return StartOutcome::Started;
            }
            return StartOutcome::Exited(status.code());
        }
        if t0.elapsed() >= timeout {
            return StartOutcome::TimedOut;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfupdate::extract::{extract_zip, testzip::make};
    use std::fs;

    fn write(root: &Path, rel: &str, body: &str) {
        let f = p(root, rel);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, body).unwrap();
    }
    fn read(root: &Path, rel: &str) -> String {
        fs::read_to_string(p(root, rel)).unwrap_or_else(|_| "<missing>".into())
    }

    /// An installed old copy with user data, and an unpacked new release.
    fn setup() -> (tempfile::TempDir, Vec<Extracted>) {
        let d = tempfile::tempdir().unwrap();
        let a = d.path();
        write(a, "kitbag.exe", "OLD-GUI");
        write(a, "kb.exe", "OLD-CLI");
        write(a, "README.md", "old readme");
        write(a, "tools/smartctl.exe", "OLD-CTL");
        write(a, "policy/kitbag-policy.json", "ADMIN EDITED");
        write(a, "kitbag-settings.json", "MY SETTINGS");
        write(a, "kitbag-reports/machines/PC/notes.txt", "MY NOTES");
        write(a, "kitbag-reports/machines/PC/snapshots/s1.json", "MY SNAPSHOT");
        write(a, "kitbag-audit/audit.log", "AUDIT");
        write(a, "fixes/fixes.json", "MY FIXES");
        let zip = make(&[
            ("kitbag.exe", b"NEW-GUI"),
            ("kb.exe", b"NEW-CLI"),
            ("README.md", b"new readme"),
            ("tools/smartctl.exe", b"NEW-CTL"),
            ("tools/drivedb.h", b"NEW-DB"),
            ("policy/kitbag-policy.json", b"SAMPLE"),
            ("policy/other-sample.json", b"SAMPLE2"),
            ("kitbag-settings.json", b"MUST NOT OVERWRITE"),
        ]);
        let files = extract_zip(&zip, &stage_dir(a).join("new")).unwrap();
        (d, files)
    }

    fn snapshot(root: &Path) -> Vec<(String, String)> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
            for e in fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                if path.starts_with(stage_dir(root)) {
                    continue;
                }
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    out.push((path.strip_prefix(root).unwrap().display().to_string(), fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let mut v = Vec::new();
        walk(root, root, &mut v);
        v.sort();
        v
    }

    #[test]
    fn replaces_programs_keeps_data_and_existing_policy() {
        let (d, files) = setup();
        let a = d.path();
        let items = plan(a, "kitbag.exe", &files).unwrap();
        assert!(items.iter().all(|i| i.target != "kitbag-settings.json" && i.target != "policy/kitbag-policy.json"));
        apply(a, "0.5.2", "0.6.0", &items, Hooks::default()).unwrap();
        assert_eq!(read(a, "kitbag.exe"), "NEW-GUI");
        assert_eq!(read(a, "kb.exe"), "NEW-CLI");
        assert_eq!(read(a, "tools/smartctl.exe"), "NEW-CTL");
        assert_eq!(read(a, "tools/drivedb.h"), "NEW-DB");
        assert_eq!(read(a, "policy/kitbag-policy.json"), "ADMIN EDITED", "an existing policy file is never overwritten");
        assert_eq!(read(a, "policy/other-sample.json"), "SAMPLE2", "a missing sample is added");
        assert_eq!(read(a, "kitbag-settings.json"), "MY SETTINGS");
        assert_eq!(read(a, "kitbag-reports/machines/PC/notes.txt"), "MY NOTES");
        assert_eq!(read(a, "kitbag-reports/machines/PC/snapshots/s1.json"), "MY SNAPSHOT");
        assert_eq!(read(a, "kitbag-audit/audit.log"), "AUDIT");
        assert_eq!(read(a, "fixes/fixes.json"), "MY FIXES");
        assert_eq!(read(&stage_dir(a).join("backup"), "kitbag.exe"), "OLD-GUI", "the old program is kept as a backup");
        assert_eq!(load(a).unwrap().state, State::Applied);
    }

    #[test]
    fn a_renamed_program_keeps_its_name() {
        let (d, files) = setup();
        let a = d.path();
        fs::rename(a.join("kitbag.exe"), a.join("IT-Tool.exe")).unwrap();
        fs::rename(a.join("kb.exe"), a.join("kb-0.5.2.exe")).unwrap();
        let items = plan(a, "IT-Tool.exe", &files).unwrap();
        apply(a, "0.5.2", "0.6.0", &items, Hooks::default()).unwrap();
        assert_eq!(read(a, "IT-Tool.exe"), "NEW-GUI");
        assert_eq!(read(a, "kb-0.5.2.exe"), "NEW-CLI");
        assert!(!a.join("kitbag.exe").exists() && !a.join("kb.exe").exists());
    }

    #[test]
    fn a_failure_halfway_restores_everything_exactly() {
        for fail_at in 1..=14 {
            let (d, files) = setup();
            let a = d.path();
            let before = snapshot(a);
            let items = plan(a, "kitbag.exe", &files).unwrap();
            let r = apply(a, "0.5.2", "0.6.0", &items, Hooks { fail_at: Some(fail_at), kill_at: None });
            if r.is_ok() {
                continue; // fewer operations than fail_at
            }
            assert_eq!(snapshot(a), before, "fail_at={fail_at}: files differ after rollback");
            assert!(load(a).is_none(), "journal should be gone after a rollback");
        }
    }

    #[test]
    fn a_kill_halfway_is_recovered_on_next_start() {
        for kill_at in 1..=14 {
            let (d, files) = setup();
            let a = d.path();
            let before = snapshot(a);
            let items = plan(a, "kitbag.exe", &files).unwrap();
            if apply(a, "0.5.2", "0.6.0", &items, Hooks { fail_at: None, kill_at: Some(kill_at) }).is_ok() {
                continue;
            }
            assert_eq!(load(a).unwrap().state, State::Applying, "kill_at={kill_at}");
            match recover(a, "0.5.2", false) {
                Recovery::RolledBack(_) => {}
                other => panic!("kill_at={kill_at}: {other:?}"),
            }
            assert_eq!(snapshot(a), before, "kill_at={kill_at}: files differ after recovery");
        }
    }

    #[test]
    fn recovery_works_from_the_backup_copy_when_the_exe_is_missing() {
        // Killed after the old exe was moved to backup but before the new one went in.
        let (d, files) = setup();
        let a = d.path();
        let before = snapshot(a);
        let items = plan(a, "kitbag.exe", &files).unwrap();
        // The exe is the last item: kill between its two renames (operations are 2 per replaced
        // file, 1 per added file).
        let total: usize = items.iter().map(|i| if a.join(&i.target).exists() { 2 } else { 1 }).sum();
        let _ = apply(a, "0.5.2", "0.6.0", &items, Hooks { fail_at: None, kill_at: Some(total) });
        assert!(!a.join("kitbag.exe").exists(), "the exe is missing, as after a power cut");
        let exe_in_backup = stage_dir(a).join("backup").join("kitbag.exe");
        assert!(exe_in_backup.exists());
        assert_eq!(app_dir_for(&exe_in_backup).unwrap(), a);
        assert!(running_from_backup(&exe_in_backup));
        assert!(matches!(recover(a, "0.5.2", true), Recovery::RolledBack(_)));
        assert_eq!(snapshot(a), before);
    }

    #[test]
    fn new_version_confirms_then_cleanup_removes_leftovers() {
        let (d, files) = setup();
        let a = d.path();
        let items = plan(a, "kitbag.exe", &files).unwrap();
        apply(a, "0.5.2", "0.6.0", &items, Hooks::default()).unwrap();
        assert_eq!(recover(a, "0.5.2", false), Recovery::Nothing, "the old version must not confirm");
        assert_eq!(recover(a, "0.6.0", false), Recovery::Confirmed("0.6.0".into()));
        assert_eq!(fs::read_to_string(stage_dir(a).join("started")).unwrap(), "0.6.0");
        cleanup(a);
        assert!(!stage_dir(a).exists(), "temporary files are removed after the restart");
        assert_eq!(read(a, "kitbag.exe"), "NEW-GUI");
    }

    #[test]
    fn unconfirmed_update_can_be_rolled_back_from_the_old_copy() {
        let (d, files) = setup();
        let a = d.path();
        let before = snapshot(a);
        let items = plan(a, "kitbag.exe", &files).unwrap();
        apply(a, "0.5.2", "0.6.0", &items, Hooks::default()).unwrap();
        assert!(matches!(recover(a, "0.5.2", true), Recovery::RolledBack(_)));
        assert_eq!(snapshot(a), before);
    }

    #[test]
    fn a_file_changed_after_checking_stops_the_install() {
        let (d, files) = setup();
        let a = d.path();
        let before = snapshot(a);
        let items = plan(a, "kitbag.exe", &files).unwrap();
        fs::write(stage_dir(a).join("new").join("kb.exe"), "TAMPERED").unwrap();
        let e = apply(a, "0.5.2", "0.6.0", &items, Hooks::default()).unwrap_err();
        assert!(e.to_string().contains("changed after it was checked"), "{e}");
        assert_eq!(snapshot(a), before);
    }

    #[test]
    fn unwritable_folder_is_reported_for_an_administrator_retry() {
        let d = tempfile::tempdir().unwrap();
        // The stage path is occupied by a file, so nothing can be created there.
        fs::write(d.path().join(STAGE), "blocker").unwrap();
        assert!(matches!(check_writable(d.path()), Err(ApplyError::NotWritable(_))));
    }

    #[test]
    fn update_without_the_program_is_rejected() {
        let d = tempfile::tempdir().unwrap();
        assert!(plan(d.path(), "kitbag.exe", &[]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn other_programs_in_the_folder_are_found() {
        let d = tempfile::tempdir().unwrap();
        assert!(others_running(d.path()).is_empty());
        // A copy of a real program running from inside the folder.
        let sleep = which_sleep();
        let target = d.path().join("tools").join("sleeper");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(&sleep, &target).unwrap();
        let mut child = std::process::Command::new(&target).args(["-c", "sleep 5; true"]).spawn().unwrap();
        let mut found = Vec::new();
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(100));
            found = others_running(d.path());
            if !found.is_empty() {
                break;
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(describe_running(d.path(), &found)[0].contains("sleeper"));
    }

    #[cfg(unix)]
    fn which_sleep() -> PathBuf {
        // A shell is used because some distributions ship `sleep` as a multi-call binary that
        // does nothing when copied under another name.
        for c in ["/bin/sh", "/usr/bin/sh"] {
            if Path::new(c).exists() {
                return c.into();
            }
        }
        panic!("no shell binary");
    }

    #[test]
    fn leftovers_without_a_journal_are_cleaned() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(stage_dir(d.path())).unwrap();
        fs::write(stage_dir(d.path()).join("probe-1"), "x").unwrap();
        cleanup(d.path());
        assert!(!stage_dir(d.path()).exists());
    }
}
