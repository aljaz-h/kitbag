//! Crash handling: panic hook, crash reports, a small local log and
//! detection of crashes the panic hook cannot see (killed process,
//! native access violation, power loss).
//!
//! Nothing here ever leaves the machine by itself. A report is a plain
//! text file the user can read, copy or attach to a GitHub issue.

use std::collections::VecDeque;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::timefmt;

pub const ISSUES_URL: &str = "https://github.com/aljaz-h/kitbag/issues/new";
const LOG_KEEP: usize = 200;
const LOG_MAX_BYTES: u64 = 256 * 1024;
const REPORTS_KEEP: usize = 20;

struct AppInfo {
    name: String,
    version: String,
}

static APP: OnceLock<AppInfo> = OnceLock::new();
static CONTEXT: Mutex<String> = Mutex::new(String::new());
static RING: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static IN_HOOK: AtomicBool = AtomicBool::new(false);
static CONSOLE: AtomicBool = AtomicBool::new(false);

/// Tell the hook there is a terminal to print a short notice to (the `kb` tool).
pub fn set_console(on: bool) {
    CONSOLE.store(on, Ordering::SeqCst);
}

// ---------------------------------------------------------------- folders

/// Where crash reports, the log and session locks live.
pub fn crash_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(find_crash_dir).clone()
}

fn find_crash_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            candidates.push(d.join("kitbag-crashes"));
        }
    }
    for var in ["LOCALAPPDATA", "HOME"] {
        if let Ok(h) = std::env::var(var) {
            candidates.push(PathBuf::from(h).join("kitbag").join("crashes"));
        }
    }
    candidates.push(std::env::temp_dir().join("kitbag-crashes"));
    for c in &candidates {
        if fs::create_dir_all(c).is_ok() {
            let probe = c.join(".write-test");
            if fs::write(&probe, b"").is_ok() {
                let _ = fs::remove_file(&probe);
                return c.clone();
            }
        }
    }
    std::env::temp_dir()
}

// ---------------------------------------------------------------- context + log

/// Short description of what the app is doing right now (current page, running
/// tool). Included in crash reports.
pub fn set_context(text: &str) {
    if let Ok(mut c) = CONTEXT.lock() {
        c.clear();
        c.push_str(text);
    }
}

fn context() -> String {
    CONTEXT.lock().map(|c| c.clone()).unwrap_or_default()
}

/// Add a line to the in-memory ring and the on-disk log.
pub fn log(msg: &str) {
    let line = format!("{} {}", timefmt::display(timefmt::now_unix()), msg.replace('\n', " | "));
    if let Ok(mut r) = RING.lock() {
        if r.len() >= LOG_KEEP {
            r.pop_front();
        }
        r.push_back(line.clone());
    }
    append_log(&crash_dir().join("kitbag.log"), &line);
}

fn append_log(path: &Path, line: &str) {
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() > LOG_MAX_BYTES {
            let _ = fs::rename(path, path.with_extension("log.old"));
        }
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

/// The most recent log lines of this run.
pub fn recent_log(n: usize) -> Vec<String> {
    let r = match RING.lock() {
        Ok(r) => r,
        Err(p) => p.into_inner(),
    };
    let skip = r.len().saturating_sub(n);
    r.iter().skip(skip).cloned().collect()
}

// ---------------------------------------------------------------- reports

/// Replace the user name in paths so a report is safe to paste publicly.
pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    for var in ["USERNAME", "USER"] {
        if let Ok(u) = std::env::var(var) {
            if u.len() >= 3 {
                out = out.replace(&u, "<user>");
                out = out.replace(&u.to_lowercase(), "<user>");
            }
        }
    }
    out
}

fn app_info() -> (String, String) {
    match APP.get() {
        Some(a) => (a.name.clone(), a.version.clone()),
        None => ("kitbag".into(), "unknown".into()),
    }
}

