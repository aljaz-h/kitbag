//! Disk tools: volumes, space analysis, file finders, duplicates, cleanup,
//! speed test and read-error scan. Everything long-running takes a `Progress`
//! so a UI can show counters and cancel.

use serde::Serialize;
use sha2::{Digest, Sha256};
use sysinfo::{DiskKind, Disks};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------- progress

/// Shared between a worker and the UI: live counters plus a cancel flag.
#[derive(Default)]
pub struct Progress {
    cancel: AtomicBool,
    items: AtomicU64,
    bytes: AtomicU64,
    skipped: AtomicU64,
}

impl Progress {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn items(&self) -> u64 {
        self.items.load(Ordering::Relaxed)
    }
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
    /// Folders that could not be opened (no access, in use) and were left out of the results.
    pub fn skipped(&self) -> u64 {
        self.skipped.load(Ordering::Relaxed)
    }
    pub(crate) fn skip(&self) {
        self.skipped.fetch_add(1, Ordering::Relaxed);
    }
    pub(crate) fn tick(&self, bytes: u64) {
        self.items.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }
    pub(crate) fn add_bytes(&self, bytes: u64) {
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }
}

/// Walk everything under `root`, skipping symlinks/junctions (avoids loops and
/// double counting). The callback gets each entry and whether it is a directory.
pub(crate) fn walk_entries(root: &Path, p: &Progress, f: &mut dyn FnMut(&fs::DirEntry, bool)) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if p.is_cancelled() {
            return;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            p.skip();
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
                f(&e, true);
            } else if ft.is_file() {
                f(&e, false);
            }
        }
    }
}

// ---------------------------------------------------------------- volumes

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warn,
    Critical,
}

#[derive(Debug, Clone, Serialize)]
pub struct VolumeInfo {
    pub name: String,
    pub mount: String,
    pub fs: String,
    pub kind: String,
    pub removable: bool,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub percent_free: f32,
    pub level: Level,
}

/// Under 10% free is a warning, under 5% is critical.
pub fn volume_level(percent_free: f32) -> Level {
    if percent_free < 5.0 {
        Level::Critical
    } else if percent_free < 10.0 {
        Level::Warn
    } else {
        Level::Ok
    }
}

pub fn volumes() -> Vec<VolumeInfo> {
    let disks = Disks::new_with_refreshed_list();
    let mut out: Vec<VolumeInfo> = disks
        .iter()
        .filter(|d| d.total_space() > 0)
        .map(|d| {
            let total = d.total_space();
            let free = d.available_space();
            let pct = free as f32 / total as f32 * 100.0;
            VolumeInfo {
                name: d.name().to_string_lossy().into_owned(),
                mount: d.mount_point().to_string_lossy().into_owned(),
                fs: d.file_system().to_string_lossy().into_owned(),
                kind: match d.kind() {
                    DiskKind::SSD => "SSD",
                    DiskKind::HDD => "HDD",
                    _ => "Unknown",
                }
                .into(),
                removable: d.is_removable(),
                total_bytes: total,
                free_bytes: free,
                percent_free: pct,
                level: volume_level(pct),
            }
        })
        .collect();
    out.sort_by(|a, b| a.mount.cmp(&b.mount));
    out
}

// ---------------------------------------------------------------- space tree

#[derive(Debug, Clone, Serialize)]
pub struct DirNode {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub files: u64,
    pub children: Vec<DirNode>,
}

const MAX_CHILDREN_KEPT: usize = 200;

/// Size of every readable folder under `root`. Only the top `max_depth` levels (and the
/// 200 biggest children per folder) are kept for display, but hidden levels still count
/// toward the totals. Folders that cannot be opened (access denied, e.g. System Volume
/// Information) are skipped and counted in `Progress::skipped`, so a scan of a whole
/// drive can total less than the drive's used space.
pub fn scan_tree(root: &Path, max_depth: usize, p: &Progress) -> DirNode {
    scan_node(root, 0, max_depth, p)
}

