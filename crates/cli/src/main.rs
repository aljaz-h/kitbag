use clap::{Parser, Subcommand};
use kitbag_core::disk::{self, FileFilter, Level, Progress};
use kitbag_core::system::human_bytes;
use kitbag_core::{files, net, password, platform, report, subnet, system};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "kb", version, about = "Portable IT toolkit (terminal edition)")]
struct Cli {
    /// Output JSON instead of text (where supported)
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum AuditCmd {
    /// Show the newest entries
    Show {
        #[arg(short, long, default_value_t = 20)]
        count: usize,
    },
    /// Check that no entry was edited or removed
    Verify,
}

#[derive(Subcommand)]
enum Cmd {
    /// System information and processes
    Sys {
        #[command(subcommand)]
        cmd: SysCmd,
    },
    /// Network diagnostics
    Net {
        #[command(subcommand)]
        cmd: NetCmd,
    },
    /// Disk and storage tools
    Disk {
        #[command(subcommand)]
        cmd: DiskCmd,
    },
    /// Small utilities (hash, subnet calculator, passwords)
    Util {
        #[command(subcommand)]
        cmd: UtilCmd,
    },
    /// One-click fixes for common Windows problems
    Fix {
        #[command(subcommand)]
        cmd: FixCmd,
    },
    /// Check this PC against a security baseline (exit code 0 clean, 1 failures, 2 could not check everything)
    Compliance {
        /// Baseline file (JSON). Default: policy, then the built-in baseline
        #[arg(long)]
        baseline: Option<std::path::PathBuf>,
        /// Only check that the baseline file is valid
        #[arg(long)]
        validate: bool,
        /// Save a JSON copy named <computer>-<date>.json in this folder (for collecting from many PCs)
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
    /// Troubleshooting tools: `kb diag` lists them, `kb diag slow` runs one (exit code 0 clean, 1 problems, 2 things to check, 3 could not run)
    Diag {
        /// Tool id, e.g. slow, crashes, connect. Leave out to list them
        tool: Option<String>,
    },
    /// Save the state of this PC and compare saved states: `kb snapshot take before`, then `kb snapshot diff`
    Snapshot {
        #[command(subcommand)]
        cmd: SnapCmd,
    },
    /// Notes kept with this PC's history: `kb notes` lists them, `kb notes "text"` adds one
    Notes {
        /// The note to add. Leave out to list the notes
        text: Vec<String>,
    },
    /// Offline troubleshooting guides: `kb guide` lists them, `kb guide "blue screen"` shows one
    Guide {
        /// A guide id or a few words describing the problem
        topic: Vec<String>,
    },
    /// A plain-language summary for the PC's owner: what was checked, found and done
    Summary {
        /// Add the technical details at the end
        #[arg(long)]
        technical: bool,
    },
    /// Can Kitbag do its job here? Administrator rights, PowerShell, folders, proxy, policy
    Selfcheck,
    /// Look for a newer version. With --install: download, verify the signature and install it
    Update {
        /// Download, verify and install the newer version (portable copies are replaced in place;
        /// installed copies run the verified installer and ask Windows for administrator rights)
        #[arg(long)]
        install: bool,
        /// Undo an update that did not finish or did not start (puts the previous files back)
        #[arg(long)]
        recover: bool,
    },
    /// The audit log of changes made with Kitbag
    Audit {
        #[command(subcommand)]
        cmd: AuditCmd,
    },
    /// Full health check: storage, memory, security, updates, battery, start-up, services, errors
    Health,
    /// Full report (system + volumes + network) as text or JSON
    Report {
        /// Write to this file instead of stdout
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum SnapCmd {
    /// Save the current state under a label
    Take { label: Option<String> },
    /// List saved snapshots for this PC
    List,
    /// Compare two snapshots (files). With no arguments: the two most recent
    Diff { earlier: Option<PathBuf>, later: Option<PathBuf> },
}

#[derive(Subcommand)]
enum FixCmd {
    /// Print the SHA-256 of a script, for fixes.json
    Hash { file: PathBuf },
    /// List the scripts approved in fixes.json
    Scripts,
    /// Run an approved script, e.g. `kb fix script my-cleanup`
    Script {
        id: String,
        /// Do not ask for confirmation
        #[arg(short, long)]
        yes: bool,
    },
    /// Show the available fixes
    List,
    /// Run one fix, e.g. `kb fix run flush-dns`
    Run {
        id: String,
        /// Do not ask for confirmation
        #[arg(short, long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum SysCmd {
    /// OS, CPU, RAM, disks
    Info,
    /// Top processes by memory
    Procs {
        #[arg(short, long, default_value_t = 10)]
        limit: usize,
    },
    /// Programs that start with Windows
    Startup,
    /// Battery wear and health (laptops)
    Battery,
    /// Scheduled tasks: what runs by itself and whether it works (non-Microsoft by default)
    Tasks {
        /// Include Microsoft's own tasks (slower)
        #[arg(long)]
        all: bool,
    },
    /// Processor, graphics and drive temperatures
    Temps,
    /// Security health check: antivirus, firewall, encryption, updates, activation
    Security,
    /// Local user accounts and administrators
    Accounts,
    /// Devices with driver problems, and the oldest drivers
    Devices,
    /// Printers, status and queued jobs
    Printers,
    /// Installed programs; with --updates, programs that have newer versions (winget)
    Software {
        #[arg(short, long)]
        updates: bool,
        /// Only show names containing this text
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Windows services; by default only problems
    Services {
        /// Show every service
        #[arg(short, long)]
        all: bool,
    },
    /// Model, serial number, BIOS, CPU, RAM and graphics
    Hardware,
    /// Recent crashes and errors from the Windows event logs
    Events {
        #[arg(short, long, default_value_t = 7)]
        days: u32,
    },
    /// Processes using the disk right now (samples for a few seconds)
    Io {
        #[arg(short, long, default_value_t = 3)]
        seconds: u64,
        #[arg(short, long, default_value_t = 10)]
        limit: usize,
    },
}

#[derive(Subcommand)]
enum NetCmd {
    /// Check connectivity layer by layer and explain what's broken
    Doctor,
    /// Resolve a hostname via the OS resolver
    Dns { host: String },
    /// Show every router between here and a destination (traceroute)
    Trace {
        host: String,
        /// Give up after this many hops
        #[arg(short, long, default_value_t = 30)]
        max_hops: u32,
    },
    /// Ping a host repeatedly and report loss, delay and jitter
    Ping {
        host: String,
        #[arg(short, long, default_value_t = 10)]
        count: u32,
    },
    /// Wi-Fi signal, channel and advice (Windows)
    Wifi,
    /// Public IP address and ISP (asks ipinfo.io)
    Ip,
    /// Which program listens on which TCP port (Windows)
    Listen,
    /// Find the devices on your local network (Windows, takes 10-25 seconds)
    Lan,
    /// Show the hosts file and flag suspicious redirects
    Hosts,
    /// Test TCP ports, e.g. `kb net port example.com 80,443,8000-8010`
    Port {
        host: String,
        ports: String,
        #[arg(short, long, default_value_t = 1500)]
        timeout_ms: u64,
        /// Show closed ports too
        #[arg(short, long)]
        all: bool,
    },
    /// Mapped network drives (Windows)
    Shares,
}

#[derive(Subcommand)]
enum DiskCmd {
    /// All volumes with free space and low-space warnings
    Volumes,
    /// Physical drive health (Windows)
    Health,
    /// Folder sizes: what is using the space
    Tree {
        path: PathBuf,
        #[arg(short, long, default_value_t = 2)]
        depth: usize,
        /// Children shown per folder
        #[arg(short, long, default_value_t = 12)]
        top: usize,
    },
    /// Biggest files
    Large {
        path: PathBuf,
        #[arg(long, default_value_t = 100)]
        min_mb: u64,
        #[arg(short, long, default_value_t = 25)]
        top: usize,
        /// Only this extension, e.g. iso
        #[arg(long)]
        ext: Option<String>,
    },
    /// Biggest files not modified for N days
    Old {
        path: PathBuf,
        #[arg(long, default_value_t = 365)]
        days: u64,
        #[arg(long, default_value_t = 1)]
        min_mb: u64,
        #[arg(short, long, default_value_t = 25)]
        top: usize,
    },
    /// Deep drive health from S.M.A.R.T. (needs smartctl)
    Smart,
    /// Empty folders
    Empty { path: PathBuf },
    /// Pictures that look alike (resized or re-saved copies)
    Similar {
        path: PathBuf,
        /// 0 = same look ... 12 = loosely similar
        #[arg(short, long, default_value_t = 5)]
        distance: u32,
    },
    /// Files whose contents do not match their extension, and damaged pictures
    Bad { path: PathBuf },
    /// Duplicate files
    Dupes {
        path: PathBuf,
        #[arg(long, default_value_t = 1)]
        min_mb: u64,
    },
    /// Temp files and caches that can be cleared (dry run unless --apply)
    Cleanup {
        /// Target ids to clean (see the list), or `all`
        ids: Vec<String>,
        /// Actually delete (otherwise only shows sizes)
        #[arg(long)]
        apply: bool,
        /// Skip the confirmation prompt
        #[arg(long)]
        yes: bool,
    },
    /// Disk speed test (writes a temp file in the folder, then removes it)
    Speed {
        dir: PathBuf,
        #[arg(long, default_value_t = 256)]
        mb: u64,
    },
    /// Read every file and report unreadable or slow ones (read-only)
    Scan {
        path: PathBuf,
        #[arg(long, default_value_t = 500)]
        slow_ms: u64,
    },
    /// Paths longer than the Windows limit
    Longpaths {
        path: PathBuf,
        #[arg(long, default_value_t = 260)]
        limit: usize,
    },
    /// Who has access to a path
    Perms { path: PathBuf },
}

#[derive(Subcommand)]
enum UtilCmd {
    /// SHA-256 / MD5 of a file
    Hash { file: PathBuf },
    /// IPv4 subnet calculator, e.g. `kb util subnet 192.168.1.10/24`
    Subnet { cidr: String },
    /// Generate a password
    Pass {
        #[arg(short, long, default_value_t = 16)]
        length: usize,
        #[arg(long)]
        no_symbols: bool,
    },
}

fn main() -> ExitCode {
    kitbag_core::crash::install("kb", env!("CARGO_PKG_VERSION"));
    kitbag_core::crash::set_console(true);
    if std::env::args().any(|a| a == "--test-crash") {
        panic!("test crash requested with --test-crash");
    }
    // Elevated helper that runs a verified installer (started by `kb update --install`).
    let args: Vec<String> = std::env::args().collect();
    if let Some(h) = kitbag_core::selfupdate::msi::parse_helper_args(&args) {
        return if kitbag_core::selfupdate::msi::run_helper(&h, env!("CARGO_PKG_VERSION")) == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    let cli = Cli::parse();
    // Finish or undo an update that was interrupted (and tidy up after a finished one).
    if !matches!(cli.cmd, Cmd::Update { recover: true, .. }) {
        if let Some(m) = kitbag_core::selfupdate::flow::startup(env!("CARGO_PKG_VERSION"), false) {
            eprintln!("{m}");
        }
    }
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn json<T: serde::Serialize>(v: &T) -> Result<(), String> {
    println!("{}", serde_json::to_string_pretty(v).map_err(|e| e.to_string())?);
    Ok(())
}

/// Failure injection for the update tests (only exists in `update-test` builds).
#[cfg(feature = "update-test")]
fn test_hooks() -> kitbag_core::selfupdate::apply::Hooks {
    let n = |k: &str| std::env::var(k).ok().and_then(|v| if v == "last" { Some(usize::MAX) } else { v.parse::<usize>().ok() });
    kitbag_core::selfupdate::apply::Hooks { fail_at: n("KITBAG_UPDATE_TEST_FAIL_AT"), kill_at: n("KITBAG_UPDATE_TEST_KILL_AT") }
}
#[cfg(not(feature = "update-test"))]
fn test_hooks() -> kitbag_core::selfupdate::apply::Hooks {
    kitbag_core::selfupdate::apply::Hooks::default()
}

fn run(cli: Cli) -> Result<(), String> {
    let j = cli.json;
    match cli.cmd {
        Cmd::Sys { cmd } => sys(cmd, j),
        Cmd::Net { cmd } => network(cmd, j),
        Cmd::Disk { cmd } => disk_cmd(cmd, j),
        Cmd::Util { cmd } => util(cmd, j),
        Cmd::Fix { cmd } => fix(cmd, j),
        Cmd::Compliance { baseline, validate, out } => {
            if validate {
                let (b, source) = kitbag_core::compliance::load_baseline(baseline.as_deref())?;
                println!("Baseline {:?} from {source} is valid ({} rules).", b.name, b.rules.len());
                return Ok(());
            }
            let r = kitbag_core::compliance::run(baseline.as_deref())?;
            if let Some(dir) = &out {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                let file = dir.join(r.file_name());
                std::fs::write(&file, serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", file.display()))?;
                eprintln!("Saved {}", file.display());
            }
            if j {
                json(&r)?;
            } else {
                print!("{}", r.to_text());
            }
            let code = r.exit_code();
            if code != 0 {
                std::process::exit(code as i32);
            }
            Ok(())
        }
        Cmd::Diag { tool } => {
            let Some(id) = tool else {
                for t in kitbag_core::diag::TOOLS {
                    println!("{:<12} {}{}", t.id, t.title, if t.network { "  (uses the internet)" } else { "" });
                }
                return Ok(());
            };
            let progress = kitbag_core::disk::Progress::new();
            match kitbag_core::diag::run(&id, &progress) {
                Ok(r) => {
                    if j {
                        json(&r)?;
                    } else {
                        print!("{}", r.to_text());
                    }
                    let code = match r.worst() {
                        kitbag_core::diag::Severity::Bad => 1,
                        kitbag_core::diag::Severity::Warn => 2,
                        _ => 0,
                    };
                    if code != 0 {
                        std::process::exit(code);
                    }
                    Ok(())
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(3);
                }
            }
        }
        Cmd::Snapshot { cmd } => {
            use kitbag_core::snapshot;
            match cmd {
                SnapCmd::Take { label } => {
                    let s = snapshot::take(label.as_deref().unwrap_or("snapshot"));
                    let path = snapshot::save(&s)?;
                    println!("Saved {:?} ({} readings, {} lists) to {}", s.label, s.metrics.len(), s.lists.len(), path.display());
                    for sk in &s.skipped {
                        println!("  not read: {sk}");
                    }
                    Ok(())
                }
                SnapCmd::List => {
                    let l = snapshot::list();
                    if l.is_empty() {
                        println!("No snapshots for this PC yet.");
                    }
                    for (label, time, path) in l {
                        println!("{time}  {label:<20} {}", path.display());
                    }
                    Ok(())
                }
                SnapCmd::Diff { earlier, later } => {
                    let (a, b) = match (earlier, later) {
                        (Some(a), Some(b)) => (a, b),
                        _ => {
                            let mut l = snapshot::list();
                            l.sort_by(|x, y| x.1.cmp(&y.1));
                            if l.len() < 2 {
                                return Err("need two snapshots to compare (kb snapshot take <label>)".into());
                            }
                            (l[l.len() - 2].2.clone(), l[l.len() - 1].2.clone())
                        }
                    };
                    let (a, b) = (snapshot::load(&a)?, snapshot::load(&b)?);
                    let (a, b) = if a.unix <= b.unix { (a, b) } else { (b, a) };
                    let r = snapshot::diff(&a, &b).to_report();
                    if j {
                        json(&r)?;
                    } else {
                        println!("{:?} ({}) -> {:?} ({})\n", a.label, a.time, b.label, b.time);
                        print!("{}", r.to_text());
                    }
                    Ok(())
                }
            }
        }
        Cmd::Notes { text } => {
            if text.is_empty() {
                let n = kitbag_core::store::notes();
                if j {
                    return json(&n);
                }
                if n.is_empty() {
                    println!("No notes for this PC yet.");
                }
                for x in n {
                    println!("{}  {}", x.time, x.text);
                }
            } else {
                let n = kitbag_core::store::add_note(&text.join(" "))?;
                println!("Saved note for this PC ({}).", n.time);
            }
            Ok(())
        }
        Cmd::Guide { topic } => {
            use kitbag_core::help;
            let q = topic.join(" ");
            if q.trim().is_empty() {
                for g in help::GUIDES {
                    println!("{:<16} {}", g.id, g.title);
                }
                return Ok(());
            }
            let g = help::find(q.trim()).or_else(|| help::search(&q).into_iter().next());
            match g {
                Some(g) => {
                    print!("{}", help::to_text(g));
                    Ok(())
                }
                None => Err(format!("no guide matches {q:?} (see `kb guide`)")),
            }
        }
        Cmd::Summary { technical } => {
            let report = kitbag_core::healthreport::run();
            let now = kitbag_core::timefmt::now_unix();
            let window = 12 * 3600;
            let entries = kitbag_core::audit::read_recent(&kitbag_core::audit::audit_file(), 500);
            let actions = kitbag_core::summary::relevant_actions(&entries, now, window, &kitbag_core::audit::machine_name());
            let notes: Vec<_> = kitbag_core::store::notes().into_iter().filter(|n| n.unix + window >= now).collect();
            let tech = if technical { report.to_text() } else { String::new() };
            print!("{}", kitbag_core::summary::build(&report, &actions, &notes, &tech));
            Ok(())
        }
        Cmd::Selfcheck => {
            let r = kitbag_core::selfcheck::run();
            if j {
                return json(&r);
            }
            print!("{}", kitbag_core::selfcheck::to_text(&r));
            Ok(())
        }
        Cmd::Update { install, recover } => {
            use kitbag_core::selfupdate::{self, apply, download::Progress, flow, InstallKind};
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let app = apply::app_dir_for(&exe).ok_or("could not find the program folder")?;
            if recover {
                println!("{}", flow::manual_recover(&app)?);
                return Ok(());
            }
            let s = kitbag_core::update::check(env!("CARGO_PKG_VERSION"))?;
            println!("{}", kitbag_core::update::summarise(&s));
            if let kitbag_core::update::Status::Available(i) = &s {
                if !i.page.is_empty() {
                    println!("Release page: {}", i.page);
                }
                if !i.notes.is_empty() {
                    println!("\n{}", i.notes);
                }
                if install {
                    selfupdate::allowed()?;
                    let key = selfupdate::verify::builtin_key()?;
                    let kind = selfupdate::install_kind();
                    let progress = Progress::new();
                    eprintln!("Downloading version {} ...", i.version);
                    let v = flow::download_verified(i, kind, env!("CARGO_PKG_VERSION"), &key, &progress)?;
                    println!("Downloaded and verified {} (signature, size and SHA-256 are correct).", v.asset);
                    match kind {
                        InstallKind::Portable => {
                            let gui = apply::find_gui_name(&app);
                            flow::install_portable(&app, &gui, &v, env!("CARGO_PKG_VERSION"), test_hooks()).map_err(|e| e.to_string())?;
                            println!("Installed version {}. The old files are kept in {} until the new version has started once.", v.version, apply::stage_dir(&app).join("backup").display());
                            println!("If something is wrong, run: kb update --recover");
                        }
                        InstallKind::Msi => {
                            let (msi, sig) = selfupdate::msi::prepare(&v)?;
                            selfupdate::msi::launch_elevated(&msi, &sig, &v.version)?;
                            println!("The installer was started with administrator rights. Close any open Kitbag windows; this program ends now.");
                        }
                    }
                } else if !i.url.is_empty() {
                    println!("Download:     {}", i.url);
                    println!("To install it from here: kb update --install");
                }
            }
            Ok(())
        }
        Cmd::Audit { cmd } => {
            let path = kitbag_core::audit::audit_file();
            match cmd {
                AuditCmd::Show { count } => {
                    let v = kitbag_core::audit::read_recent(&path, count);
                    if j {
                        return json(&v);
                    }
                    if v.is_empty() {
                        println!("No entries yet ({}).", path.display());
                    }
                    for e in v {
                        println!("#{:<4} {}  {}{}  {}: {} -> {}", e.seq, e.time, e.user, if e.elevated { " (admin)" } else { "" }, e.action, e.detail, e.result);
                    }
                    Ok(())
                }
                AuditCmd::Verify => {
                    let v = kitbag_core::audit::verify_file(&path)?;
                    match v.problem {
                        None => {
                            println!("{} entries, chain intact ({}).", v.entries, path.display());
                            Ok(())
                        }
                        Some(p) => Err(format!("audit log {} has a problem after {} good entries: {p}", path.display(), v.entries)),
                    }
                }
            }
        }
        Cmd::Health => {
            let r = kitbag_core::healthreport::run();
            if j {
                return json(&r);
            }
            print!("{}", r.to_text());
            Ok(())
        }
        Cmd::Report { out } => {
            let r = report::build();
            let text = if j { r.to_json() } else { r.to_text() };
            match out {
                Some(p) => {
                    std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
                    println!("Report written to {}", p.display());
                }
                None => println!("{text}"),
            }
            Ok(())
        }
    }
}

fn fix(cmd: FixCmd, j: bool) -> Result<(), String> {
    use kitbag_core::repair;
    match cmd {
        FixCmd::Hash { file } => {
            println!("{}", kitbag_core::scriptrunner::hash_file(&file)?);
            Ok(())
        }
        FixCmd::Scripts => {
            let (list, err) = kitbag_core::scriptrunner::list();
            if let Some(e) = err {
                eprintln!("{e}");
            }
            if j {
                return json(&list.iter().map(|s| serde_json::json!({"id": s.id, "name": s.name, "file": s.file, "admin": s.admin})).collect::<Vec<_>>());
            }
            if list.is_empty() {
                println!("No scripts listed. Put a fixes.json and the scripts in a folder named fixes next to kb (see docs/IT-ADMIN.md).");
            }
            for s in list {
                println!("{:<18} {}{}\n{:<18} {}", s.id, s.name, if s.admin { "  [admin]" } else { "" }, "", s.description);
            }
            Ok(())
        }
        FixCmd::Script { id, yes } => {
            if !yes {
                print!("Run approved script '{id}'? Type YES to run it: ");
                std::io::Write::flush(&mut std::io::stdout()).ok();
                let mut line = String::new();
                std::io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
                if line.trim() != "YES" {
                    println!("Cancelled.");
                    return Ok(());
                }
            }
            let res = kitbag_core::scriptrunner::run(&id)?;
            if j {
                return json(&res);
            }
            print!("{}", res.output);
            if !res.ok {
                std::process::exit(1);
            }
            Ok(())
        }
        FixCmd::List => {
            let all = repair::all();
            if j {
                return json(&all);
            }
            for r in &all {
                let mut tags = Vec::new();
                if r.needs_admin {
                    tags.push("admin");
                }
                if r.needs_reboot {
                    tags.push("restart");
                }
                if r.slow {
                    tags.push("slow");
                }
                println!("{:<18} {}  [{}]\n{:<18} {}", r.id, r.title, tags.join(", "), "", r.description);
            }
            Ok(())
        }
        FixCmd::Run { id, yes } => {
            let r = repair::all().into_iter().find(|r| r.id == id).ok_or_else(|| format!("unknown fix '{id}' (see `kb fix list`)"))?;
            if !yes {
                println!("{}\n{}", r.title, r.description);
                if r.needs_reboot {
                    println!("A restart is needed afterwards.");
                }
                print!("Type YES to run it: ");
                std::io::Write::flush(&mut std::io::stdout()).ok();
                let mut line = String::new();
                std::io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
                if line.trim() != "YES" {
                    println!("Cancelled.");
                    return Ok(());
                }
            }
            let res = repair::run(&id)?;
            if j {
                return json(&res);
            }
            println!("{}", res.output);
            if res.ok {
                Ok(())
            } else {
                Err("finished with errors (many fixes need an administrator prompt)".into())
            }
        }
    }
}

fn sys(cmd: SysCmd, j: bool) -> Result<(), String> {
    match cmd {
        SysCmd::Security => {
            use kitbag_core::security::Status;
            let r = kitbag_core::security::run()?;
            if j {
                return json(&r);
            }
            for c in &r {
                let tag = match c.status {
                    Status::Good => "OK   ",
                    Status::Warning => "WARN ",
                    Status::Bad => "FAIL ",
                    Status::Unknown => "?    ",
                };
                println!("[{tag}] {:<20} {}", c.name, c.detail);
            }
            Ok(())
        }
        SysCmd::Accounts => {
            let r = kitbag_core::accounts::list()?;
            if j {
                return json(&r);
            }
            for a in &r.accounts {
                println!("{:<24} {}{}  last sign-in: {}", a.name, if a.enabled { "enabled " } else { "disabled" }, if a.is_admin { "  ADMIN" } else { "" }, if a.last_logon.is_empty() { "never".into() } else { a.last_logon.replace('T', " ") });
                for w in &a.warnings {
                    println!("      ! {w}");
                }
            }
            for o in &r.other_admins {
                println!("Also administrator (not a local account): {o}");
            }
            Ok(())
        }
        SysCmd::Devices => {
            let r = kitbag_core::devices::scan()?;
            if j {
                return json(&r);
            }
            if r.problems.is_empty() {
                println!("No devices report problems.");
            }
            for p in &r.problems {
                println!("{} [{}] code {}: {}", p.name, p.class, p.code, p.explanation);
            }
            println!("\nOldest drivers:");
            for d in &r.oldest_drivers {
                println!("  {}  {}  {}  {}", d.date, d.device, d.version, d.maker);
            }
            Ok(())
        }
        SysCmd::Printers => {
            let v = kitbag_core::printers::list()?;
            if j {
                return json(&v);
            }
            for p in &v {
                println!("{}{}  [{}]  {} job(s)  port {}", p.name, if p.is_default { " (default)" } else { "" }, p.status, p.jobs, p.port);
                if let Some(a) = &p.advice {
                    println!("      {a}");
                }
            }
            if v.is_empty() {
                println!("No printers installed.");
            }
            Ok(())
        }
        SysCmd::Software { updates, filter } => {
            let f = filter.map(|s| s.to_lowercase());
            if updates {
                let v = kitbag_core::software::updates()?;
                if j {
                    return json(&v);
                }
                for u in &v {
                    println!("{:<40} {} -> {}  ({})", u.name, u.current, u.available, u.id);
                }
                println!("{} update(s) available", v.len());
            } else {
                let v: Vec<_> = kitbag_core::software::installed()?.into_iter().filter(|p| f.as_ref().map_or(true, |f| p.name.to_lowercase().contains(f))).collect();
                if j {
                    return json(&v);
                }
                for p in &v {
                    println!("{:<48} {:<16} {}", p.name, p.version, p.publisher);
                }
                println!("{} program(s)", v.len());
            }
            Ok(())
        }
        SysCmd::Temps => {
            let r = kitbag_core::temps::read();
            if j {
                return json(&r);
            }
            print!("{}", r.to_text());
            Ok(())
        }
        SysCmd::Tasks { all } => {
            let v = kitbag_core::tasks::list(all)?;
            if j {
                return json(&v);
            }
            for t in &v {
                let flag = if t.suspicious { "CHECK " } else if t.problem { "FAILED" } else { "      " };
                println!("{flag} {}{}  [{}]  last: {} ({})  next: {}", t.path, t.name, t.state, t.last_run, t.last_result_text, t.next_run);
                if !t.action.is_empty() {
                    println!("         runs: {}", t.action);
                }
            }
            println!("\n{} tasks", v.len());
            Ok(())
        }
        SysCmd::Battery => {
            let b = kitbag_core::battery::read()?;
            if j {
                return json(&b);
            }
            if b.present {
                println!("{}  charge {}%  {}", b.name, b.charge_percent.unwrap_or(0), b.status);
                if let Some(h) = b.health_percent {
                    println!("Health: {h:.0}% of original capacity ({} of {} mWh)", b.full_mwh.unwrap_or(0), b.design_mwh.unwrap_or(0));
                }
                if let Some(c) = b.cycles {
                    println!("Charge cycles: {c}");
                }
            }
            println!("{}", b.advice);
            Ok(())
        }
        SysCmd::Services { all } => {
            let v = kitbag_core::services::list()?;
            let shown: Vec<_> = v.iter().filter(|s| all || s.problem).collect();
            if j {
                return json(&shown);
            }
            for s in &shown {
                println!("{:<10} {:<8} {}  ({})", s.state, s.start_mode, s.display_name, s.name);
            }
            println!("{} shown of {} services{}", shown.len(), v.len(), if all { "" } else { " (automatic but not running; use --all for everything)" });
            Ok(())
        }
        SysCmd::Hardware => {
            let h = kitbag_core::hardware::read()?;
            if j {
                return json(&h);
            }
            print!("{}", h.to_text());
            Ok(())
        }
        SysCmd::Startup => {
            let v = kitbag_core::startup::list()?;
            if j {
                return json(&v);
            }
            for i in &v {
                println!("{}{}  [{}]\n    {}", i.name, if i.target_missing { "  (program missing)" } else { "" }, i.scope, i.command);
            }
            println!("{} entries", v.len());
            Ok(())
        }
        SysCmd::Events { days } => {
            let items = kitbag_core::eventlog::recent_errors(days)?;
            let g = kitbag_core::eventlog::group_events(&items);
            if j {
                return json(&g);
            }
            for x in &g {
                println!("{:>4}x  {} (ID {})  latest {}", x.count, x.provider, x.id, x.latest.replace('T', " "));
                if let Some(e) = &x.explanation {
                    println!("       {e}");
                }
            }
            println!("{} events in {} groups over {} day(s)", items.len(), g.len(), days);
            Ok(())
        }
        SysCmd::Info => {
            let s = system::summary();
            if j {
                json(&s)
            } else {
                print!("{}", s.to_text());
                Ok(())
            }
        }
        SysCmd::Procs { limit } => {
            let p = system::top_processes(limit);
            if j {
                return json(&p);
            }
            for x in p {
                println!("{:>7}  {:>10}  {}", x.pid, human_bytes(x.memory_bytes), x.name);
            }
            Ok(())
        }
        SysCmd::Io { seconds, limit } => {
            let p = system::top_io_processes(Duration::from_secs(seconds.clamp(1, 30)), limit);
            if j {
                return json(&p);
            }
            if p.is_empty() {
                println!("No disk activity detected.");
            }
            println!("{:>7}  {:>10}  {:>10}  NAME", "PID", "READ", "WRITTEN");
            for x in p {
                println!(
                    "{:>7}  {:>10}  {:>10}  {}",
                    x.pid,
                    human_bytes(x.read_bytes),
                    human_bytes(x.written_bytes),
                    x.name
                );
            }
            Ok(())
        }
    }
}

fn network(cmd: NetCmd, j: bool) -> Result<(), String> {
    match cmd {
        NetCmd::Doctor => {
            let checks = net::network_doctor();
            let diag = net::diagnose(&checks);
            if j {
                return json(&serde_json::json!({ "checks": checks, "diagnosis": diag }));
            }
            for c in &checks {
                println!("[{}] {:<36} {}", if c.ok { "OK  " } else { "FAIL" }, c.name, c.detail);
            }
            println!("\n{diag}");
            Ok(())
        }
        NetCmd::Trace { host, max_hops } => {
            eprintln!("Tracing route to {host} (can take a minute)...");
            let r = kitbag_core::trace::trace(&host, max_hops);
            if j {
                return json(&r);
            }
            if let Some(e) = r.error {
                return Err(e);
            }
            for h in &r.hops {
                let rtts: Vec<String> = h
                    .rtts_ms
                    .iter()
                    .map(|r| r.map(|v| format!("{v:.0} ms")).unwrap_or_else(|| "*".into()))
                    .collect();
                println!("{:>2}  {:<40} {}", h.number, h.addr.as_deref().unwrap_or("(no answer)"), rtts.join("  "));
            }
            println!("\n{}", r.summary);
            Ok(())
        }
        NetCmd::Ping { host, count } => {
            if !kitbag_core::ping::valid_host(&host) {
                return Err("enter a hostname or IP address".into());
            }
            let mut samples = Vec::new();
            for i in 0..count.clamp(1, 600) {
                let s = kitbag_core::ping::ping_once(&host, 1500);
                match s {
                    Some(ms) => println!("{:>3}: {ms:.0} ms", i + 1),
                    None => println!("{:>3}: lost", i + 1),
                }
                samples.push(s);
                std::thread::sleep(std::time::Duration::from_millis(700));
            }
            let st = kitbag_core::ping::stats(&samples);
            if j {
                return json(&st);
            }
            println!("\nsent {}, lost {} ({:.0}%)  min/avg/max {}/{}/{} ms  jitter {} ms", st.sent, st.lost, st.loss_percent,
                st.min_ms.map_or("-".into(), |v| format!("{v:.0}")), st.avg_ms.map_or("-".into(), |v| format!("{v:.0}")), st.max_ms.map_or("-".into(), |v| format!("{v:.0}")), st.jitter_ms.map_or("-".into(), |v| format!("{v:.1}")));
            println!("{}", st.verdict);
            Ok(())
        }
        NetCmd::Ip => {
            let r = kitbag_core::publicip::lookup()?;
            if j {
                return json(&r);
            }
            println!("{}\n{} {}\n{}, {}, {}", r.ip, r.isp, r.asn, r.city, r.region, r.country);
            Ok(())
        }
        NetCmd::Wifi => {
            let r = kitbag_core::wifi::diagnose()?;
            if j {
                return json(&r);
            }
            let s = &r.status;
            if s.connected {
                println!("{}  signal {}%  channel {}  {}", s.ssid, s.signal_percent.unwrap_or(0), s.channel.unwrap_or(0), s.radio_type);
            }
            for a in &r.advice {
                println!("- {a}");
            }
            println!("\nNearby:");
            for n in &r.nearby {
                println!("  {:<28} ch {:>3}  {}%", n.ssid, n.channel.unwrap_or(0), n.signal_percent.unwrap_or(0));
            }
            Ok(())
        }
        NetCmd::Lan => {
            let r = kitbag_core::lan::scan()?;
            if j {
                return json(&r);
            }
            print!("{}", r.to_text());
            Ok(())
        }
        NetCmd::Hosts => {
            let h = kitbag_core::hosts::read()?;
            if j {
                return json(&h);
            }
            print!("{}", h.to_text());
            for e in h.suspicious() {
                println!("\nCheck line {}: {} is sent to {}. If you did not set this up, it may be unwanted.", e.line, e.names.join(", "), e.ip);
            }
            Ok(())
        }
        NetCmd::Listen => {
            let v = kitbag_core::listen::listeners()?;
            if j {
                return json(&v);
            }
            for l in &v {
                println!(
                    "{:>5}  {:<22} {:<8} {}  {}",
                    l.port,
                    format!("{} ({})", l.process, l.pid),
                    if l.exposed { "network" } else { "this PC" },
                    l.address,
                    l.note.clone().unwrap_or_default()
                );
            }
            Ok(())
        }
        NetCmd::Dns { host } => {
            let r = net::dns_lookup(&host);
            if j {
                return json(&r);
            }
            match r.error {
                Some(e) => Err(format!("{host}: {e}")),
                None => {
                    for a in &r.addresses {
                        println!("{a}");
                    }
                    println!("({} ms)", r.elapsed_ms);
                    Ok(())
                }
            }
        }
        NetCmd::Port { host, ports, timeout_ms, all } => {
            let list = net::parse_ports(&ports)?;
            let res = net::scan_ports(&host, &list, Duration::from_millis(timeout_ms), 64);
            if j {
                return json(&res);
            }
            for r in res.iter().filter(|r| all || r.open) {
                match (r.open, r.latency_ms) {
                    (true, Some(ms)) => println!("{:>5}  open    {ms} ms", r.port),
                    _ => println!("{:>5}  closed  {}", r.port, r.error.as_deref().unwrap_or("")),
                }
            }
            let open = res.iter().filter(|r| r.open).count();
            println!("{open} open / {} scanned", res.len());
            Ok(())
        }
        NetCmd::Shares => {
            println!("{}", platform::mapped_drives()?);
            Ok(())
        }
    }
}

fn disk_cmd(cmd: DiskCmd, j: bool) -> Result<(), String> {
    let p = Progress::new();
    match cmd {
        DiskCmd::Volumes => {
            let v = disk::volumes();
            if j {
                return json(&v);
            }
            for x in &v {
                let flag = match x.level {
                    Level::Ok => "",
                    Level::Warn => "  LOW SPACE",
                    Level::Critical => "  CRITICAL",
                };
                println!(
                    "{:<14} {:<8} {:<8} {:>10} free of {:>10} ({:>3.0}%){}",
                    x.mount,
                    x.fs,
                    x.kind,
                    human_bytes(x.free_bytes),
                    human_bytes(x.total_bytes),
                    x.percent_free,
                    flag
                );
            }
            Ok(())
        }
        DiskCmd::Health => {
            let d = platform::physical_disks()?;
            if j {
                return json(&d);
            }
            for x in &d {
                println!(
                    "{} [{} {}] {}  health: {} ({})",
                    x.name, x.media, x.bus, human_bytes(x.size_bytes), x.health, x.status
                );
                let opt = |v: Option<i64>, unit: &str| v.map(|n| format!("{n}{unit}")).unwrap_or_else(|| "n/a".into());
                println!(
                    "    temp {}  wear {}  power-on {}  read errors {}  write errors {}",
                    opt(x.temp_c, " C"),
                    opt(x.wear_pct, "%"),
                    opt(x.power_on_hours, " h"),
                    opt(x.read_errors, ""),
                    opt(x.write_errors, "")
                );
                for w in &x.warnings {
                    println!("    WARNING: {w}");
                }
            }
            Ok(())
        }
        DiskCmd::Tree { path, depth, top } => {
            let t = disk::scan_tree(&path, depth, &p);
            if j {
                return json(&t);
            }
            fn show(n: &disk::DirNode, total: u64, indent: usize, top: usize) {
                let pct = if total > 0 { n.size as f64 / total as f64 * 100.0 } else { 0.0 };
                println!("{}{:>10} {:>5.1}%  {}", "  ".repeat(indent), human_bytes(n.size), pct, n.name);
                for c in n.children.iter().take(top) {
                    show(c, total, indent + 1, top);
                }
            }
            show(&t, t.size, 0, top);
            println!("\n{} files, {} counted", t.files, human_bytes(t.size));
            if p.skipped() > 0 {
                println!("{} folder(s) could not be read (no access) and are not counted.", p.skipped());
            }
            Ok(())
        }
        DiskCmd::Large { path, min_mb, top, ext } => {
            let f = FileFilter { min_size: min_mb * 1_048_576, older_than_days: None, extension: ext };
            print_found(disk::find_files(&path, &f, top, &p), j)
        }
        DiskCmd::Old { path, days, min_mb, top } => {
            let f = FileFilter { min_size: min_mb * 1_048_576, older_than_days: Some(days), extension: None };
            print_found(disk::find_files(&path, &f, top, &p), j)
        }
        DiskCmd::Similar { path, distance } => {
            let r = kitbag_core::media::find_similar_images(&path, distance, &p);
            if j {
                return json(&r);
            }
            for (n, g) in r.groups.iter().enumerate() {
                println!("Group {}:", n + 1);
                for i in &g.images {
                    println!("  {}x{}  {}  {}", i.width, i.height, kitbag_core::system::human_bytes(i.size), i.path);
                }
            }
            println!("{} picture(s) checked, {} group(s), {} unreadable", r.images_checked, r.groups.len(), r.unreadable);
            Ok(())
        }
        DiskCmd::Bad { path } => {
            let v = kitbag_core::media::find_bad_files(&path, &p);
            if j {
                return json(&v);
            }
            for b in &v {
                println!("{}: {}", b.path, b.detail);
            }
            println!("{} problem file(s)", v.len());
            Ok(())
        }
        DiskCmd::Smart => {
            let v = kitbag_core::smart::read_all()?;
            if j {
                return json(&v);
            }
            for d in &v {
                println!("{:?}  {}  ({})", d.verdict, d.model, d.device);
                for n in &d.notes {
                    println!("    {n}");
                }
            }
            Ok(())
        }
        DiskCmd::Empty { path } => {
            let e = disk::find_empty_dirs(&path, &p);
            if j {
                return json(&e);
            }
            for d in &e {
                println!("{d}");
            }
            println!("{} empty folder(s)", e.len());
            Ok(())
        }
        DiskCmd::Dupes { path, min_mb } => {
            let g = disk::find_duplicates(&path, min_mb * 1_048_576, &p);
            if j {
                return json(&g);
            }
            for x in &g {
                println!("{} x {} (wasted {})", x.paths.len(), human_bytes(x.size), human_bytes(x.wasted));
                for f in &x.paths {
                    println!("    {f}");
                }
            }
            let wasted: u64 = g.iter().map(|x| x.wasted).sum();
            println!("{} group(s), {} reclaimable", g.len(), human_bytes(wasted));
            Ok(())
        }
        DiskCmd::Cleanup { ids, apply, yes } => cleanup(ids, apply, yes, &p, j),
        DiskCmd::Speed { dir, mb } => {
            let r = disk::speed_test(&dir, mb, &p)?;
            if j {
                return json(&r);
            }
            println!("Sequential write: {:>8.1} MB/s", r.write_mb_s);
            println!("Sequential read:  {:>8.1} MB/s", r.read_mb_s);
            println!("Random 4K reads:  {:>8.0} IOPS", r.rand_read_4k_iops);
            println!("({})", r.note);
            Ok(())
        }
        DiskCmd::Scan { path, slow_ms } => {
            let r = disk::read_scan(&path, slow_ms, &p);
            if j {
                return json(&r);
            }
            println!("Read {} file(s), {}", r.files, human_bytes(r.bytes));
            for e in &r.errors {
                println!("ERROR  {} @{}: {}", e.path, e.offset, e.detail);
            }
            for s in &r.slow {
                println!("SLOW   {} @{}: {}", s.path, s.offset, s.detail);
            }
            if r.errors.is_empty() && r.slow.is_empty() {
                println!("No read problems found.");
            }
            Ok(())
        }
        DiskCmd::Longpaths { path, limit } => {
            let v = disk::find_long_paths(&path, limit, &p);
            if j {
                return json(&v);
            }
            for (n, s) in v.iter().take(500) {
                println!("{n:>4}  {s}");
            }
            println!("{} path(s) over {limit} characters", v.len());
            Ok(())
        }
        DiskCmd::Perms { path } => {
            println!("{}", platform::permissions(&path)?);
            Ok(())
        }
    }
}

fn print_found(v: Vec<disk::FoundFile>, j: bool) -> Result<(), String> {
    if j {
        return json(&v);
    }
    for f in &v {
        let age = f.age_days.map(|d| format!("{d}d")).unwrap_or_else(|| "?".into());
        println!("{:>10}  {:>6}  {}", human_bytes(f.size), age, f.path);
    }
    println!("{} file(s)", v.len());
    Ok(())
}

fn cleanup(ids: Vec<String>, apply: bool, yes: bool, p: &Progress, j: bool) -> Result<(), String> {
    let targets = disk::cleanup_targets();
    let selected: Vec<_> = if ids.is_empty() {
        targets.iter().collect()
    } else if ids.iter().any(|i| i == "all") {
        targets.iter().collect()
    } else {
        let mut v = Vec::new();
        for id in &ids {
            match targets.iter().find(|t| t.id == id) {
                Some(t) => v.push(t),
                None => return Err(format!("unknown target '{id}' (run without ids to list them)")),
            }
        }
        v
    };
    let sizes: Vec<_> = selected.iter().map(|t| disk::measure_target(t, p)).collect();
    if j && !apply {
        let out: Vec<_> = selected
            .iter()
            .zip(&sizes)
            .map(|(t, s)| serde_json::json!({"id": t.id, "name": t.name, "files": s.files, "bytes": s.bytes}))
            .collect();
        return json(&out);
    }
    for (t, s) in selected.iter().zip(&sizes) {
        println!("{:<14} {:<34} {:>7} files {:>10}", t.id, t.name, s.files, human_bytes(s.bytes));
    }
    let total: u64 = sizes.iter().map(|s| s.bytes).sum();
    println!("Total: {}", human_bytes(total));
    if !apply {
        println!("\nDry run only. Add --apply (and the target ids) to delete.");
        return Ok(());
    }
    if ids.is_empty() {
        return Err("name the targets to clean (or `all`), e.g. `kb disk cleanup user-temp --apply`".into());
    }
    if !yes {
        print!("\nDelete these files permanently? Type YES to continue: ");
        std::io::stdout().flush().ok();
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
        if line.trim() != "YES" {
            return Err("cancelled".into());
        }
    }
    let mut freed = 0u64;
    let mut files = 0u64;
    let mut errors = 0u64;
    for t in selected {
        let s = disk::clean_target(t, p);
        freed += s.bytes;
        files += s.files;
        errors += s.errors;
    }
    println!("Removed {files} file(s), freed {} ({errors} skipped: in use or no permission)", human_bytes(freed));
    Ok(())
}

fn util(cmd: UtilCmd, j: bool) -> Result<(), String> {
    match cmd {
        UtilCmd::Hash { file } => {
            let h = files::hash_file(&file)?;
            if j {
                json(&h)
            } else {
                println!("SHA-256: {}\nMD5:     {}\nSize:    {} bytes", h.sha256, h.md5, h.size);
                Ok(())
            }
        }
        UtilCmd::Subnet { cidr } => {
            let s = subnet::calculate(&cidr)?;
            if j {
                json(&s)
            } else {
                println!("{}", s.to_text());
                Ok(())
            }
        }
        UtilCmd::Pass { length, no_symbols } => {
            println!("{}", password::generate(length, !no_symbols)?);
            Ok(())
        }
    }
}