/// Build the text of a report. Pure, so it can be tested.
pub fn build_report(kind: &str, message: &str, location: &str, backtrace: &str, thread: &str) -> String {
    let (app, version) = app_info();
    let commit = option_env!("KITBAG_COMMIT").unwrap_or("unknown");
    let mut s = String::new();
    s.push_str("Kitbag crash report\n");
    s.push_str("===================\n");
    s.push_str(&format!("When:      {}\n", timefmt::display(timefmt::now_unix())));
    s.push_str(&format!("App:       {app} {version} (commit {commit})\n"));
    s.push_str(&format!("OS:        {} / {}\n", std::env::consts::OS, std::env::consts::ARCH));
    s.push_str(&format!("Kind:      {kind}\n"));
    s.push_str(&format!("Thread:    {thread}\n"));
    let ctx = context();
    if !ctx.is_empty() {
        s.push_str(&format!("Doing:     {ctx}\n"));
    }
    s.push_str(&format!("Message:   {message}\n"));
    if !location.is_empty() {
        s.push_str(&format!("Location:  {location}\n"));
    }
    if !backtrace.is_empty() {
        s.push_str("\nBacktrace\n---------\n");
        s.push_str(backtrace.trim_end());
        s.push('\n');
    }
    let lines = recent_log(40);
    if !lines.is_empty() {
        s.push_str("\nRecent log\n----------\n");
        for l in lines {
            s.push_str(&l);
            s.push('\n');
        }
    }
    s.push_str("\nThis file stays on your computer. Nothing was sent anywhere.\n");
    redact(&s)
}

/// Write a report into `dir`; returns its path. Keeps only the newest few.
pub fn write_report_in(dir: &Path, report: &str) -> Option<PathBuf> {
    let (app, _) = app_info();
    let _ = fs::create_dir_all(dir);
    let base = format!("crash-{}-{}", timefmt::file_stamp(timefmt::now_unix()), app);
    let mut path = dir.join(format!("{base}.txt"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{base}-{n}.txt"));
        n += 1;
    }
    fs::write(&path, report).ok()?;
    prune(dir);
    Some(path)
}

fn prune(dir: &Path) {
    let mut files = report_files(dir);
    if files.len() > REPORTS_KEEP {
        files.sort();
        for old in &files[..files.len() - REPORTS_KEEP] {
            let _ = fs::remove_file(old);
        }
    }
}

fn report_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    rd.filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("crash-") && n.ends_with(".txt"))
                .unwrap_or(false)
        })
        .collect()
}

/// Reports the user has not been shown yet, newest first.
pub fn unseen_reports_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = report_files(dir)
        .into_iter()
        .filter(|p| !p.to_string_lossy().ends_with(".seen.txt"))
        .collect();
    v.sort();
    v.reverse();
    v
}

pub fn unseen_reports() -> Vec<PathBuf> {
    unseen_reports_in(&crash_dir())
}

/// Mark a report as shown by renaming it to `*.seen.txt`.
pub fn mark_seen(path: &Path) {
    let s = path.to_string_lossy();
    if let Some(stem) = s.strip_suffix(".txt") {
        let _ = fs::rename(path, format!("{stem}.seen.txt"));
    }
}

// ---------------------------------------------------------------- panic hook

/// Install the panic hook (and the native crash filter on Windows).
/// Call once, first thing in `main`.
pub fn install(app: &str, version: &str) {
    let _ = APP.set(AppInfo { name: app.into(), version: version.into() });
    std::panic::set_hook(Box::new(|info| {
        // A panic inside the hook must not loop.
        if IN_HOOK.swap(true, Ordering::SeqCst) {
            return;
        }
        let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panic with a non-text payload".to_string()
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let bt = std::backtrace::Backtrace::force_capture().to_string();
        let report = build_report("panic", &message, &location, &bt, &thread);
        let saved = write_report_in(&crash_dir(), &report);
        log(&format!("PANIC in {thread}: {message} at {location}"));
        if CONSOLE.load(Ordering::SeqCst) {
            eprintln!("\nkb hit an internal error: {message}");
            if !location.is_empty() {
                eprintln!("  at {location}");
            }
            if let Some(p) = &saved {
                eprintln!("  A report was saved to {}", p.display());
                eprintln!("  Please attach it to an issue: {ISSUES_URL}");
            }
        } else if cfg!(debug_assertions) {
            eprintln!("{report}");
        }
        IN_HOOK.store(false, Ordering::SeqCst);
    }));
    #[cfg(windows)]
    native::install_filter();
}

/// Run `f`, turning a panic into an error message instead of unwinding
/// further. The panic hook has already written the report by then.
pub fn guard<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|p| {
        if let Some(s) = p.downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = p.downcast_ref::<String>() {
            s.clone()
        } else {
            "unexpected internal error".to_string()
        }
    })
}