fn scan_node(path: &Path, depth: usize, max_depth: usize, p: &Progress) -> DirNode {
    let mut node = DirNode {
        name: path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string()),
        path: path.to_path_buf(),
        size: 0,
        files: 0,
        children: vec![],
    };
    if p.is_cancelled() {
        return node;
    }
    let Ok(rd) = fs::read_dir(path) else {
        p.skip();
        return node;
    };
    let mut subdirs = Vec::new();
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            subdirs.push(e.path());
        } else if ft.is_file() {
            if let Ok(md) = e.metadata() {
                node.size += md.len();
                node.files += 1;
                p.tick(md.len());
            }
        }
    }
    let kids: Vec<DirNode> = if depth == 0 && subdirs.len() > 1 {
        scan_parallel(&subdirs, max_depth, p)
    } else {
        subdirs.iter().map(|d| scan_node(d, depth + 1, max_depth, p)).collect()
    };
    for k in kids {
        node.size += k.size;
        node.files += k.files;
        if depth < max_depth {
            node.children.push(k);
        }
    }
    node.children.sort_by(|a, b| b.size.cmp(&a.size));
    node.children.truncate(MAX_CHILDREN_KEPT);
    node
}

/// Scan the top-level folders on a few threads (big win on SSDs).
fn scan_parallel(subdirs: &[PathBuf], max_depth: usize, p: &Progress) -> Vec<DirNode> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::with_capacity(subdirs.len()));
    let workers = subdirs.len().min(8);
    thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= subdirs.len() {
                    break;
                }
                let n = scan_node(&subdirs[i], 1, max_depth, p);
                results.lock().unwrap().push(n);
            });
        }
    });
    results.into_inner().unwrap()
}

// ---------------------------------------------------------------- file finders

#[derive(Debug, Clone, Default)]
pub struct FileFilter {
    pub min_size: u64,
    pub older_than_days: Option<u64>,
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FoundFile {
    pub path: String,
    pub size: u64,
    pub age_days: Option<u64>,
}

/// The `top_n` biggest files matching the filter. Covers both "large files" and
/// "old files" (set `older_than_days`).
pub fn find_files(root: &Path, filter: &FileFilter, top_n: usize, p: &Progress) -> Vec<FoundFile> {
    let now = SystemTime::now();
    let ext = filter
        .extension
        .as_ref()
        .map(|e| e.trim().trim_start_matches('.').to_lowercase())
        .filter(|e| !e.is_empty());
    let mut heap: BinaryHeap<Reverse<(u64, PathBuf, Option<u64>)>> = BinaryHeap::new();
    walk_entries(root, p, &mut |e, is_dir| {
        if is_dir {
            return;
        }
        let Ok(md) = e.metadata() else { return };
        let size = md.len();
        p.tick(size);
        if size < filter.min_size {
            return;
        }
        if let Some(x) = &ext {
            let ok = e
                .path()
                .extension()
                .map(|s| s.to_string_lossy().to_lowercase() == *x)
                .unwrap_or(false);
            if !ok {
                return;
            }
        }
        let age = md
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .map(|d| d.as_secs() / 86400);
        if let Some(days) = filter.older_than_days {
            match age {
                Some(a) if a >= days => {}
                _ => return,
            }
        }
        heap.push(Reverse((size, e.path(), age)));
        if heap.len() > top_n {
            heap.pop();
        }
    });
    let mut v: Vec<(u64, PathBuf, Option<u64>)> = heap.into_iter().map(|Reverse(t)| t).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter()
        .map(|(size, path, age_days)| FoundFile {
            path: path.display().to_string(),
            size,
            age_days,
        })
        .collect()
}

/// Folders that contain nothing but (nested) empty folders. Only the top-most
/// empty folder of each empty branch is reported.
pub fn find_empty_dirs(root: &Path, p: &Progress) -> Vec<String> {
    fn rec(dir: &Path, out: &mut Vec<String>, p: &Progress) -> bool {
        let Ok(rd) = fs::read_dir(dir) else { return false };
        let mut non_empty = false;
        let mut empty_children = Vec::new();
        for e in rd.flatten() {
            if p.is_cancelled() {
                return false;
            }
            match e.file_type() {
                Ok(ft) if ft.is_dir() && !ft.is_symlink() => {
                    p.tick(0);
                    if rec(&e.path(), out, p) {
                        empty_children.push(e.path());
                    } else {
                        non_empty = true;
                    }
                }
                _ => non_empty = true,
            }
        }
        if non_empty {
            out.extend(empty_children.into_iter().map(|c| c.display().to_string()));
            false
        } else {
            true
        }
    }
    let mut out = Vec::new();
    // The root itself is never reported, only what is inside it.
    let was_empty = rec(root, &mut out, p);
    let _ = was_empty;
    out.sort();
    out
}

/// Paths longer than `limit` characters (260 is the classic Windows MAX_PATH).
pub fn find_long_paths(root: &Path, limit: usize, p: &Progress) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    walk_entries(root, p, &mut |e, _| {
        p.tick(0);
        let path = e.path();
        let len = path.to_string_lossy().chars().count();
        if len > limit {
            out.push((len, path.display().to_string()));
        }
    });
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out
}

// ---------------------------------------------------------------- duplicates

#[derive(Debug, Clone, Serialize)]
pub struct DupGroup {
    pub size: u64,
    pub paths: Vec<String>,
    /// Bytes you would get back by keeping one copy.
    pub wasted: u64,
}

fn hash_prefix(path: &Path, limit: Option<u64>, p: &Progress) -> io::Result<String> {
    let f = File::open(path)?;
    let mut r: Box<dyn Read> = match limit {
        Some(n) => Box::new(f.take(n)),
        None => Box::new(f),
    };
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if p.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        p.add_bytes(n as u64);
    }
    Ok(format!("{:x}", h.finalize()))
}

/// Same size -> same first 64 KB -> same full hash. Only likely matches are fully read.
pub fn find_duplicates(root: &Path, min_size: u64, p: &Progress) -> Vec<DupGroup> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    walk_entries(root, p, &mut |e, is_dir| {
        if is_dir {
            return;
        }
        if let Ok(md) = e.metadata() {
            p.tick(0);
            let s = md.len();
            if s > 0 && s >= min_size {
                by_size.entry(s).or_default().push(e.path());
            }
        }
    });
    let mut groups = Vec::new();
    for (size, paths) in by_size.into_iter().filter(|(_, v)| v.len() > 1) {
        if p.is_cancelled() {
            break;
        }
        let mut by_prefix: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for path in paths {
            if let Ok(h) = hash_prefix(&path, Some(64 * 1024), p) {
                by_prefix.entry(h).or_default().push(path);
            }
        }
        for same in by_prefix.into_values().filter(|v| v.len() > 1) {
            let mut by_full: HashMap<String, Vec<PathBuf>> = HashMap::new();
            for path in same {
                if let Ok(h) = hash_prefix(&path, None, p) {
                    by_full.entry(h).or_default().push(path);
                }
            }
            for dups in by_full.into_values().filter(|v| v.len() > 1) {
                let mut paths: Vec<String> = dups.iter().map(|d| d.display().to_string()).collect();
                paths.sort();
                groups.push(DupGroup {
                    size,
                    wasted: size * (paths.len() as u64 - 1),
                    paths,
                });
            }
        }
    }
    groups.sort_by(|a, b| b.wasted.cmp(&a.wasted));
    groups
}

// ---------------------------------------------------------------- cleanup

#[derive(Debug, Clone)]
pub struct CleanupTarget {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
pub struct CleanupStats {
    pub files: u64,
    pub bytes: u64,
    /// Files that could not be removed (in use, no permission) - skipped, not fatal.
    pub errors: u64,
}

impl CleanupStats {
    fn add(&mut self, o: CleanupStats) {
        self.files += o.files;
        self.bytes += o.bytes;
        self.errors += o.errors;
    }
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| !p.as_os_str().is_empty())
}