// ---------------------------------------------------------------- session lock

/// A crash the panic hook could not record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UncleanExit {
    pub pid: u32,
    pub started: String,
}

fn lock_path(dir: &Path, pid: u32) -> PathBuf {
    dir.join(format!("running-{pid}.lock"))
}

/// Mark this run as started.
pub fn session_begin_in(dir: &Path, pid: u32) {
    let _ = fs::create_dir_all(dir);
    let _ = fs::write(lock_path(dir, pid), format!("{}\n", timefmt::display(timefmt::now_unix())));
}

/// Mark this run as ended cleanly.
pub fn session_end_in(dir: &Path, pid: u32) {
    let _ = fs::remove_file(lock_path(dir, pid));
}

/// Lock files left behind by processes that no longer exist. They are
/// removed so each unclean exit is only reported once.
pub fn stale_sessions_in(dir: &Path, alive: &dyn Fn(u32) -> bool) -> Vec<UncleanExit> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    for e in rd.filter_map(|e| e.ok()) {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(pid) = name
            .strip_prefix("running-")
            .and_then(|r| r.strip_suffix(".lock"))
            .and_then(|p| p.parse::<u32>().ok())
        else {
            continue;
        };
        if alive(pid) {
            continue;
        }
        let started = fs::read_to_string(e.path()).unwrap_or_default().trim().to_string();
        let _ = fs::remove_file(e.path());
        out.push(UncleanExit { pid, started });
    }
    out
}

pub fn pid_alive(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut sys = System::new();
    let p = Pid::from_u32(pid);
    sys.refresh_processes(ProcessesToUpdate::Some(&[p]), true);
    sys.process(p).is_some()
}

pub fn session_begin() {
    session_begin_in(&crash_dir(), std::process::id());
}

pub fn session_end() {
    session_end_in(&crash_dir(), std::process::id());
}

pub fn stale_sessions() -> Vec<UncleanExit> {
    stale_sessions_in(&crash_dir(), &pid_alive)
}

// ---------------------------------------------------------------- reporting helpers

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// A prefilled "new issue" link. The body is trimmed so the URL stays short
/// enough for browsers; the user can still attach the full file.
pub fn issue_url(title: &str, report: &str) -> String {
    let mut body = String::from("**What were you doing?**\n\n\n**Crash report**\n```\n");
    let mut r: String = report.chars().take(2500).collect();
    if report.chars().count() > 2500 {
        r.push_str("\n... (trimmed, full file attached)");
    }
    body.push_str(&r);
    body.push_str("\n```\n");
    format!("{ISSUES_URL}?title={}&body={}", percent_encode(title), percent_encode(&body))
}

/// Native crash dialog for failures before a window exists.
pub fn fatal_dialog(title: &str, text: &str) {
    #[cfg(windows)]
    native::message_box(title, text);
    #[cfg(not(windows))]
    eprintln!("{title}: {text}");
}

// ---------------------------------------------------------------- Windows native

#[cfg(windows)]
mod native {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    struct ExceptionRecord {
        code: u32,
        flags: u32,
        record: *mut ExceptionRecord,
        address: *mut c_void,
    }

    #[repr(C)]
    struct ExceptionPointers {
        record: *mut ExceptionRecord,
        context: *mut c_void,
    }

    type Filter = unsafe extern "system" fn(*const ExceptionPointers) -> i32;