#[cfg(windows)]
fn sub_dir(base: &Option<PathBuf>, rel: &str) -> Option<PathBuf> {
    base.as_ref().map(|b| b.join(rel)).filter(|p| p.is_dir())
}

/// Sub-folders of `dir` whose name passes `keep` (browser profiles).
#[cfg(windows)]
fn profile_dirs(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.path().is_dir() && keep(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

/// Known safe-to-clear locations. Only folders that exist are returned.
pub fn cleanup_targets() -> Vec<CleanupTarget> {
    let mut t: Vec<CleanupTarget> = Vec::new();
    let mut add = |id, name, description, paths: Vec<Option<PathBuf>>| {
        let paths: Vec<PathBuf> = paths.into_iter().flatten().filter(|p| p.is_dir()).collect();
        if !paths.is_empty() {
            t.push(CleanupTarget { id, name, description, paths });
        }
    };
    #[cfg(windows)]
    {
        let local = env_path("LOCALAPPDATA");
        let windir = env_path("SystemRoot");
        let pdata = env_path("ProgramData");
        let sub = |base: &Option<PathBuf>, rel: &str| base.as_ref().map(|b| b.join(rel));
        add(
            "user-temp",
            "User temp files",
            "Temporary files of the current user (%TEMP%).",
            vec![Some(std::env::temp_dir())],
        );
        add(
            "win-temp",
            "Windows temp",
            "System-wide temp folder. Needs administrator rights.",
            vec![sub(&windir, "Temp")],
        );
        add(
            "win-update",
            "Windows Update download cache",
            "Already-installed update downloads. Needs administrator rights.",
            vec![sub(&windir, "SoftwareDistribution\\Download")],
        );
        add(
            "crash-dumps",
            "Crash dumps",
            "Application and system crash dump files.",
            vec![sub(&local, "CrashDumps"), sub(&windir, "Minidump")],
        );
        add(
            "wer",
            "Windows Error Reporting",
            "Queued and archived error reports.",
            vec![sub(&pdata, "Microsoft\\Windows\\WER")],
        );
        // Every Chrome / Edge profile (Default, Profile 1, ...) and every Firefox profile.
        let mut browser: Vec<Option<PathBuf>> = Vec::new();
        for (user_data, sub) in [
            ("Google\\Chrome\\User Data", "Cache\\Cache_Data"),
            ("Microsoft\\Edge\\User Data", "Cache\\Cache_Data"),
        ] {
            if let Some(base) = sub_dir(&local, user_data) {
                for profile in profile_dirs(&base, |n| n == "Default" || n.starts_with("Profile "))
                {
                    for cache in [sub, "Code Cache", "GPUCache"] {
                        browser.push(Some(profile.join(cache)));
                    }
                }
            }
        }
        if let Some(base) = sub_dir(&local, "Mozilla\\Firefox\\Profiles") {
            for profile in profile_dirs(&base, |_| true) {
                browser.push(Some(profile.join("cache2")));
            }
        }
        add("browser-cache", "Browser caches (Chrome, Edge, Firefox)", "Cached web content for every browser profile. Close the browsers first. Saved passwords, bookmarks and history are not touched.", browser);
        let roaming = env_path("APPDATA");
        let mut teams: Vec<Option<PathBuf>> =
            ["Cache", "blob_storage", "GPUCache", "Code Cache", "tmp"]
                .iter()
                .map(|c| sub(&roaming, &format!("Microsoft\\Teams\\{c}")))
                .collect();
        teams.extend(["Cache", "Code Cache", "GPUCache"].iter().map(|c| sub(&local, &format!("Packages\\MSTeams_8wekyb3d8bbwe\\LocalCache\\Microsoft\\MSTeams\\EBWebView\\Default\\{c}"))));
        add("teams-cache", "Microsoft Teams cache", "Cached data of the Teams app. Quit Teams first. Fixes a Teams that will not load or shows old content; it signs in again by itself.", teams);
        add("outlook-temp", "Outlook attachment temp folder", "Copies of attachments opened from Outlook. Close Outlook first. Fixes attachments that will not open.", vec![sub(&local, "Microsoft\\Windows\\INetCache\\Content.Outlook")]);
    }
    #[cfg(not(windows))]
    {
        let home = env_path("HOME");
        add("thumbnails", "Thumbnail cache", "Cached image thumbnails.", vec![home.as_ref().map(|h| h.join(".cache/thumbnails"))]);
    }
    t
}

/// Count (and optionally delete) the *contents* of a folder. The folder itself,
/// symlinks, and anything that cannot be removed are left alone.
pub fn clean_dir_contents(dir: &Path, delete: bool, p: &Progress) -> CleanupStats {
    let mut stats = CleanupStats::default();
    // Never touch a filesystem root or a symlinked folder.
    if dir.parent().is_none() {
        return stats;
    }
    if fs::symlink_metadata(dir).map(|m| m.file_type().is_symlink()).unwrap_or(true) {
        return stats;
    }
    let Ok(rd) = fs::read_dir(dir) else { return stats };
    for e in rd.flatten() {
        if p.is_cancelled() {
            break;
        }
        let Ok(ft) = e.file_type() else { continue };
        let path = e.path();
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            stats.add(clean_dir_contents(&path, delete, p));
            if delete {
                let _ = fs::remove_dir(&path); // only succeeds if now empty
            }
        } else if ft.is_file() {
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            if delete {
                match fs::remove_file(&path) {
                    Ok(()) => {
                        stats.files += 1;
                        stats.bytes += size;
                        p.tick(size);
                    }
                    Err(_) => stats.errors += 1,
                }
            } else {
                stats.files += 1;
                stats.bytes += size;
                p.tick(size);
            }
        }
    }
    stats
}

pub fn measure_target(t: &CleanupTarget, p: &Progress) -> CleanupStats {
    let mut s = CleanupStats::default();
    for d in &t.paths {
        s.add(clean_dir_contents(d, false, p));
    }
    s
}

pub fn clean_target(t: &CleanupTarget, p: &Progress) -> CleanupStats {
    // Gate and audit live here, not in the window, so the command line obeys them too.
    if crate::policy::require_changes_allowed(&format!("cleanup: {}", t.name)).is_err() {
        return CleanupStats { files: 0, bytes: 0, errors: 1 };
    }
    crate::audit::record("cleanup", t.name, "started");
    let mut s = CleanupStats::default();
    for d in &t.paths {
        s.add(clean_dir_contents(d, true, p));
    }
    crate::audit::record("cleanup", t.name, &format!("done: {} files, {} bytes freed, {} skipped", s.files, s.bytes, s.errors));
    s
}

// ---------------------------------------------------------------- speed test

#[derive(Debug, Clone, Serialize)]
pub struct SpeedResult {
    pub dir: String,
    pub size_mb: u64,
    pub write_mb_s: f64,
    pub read_mb_s: f64,
    pub rand_read_4k_iops: f64,
    pub note: String,
}

fn fill_random(buf: &mut [u8], state: &mut u64) {
    for c in buf.chunks_exact_mut(8) {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        c.copy_from_slice(&state.to_le_bytes());
    }
}

/// Sequential write/read of a temp file plus 4 KB random reads in `dir`.
/// The temp file is always removed. Reads are likely served partly from the OS
/// cache, so treat the read figures as upper bounds.
pub fn speed_test(dir: &Path, size_mb: u64, p: &Progress) -> Result<SpeedResult, String> {
    let size_mb = size_mb.clamp(16, 4096);
    let path = dir.join("kitbag_speedtest.tmp");
    let r = run_speed(&path, size_mb, p);
    let _ = fs::remove_file(&path);
    let (w, rd, iops) = r?;
    Ok(SpeedResult {
        dir: dir.display().to_string(),
        size_mb,
        write_mb_s: w,
        read_mb_s: rd,
        rand_read_4k_iops: iops,
        note: "Write is flushed to disk. Read speeds may be inflated by the OS cache.".into(),
    })
}

fn run_speed(path: &Path, size_mb: u64, p: &Progress) -> Result<(f64, f64, f64), String> {
    const CH: usize = 1 << 20;
    let err = |e: io::Error| e.to_string();
    let mut state: u64 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
        | 1;
    let mut buf = vec![0u8; CH];

    let mut f = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let t = Instant::now();
    for _ in 0..size_mb {
        if p.is_cancelled() {
            return Err("cancelled".into());
        }
        fill_random(&mut buf, &mut state);
        f.write_all(&buf).map_err(err)?;
        p.add_bytes(CH as u64);
    }
    f.sync_all().map_err(err)?;
    let write = size_mb as f64 / t.elapsed().as_secs_f64().max(1e-6);
    drop(f);

    let mut f = File::open(path).map_err(err)?;
    let t = Instant::now();
    let mut total = 0u64;
    loop {
        if p.is_cancelled() {
            return Err("cancelled".into());
        }
        let n = f.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        p.add_bytes(n as u64);
    }
    let read = total as f64 / 1_048_576.0 / t.elapsed().as_secs_f64().max(1e-6);

    let blocks = (size_mb * 1_048_576 / 4096).max(1);
    let mut small = [0u8; 4096];
    let reads = 2000u32;
    let t = Instant::now();
    for _ in 0..reads {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        f.seek(SeekFrom::Start((state % blocks) * 4096)).map_err(err)?;
        f.read_exact(&mut small).map_err(err)?;
    }
    let iops = reads as f64 / t.elapsed().as_secs_f64().max(1e-6);
    Ok((write, read, iops))
}

// ---------------------------------------------------------------- read-error scan

#[derive(Debug, Clone, Serialize)]
pub struct ReadIssue {
    pub path: String,
    pub offset: u64,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ReadScanReport {
    pub files: u64,
    pub bytes: u64,
    pub errors: Vec<ReadIssue>,
    pub slow: Vec<ReadIssue>,
    pub cancelled: bool,
}

const MAX_ISSUES: usize = 200;

/// Read every file under `root` (or one file) start to finish and report files
/// that fail to read or read very slowly. It is read-only, and it finds
/// unreadable files; it is not a raw sector scan.
pub fn read_scan(root: &Path, slow_ms: u64, p: &Progress) -> ReadScanReport {
    let mut rep = ReadScanReport::default();
    let mut buf = vec![0u8; 1 << 20];
    let mut scan_file = |path: &Path, rep: &mut ReadScanReport| {
        let mut f = match File::open(path) {
            Ok(f) => f,
            Err(e) => {
                if rep.errors.len() < MAX_ISSUES {
                    rep.errors.push(ReadIssue { path: path.display().to_string(), offset: 0, detail: e.to_string() });
                }
                return;
            }
        };
        rep.files += 1;
        p.tick(0);
        let mut offset = 0u64;
        loop {
            if p.is_cancelled() {
                return;
            }
            let t = Instant::now();
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let ms = t.elapsed().as_millis() as u64;
                    if ms >= slow_ms && rep.slow.len() < MAX_ISSUES {
                        rep.slow.push(ReadIssue {
                            path: path.display().to_string(),
                            offset,
                            detail: format!("1 MB block took {ms} ms"),
                        });
                    }
                    offset += n as u64;
                    rep.bytes += n as u64;
                    p.add_bytes(n as u64);
                }
                Err(e) => {
                    if rep.errors.len() < MAX_ISSUES {
                        rep.errors.push(ReadIssue { path: path.display().to_string(), offset, detail: e.to_string() });
                    }
                    break;
                }
            }
        }
    };
    if root.is_file() {
        scan_file(root, &mut rep);
    } else {
        walk_entries(root, p, &mut |e, is_dir| {
            if !is_dir {
                scan_file(&e.path(), &mut rep);
            }
        });
    }
    rep.cancelled = p.is_cancelled();
    rep
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn tree_sizes_add_up() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("a/big.bin"), &[0u8; 5000]);
        write(&d.path().join("a/b/small.bin"), &[0u8; 100]);
        write(&d.path().join("c/x.bin"), &[0u8; 300]);
        write(&d.path().join("root.bin"), &[0u8; 7]);
        let t = scan_tree(d.path(), 3, &Progress::new());
        assert_eq!(t.size, 5407);
        assert_eq!(t.files, 4);
        assert_eq!(t.children[0].name, "a"); // biggest first
        assert_eq!(t.children[0].size, 5100);
        assert_eq!(t.children[0].children[0].name, "b");
    }

    #[test]
    fn unreadable_folders_are_counted_not_hidden() {
        let p = Progress::new();
        let t = scan_tree(Path::new("/definitely/not/here"), 2, &p);
        assert_eq!(t.size, 0);
        assert_eq!(p.skipped(), 1);
        let p = Progress::new();
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("a/f.bin"), &[0u8; 10]);
        scan_tree(d.path(), 2, &p);
        assert_eq!(p.skipped(), 0);
    }

    #[test]
    fn depth_limit_keeps_totals() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("a/b/c/f.bin"), &[0u8; 1000]);
        let t = scan_tree(d.path(), 1, &Progress::new());
        assert_eq!(t.size, 1000);
        assert_eq!(t.children[0].size, 1000);
        assert!(t.children[0].children.is_empty());
    }

    #[test]
    fn finds_large_and_by_extension() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("one.iso"), &[0u8; 3000]);
        write(&d.path().join("two.log"), &[0u8; 2000]);
        write(&d.path().join("sub/three.iso"), &[0u8; 1000]);
        let p = Progress::new();
        let all = find_files(d.path(), &FileFilter::default(), 2, &p);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].size, 3000);
        let iso = find_files(d.path(), &FileFilter { extension: Some(".ISO".into()), ..Default::default() }, 10, &p);
        assert_eq!(iso.len(), 2);
        let big = find_files(d.path(), &FileFilter { min_size: 2500, ..Default::default() }, 10, &p);
        assert_eq!(big.len(), 1);
        // Brand-new files are not "older than 30 days".
        let old = find_files(d.path(), &FileFilter { older_than_days: Some(30), ..Default::default() }, 10, &p);
        assert!(old.is_empty());
    }

    #[test]
    fn duplicates_need_identical_content() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("a.bin"), &[1u8; 4000]);
        write(&d.path().join("sub/copy.bin"), &[1u8; 4000]);
        write(&d.path().join("sub/copy2.bin"), &[1u8; 4000]);
        // Same size, different content: must NOT be grouped.
        let mut other = vec![1u8; 4000];
        other[3999] = 2;
        write(&d.path().join("lookalike.bin"), &other);
        write(&d.path().join("unique.bin"), &[9u8; 123]);
        let g = find_duplicates(d.path(), 0, &Progress::new());
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].paths.len(), 3);
        assert_eq!(g[0].wasted, 8000);
    }

    #[test]
    fn duplicates_that_differ_after_the_prefix() {
        let d = tempfile::tempdir().unwrap();
        let mut a = vec![5u8; 200_000];
        let mut b = a.clone();
        a[150_000] = 1;
        b[150_000] = 2;
        write(&d.path().join("a.bin"), &a);
        write(&d.path().join("b.bin"), &b);
        assert!(find_duplicates(d.path(), 0, &Progress::new()).is_empty());
    }

    #[test]
    fn empty_dirs_report_topmost_only() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("empty/inner/deeper")).unwrap();
        fs::create_dir_all(d.path().join("full/emptychild")).unwrap();
        write(&d.path().join("full/file.txt"), b"x");
        let e = find_empty_dirs(d.path(), &Progress::new());
        assert_eq!(e.len(), 2);
        assert!(e.iter().any(|p| p.ends_with("empty")));
        assert!(e.iter().any(|p| p.ends_with("emptychild")));
        assert!(!e.iter().any(|p| p.ends_with("inner")));
    }

    #[test]
    fn long_paths_found() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("short.txt"), b"x");
        write(&d.path().join(format!("{}.txt", "n".repeat(60))), b"x");
        let found = find_long_paths(d.path(), d.path().to_string_lossy().chars().count() + 30, &Progress::new());
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn cleanup_dry_run_then_delete() {
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("cache");
        write(&target.join("a.tmp"), &[0u8; 100]);
        write(&target.join("nested/b.tmp"), &[0u8; 50]);
        let p = Progress::new();
        let dry = clean_dir_contents(&target, false, &p);
        assert_eq!((dry.files, dry.bytes), (2, 150));
        assert!(target.join("a.tmp").exists(), "dry run must not delete");
        let real = clean_dir_contents(&target, true, &p);
        assert_eq!((real.files, real.bytes, real.errors), (2, 150, 0));
        assert!(target.exists(), "the folder itself is kept");
        assert!(!target.join("a.tmp").exists());
        assert!(!target.join("nested").exists(), "emptied subfolders are removed");
    }

    #[test]
    fn cleanup_refuses_filesystem_root() {
        let root = if cfg!(windows) { Path::new("C:\\") } else { Path::new("/") };
        let s = clean_dir_contents(root, true, &Progress::new());
        assert_eq!(s, CleanupStats::default());
    }

    #[cfg(unix)]
    #[test]
    fn cleanup_does_not_follow_symlinks() {
        let d = tempfile::tempdir().unwrap();
        let outside = d.path().join("outside");
        write(&outside.join("precious.txt"), b"keep me");
        let target = d.path().join("cache");
        fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&outside, target.join("link")).unwrap();
        clean_dir_contents(&target, true, &Progress::new());
        assert!(outside.join("precious.txt").exists());
    }

    #[test]
    fn speed_test_runs_and_cleans_up() {
        let d = tempfile::tempdir().unwrap();
        let r = speed_test(d.path(), 16, &Progress::new()).unwrap();
        assert!(r.write_mb_s > 0.0 && r.read_mb_s > 0.0 && r.rand_read_4k_iops > 0.0);
        assert!(!d.path().join("kitbag_speedtest.tmp").exists());
    }

    #[test]
    fn speed_test_cancel() {
        let d = tempfile::tempdir().unwrap();
        let p = Progress::new();
        p.cancel();
        assert!(speed_test(d.path(), 16, &p).is_err());
        assert!(!d.path().join("kitbag_speedtest.tmp").exists());
    }

    #[test]
    fn read_scan_counts_and_reports_missing() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("a.bin"), &[0u8; 2048]);
        write(&d.path().join("b/c.bin"), &[0u8; 100]);
        let r = read_scan(d.path(), 10_000, &Progress::new());
        assert_eq!((r.files, r.bytes), (2, 2148));
        assert!(r.errors.is_empty() && r.slow.is_empty());
        let r = read_scan(&d.path().join("nope.bin"), 500, &Progress::new());
        assert_eq!(r.files, 0);
    }

    #[test]
    fn volume_levels() {
        assert_eq!(volume_level(50.0), Level::Ok);
        assert_eq!(volume_level(9.9), Level::Warn);
        assert_eq!(volume_level(4.0), Level::Critical);
    }

    #[test]
    fn volumes_listed() {
        for v in volumes() {
            assert!(v.total_bytes > 0);
            assert!(v.percent_free >= 0.0 && v.percent_free <= 100.0);
        }
    }
}