    #[link(name = "kernel32")]
    extern "system" {
        fn SetUnhandledExceptionFilter(f: Option<Filter>) -> Option<Filter>;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    }

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn describe(code: u32) -> &'static str {
        match code {
            0xC000_0005 => "access violation",
            0xC000_00FD => "stack overflow",
            0xC000_0094 => "integer divide by zero",
            0xC000_001D => "illegal instruction",
            0xC000_0409 => "fast fail (stack buffer overrun or abort)",
            0xC000_0374 => "heap corruption",
            _ => "native exception",
        }
    }

    unsafe extern "system" fn filter(info: *const ExceptionPointers) -> i32 {
        if !IN_HOOK.swap(true, Ordering::SeqCst) && !info.is_null() && !(*info).record.is_null() {
            let rec = &*(*info).record;
            let base = GetModuleHandleW(std::ptr::null()) as usize;
            let addr = rec.address as usize;
            let msg = format!("{} (0x{:08X})", describe(rec.code), rec.code);
            let loc = format!("address 0x{addr:X}, module offset 0x{:X}", addr.wrapping_sub(base));
            let report = build_report("native exception", &msg, &loc, "", "unknown");
            let _ = write_report_in(&crash_dir(), &report);
        }
        1 // EXCEPTION_EXECUTE_HANDLER: end the process
    }

    pub fn install_filter() {
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
        }
    }

    pub fn message_box(title: &str, text: &str) {
        let t = wide(title);
        let x = wide(text);
        // MB_OK | MB_ICONERROR
        unsafe {
            MessageBoxW(std::ptr::null_mut(), x.as_ptr(), t.as_ptr(), 0x10);
        }
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_has_the_essentials() {
        set_context("page: Disk space");
        let r = build_report("panic", "boom", "src/x.rs:1:2", "frame 0", "main");
        for want in ["Kitbag crash report", "boom", "src/x.rs:1:2", "Disk space", "Backtrace", "Kind:"] {
            assert!(r.contains(want), "missing {want}");
        }
    }

    #[test]
    fn username_is_redacted() {
        std::env::set_var("USERNAME", "zorgblatt");
        let r = redact(r"C:\Users\zorgblatt\file");
        assert!(!r.contains("zorgblatt"));
        assert!(r.contains("<user>"));
    }

    #[test]
    fn reports_are_written_listed_and_marked_seen() {
        let d = tempfile::tempdir().unwrap();
        let a = write_report_in(d.path(), "one").unwrap();
        let b = write_report_in(d.path(), "two").unwrap();
        assert_ne!(a, b);
        assert_eq!(unseen_reports_in(d.path()).len(), 2);
        mark_seen(&a);
        let left = unseen_reports_in(d.path());
        assert_eq!(left, vec![b]);
    }

    #[test]
    fn old_reports_are_pruned() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..(REPORTS_KEEP + 5) {
            fs::write(d.path().join(format!("crash-2026{i:04}-x.txt")), "r").unwrap();
        }
        prune(d.path());
        assert_eq!(report_files(d.path()).len(), REPORTS_KEEP);
    }

    #[test]
    fn dead_session_is_reported_once() {
        let d = tempfile::tempdir().unwrap();
        session_begin_in(d.path(), 111);
        session_begin_in(d.path(), 222);
        session_end_in(d.path(), 222); // clean exit
        let found = stale_sessions_in(d.path(), &|_| false);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].pid, 111);
        assert!(stale_sessions_in(d.path(), &|_| false).is_empty());
    }

    #[test]
    fn running_session_is_not_a_crash() {
        let d = tempfile::tempdir().unwrap();
        session_begin_in(d.path(), 333);
        assert!(stale_sessions_in(d.path(), &|p| p == 333).is_empty());
        assert!(lock_path(d.path(), 333).exists());
    }

    #[test]
    fn own_process_is_alive() {
        assert!(pid_alive(std::process::id()));
        assert!(!pid_alive(4_000_000_000));
    }

    #[test]
    fn issue_url_is_encoded_and_bounded() {
        let long = "x".repeat(10_000);
        let u = issue_url("Crash: a & b", &long);
        assert!(u.starts_with(ISSUES_URL));
        assert!(u.contains("title=Crash%3A%20a%20%26%20b"));
        assert!(!u.contains(' ') && !u.contains('\n'));
        assert!(u.len() < 8000);
    }

    #[test]
    fn guard_turns_panics_into_errors() {
        let r = guard(|| -> i32 { panic!("inner failure") });
        assert_eq!(r.unwrap_err(), "inner failure");
        assert_eq!(guard(|| 5).unwrap(), 5);
    }

    #[test]
    fn log_rotates_and_ring_is_bounded() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.log");
        fs::write(&p, vec![b'a'; (LOG_MAX_BYTES + 10) as usize]).unwrap();
        append_log(&p, "fresh");
        assert!(p.with_extension("log.old").exists());
        assert_eq!(fs::read_to_string(&p).unwrap().trim(), "fresh");
        for i in 0..(LOG_KEEP + 20) {
            RING.lock().unwrap().push_back(format!("l{i}"));
            let mut r = RING.lock().unwrap();
            while r.len() > LOG_KEEP {
                r.pop_front();
            }
        }
        assert!(recent_log(10).len() <= 10);
    }
}
