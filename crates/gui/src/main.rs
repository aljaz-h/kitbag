// No console window next to the GUI in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod charts;
mod table;
mod ui_new;
mod ui_org;
mod ui_support;
mod ui_temps;
mod pages;
mod theme;
mod widgets;
mod gallery;
mod ui_disk;
mod ui_home;
mod ui_net;
mod ui_sys;
mod ui_util;
mod export;
mod ui_win;
mod ui_win2;
mod ui_diag;
mod ui_settings;
mod ui_update;

use eframe::egui::{self, RichText};
use kitbag_core::disk::{self, CleanupStats, CleanupTarget, DirNode, DupGroup, FoundFile, Progress, ReadScanReport, SpeedResult, VolumeInfo};
use kitbag_core::platform::PhysicalDisk;
use kitbag_core::system::{self, IoProc, ProcInfo};
use kitbag_core::{files, net, password, report};
use pages::{Category, Page};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// Results sent from worker threads back to the UI thread.
enum Msg {
    Doctor(Vec<net::Check>, String),
    Ports(Vec<net::PortResult>),
    Dns(net::DnsResult),
    Trace(kitbag_core::trace::TraceResult),
    Shares(Result<String, String>),
    Hash(Result<files::FileHashes, String>),
    Report(String),
    Procs(Vec<ProcInfo>),
    IoProcs(Vec<IoProc>),
    Health(Result<Vec<PhysicalDisk>, String>),
    /// The scan result and how many folders could not be read.
    Tree(DirNode, u64),
    Large(Vec<FoundFile>),
    Dupes(Vec<DupGroup>),
    Empty(Vec<String>),
    Security(Result<Vec<kitbag_core::security::SecurityCheck>, String>),
    Accounts(Result<kitbag_core::accounts::AccountsReport, String>),
    Devices(Result<kitbag_core::devices::DevicesReport, String>),
    Printers(Result<Vec<kitbag_core::printers::PrinterInfo>, String>),
    Programs(Result<Vec<kitbag_core::software::Program>, String>),
    Updates(Result<Vec<kitbag_core::software::Update>, String>),
    Battery(Result<kitbag_core::battery::BatteryInfo, String>),
    Services(Result<Vec<kitbag_core::services::ServiceInfo>, String>),
    Hardware(Result<kitbag_core::hardware::Inventory, String>),
    PublicIp(Result<kitbag_core::publicip::PublicIp, String>),
    Tasks(Result<Vec<kitbag_core::tasks::TaskInfo>, String>),
    /// A background job panicked; the text is the panic message.
    Failed(String),
    Compliance(Result<kitbag_core::compliance::ComplianceReport, String>),
    SelfCheck(Vec<kitbag_core::security::SecurityCheck>),
    Update(Result<kitbag_core::update::Status, String>),
    Upd(ui_update::UpdMsg),
    /// Result of the automatic check at start; does not touch the busy flag.
    UpdateAuto(Result<kitbag_core::update::Status, String>),
    Lan(Result<kitbag_core::lan::ScanResult, String>),
    Startup(Result<Vec<kitbag_core::startup::StartupItem>, String>),
    Events(Result<Vec<kitbag_core::eventlog::EventItem>, String>),
    Wifi(Result<kitbag_core::wifi::WifiReport, String>),
    Listen(Result<Vec<kitbag_core::listen::Listener>, String>),
    Repaired(Result<kitbag_core::repair::RepairResult, String>),
    Smart(Result<Vec<kitbag_core::smart::SmartDisk>, String>),
    Similar(kitbag_core::media::SimilarReport),
    Bad(Vec<kitbag_core::media::BadFile>),
    CleanupMeasured(Vec<CleanupStats>),
    CleanupDone(CleanupStats),
    Speed(Result<SpeedResult, String>),
    Scan(ReadScanReport),
    LongPaths(Vec<(usize, String)>),
    Perms(Result<String, String>),
    Tool(&'static str, Result<kitbag_core::diag::ToolReport, String>),
    Snap(Result<(kitbag_core::snapshot::Snapshot, PathBuf), String>),
}

struct App {
    page: Page,
    open_cat: Option<Category>,
    nav_filter: String,
    toasts: Vec<crate::widgets::Toast>,
    settings: kitbag_core::settings::Settings,
    palette_open: bool,
    palette_query: String,
    palette_sel: usize,
    prev_crash: Option<ui_support::PrevCrash>,
    temps: ui_temps::SharedTemps,
    compliance: Option<Result<kitbag_core::compliance::ComplianceReport, String>>,
    baseline_path: String,
    selfcheck: Option<Vec<kitbag_core::security::SecurityCheck>>,
    update_status: Option<Result<kitbag_core::update::Status, String>>,
    upd: ui_update::UpdState,
    upd_confirmed: bool,
    upd_notice: Option<String>,
    proxy_input: String,
    audit_verify: Option<Result<kitbag_core::audit::Verification, String>>,
    env_shell: Arc<std::sync::Mutex<Option<kitbag_core::selfcheck::Shell>>>,
    startup_done: bool,
    temps_seen: Arc<std::sync::atomic::AtomicU64>,
    temps_running: Arc<std::sync::atomic::AtomicBool>,
    page_error: Option<(Page, String)>,

    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    busy: bool,
    job_name: String,
    progress: Arc<Progress>,
    status: String,

    // system
    summary: system::SystemSummary,
    volumes: Vec<VolumeInfo>,
    procs: Vec<ProcInfo>,
    io_procs: Option<Vec<IoProc>>,

    // network
    checks: Vec<net::Check>,
    diagnosis: String,
    trace_host: String,
    trace_result: Option<kitbag_core::trace::TraceResult>,
    dns_host: String,
    dns_result: Option<net::DnsResult>,
    port_host: String,
    port_spec: String,
    show_closed: bool,
    port_results: Vec<net::PortResult>,
    shares: Option<Result<String, String>>,

    // disk (one shared target path for the path-based tools)
    disk_path: String,
    health: Option<Result<Vec<PhysicalDisk>, String>>,
    tree: Option<DirNode>,
    tree_skipped: u64,
    tree_depth: usize,
    large_min_mb: u64,
    large_days: u64,
    large_ext: String,
    large_top: usize,
    large: Option<Vec<FoundFile>>,
    dup_min_mb: u64,
    dupes: Option<Vec<DupGroup>>,
    cleanup_targets: Vec<CleanupTarget>,
    cleanup_stats: Vec<Option<CleanupStats>>,
    cleanup_sel: Vec<bool>,
    cleanup_confirm: bool,
    cleanup_result: Option<CleanupStats>,
    empty_dirs: Option<Vec<String>>,
    security: Option<Result<Vec<kitbag_core::security::SecurityCheck>, String>>,
    accounts: Option<Result<kitbag_core::accounts::AccountsReport, String>>,
    devices: Option<Result<kitbag_core::devices::DevicesReport, String>>,
    printers: Option<Result<Vec<kitbag_core::printers::PrinterInfo>, String>>,
    programs: Option<Result<Vec<kitbag_core::software::Program>, String>>,
    updates: Option<Result<Vec<kitbag_core::software::Update>, String>>,
    software_filter: String,
    ping_host: String,
    live: Arc<std::sync::Mutex<Vec<system::LiveSample>>>,
    live_seen: Arc<std::sync::atomic::AtomicU64>,
    live_running: Arc<std::sync::atomic::AtomicBool>,
    ping_running: Arc<std::sync::atomic::AtomicBool>,
    ping_samples: Arc<std::sync::Mutex<Vec<Option<f64>>>>,
    export_msg: Option<Result<std::path::PathBuf, String>>,
    battery: Option<Result<kitbag_core::battery::BatteryInfo, String>>,
    health_report: Arc<std::sync::Mutex<ui_new::HealthState>>,
    health_started: bool,
    tables: std::collections::HashMap<String, table::TableState>,
    tasks: Option<Result<Vec<kitbag_core::tasks::TaskInfo>, String>>,
    tasks_all: bool,
    lan: Option<Result<kitbag_core::lan::ScanResult, String>>,
    hosts: Option<Result<kitbag_core::hosts::HostsFile, String>>,
    services: Option<Result<Vec<kitbag_core::services::ServiceInfo>, String>>,
    services_filter: String,
    startup_filter: String,
    hardware: Option<Result<kitbag_core::hardware::Inventory, String>>,
    public_ip: Option<Result<kitbag_core::publicip::PublicIp, String>>,
    startup: Option<Result<Vec<kitbag_core::startup::StartupItem>, String>>,
    events: Option<Result<Vec<kitbag_core::eventlog::EventItem>, String>>,
    events_days: u32,
    wifi: Option<Result<kitbag_core::wifi::WifiReport, String>>,
    listen: Option<Result<Vec<kitbag_core::listen::Listener>, String>>,
    repair_confirm: Option<&'static str>,
    tool_reports: std::collections::HashMap<&'static str, Result<kitbag_core::diag::ToolReport, String>>,
    page_note: Option<String>,
    snap_label: String,
    snap_msg: Option<String>,
    snap_list: Vec<(String, String, PathBuf)>,
    snap_a: usize,
    snap_b: usize,
    snap_diff: Option<Result<kitbag_core::diag::ToolReport, String>>,
    snap_loaded: bool,
    about_tex: Option<egui::TextureHandle>,
    license_open: bool,
    notes_cache: Option<Vec<kitbag_core::store::Note>>,
    toolbox_found: Option<Vec<Option<PathBuf>>>,
    summary_text: String,
    summary_technical: bool,
    note_input: String,
    note_msg: Option<String>,
    help_query: String,
    help_sel: Option<&'static str>,
    scripts: Option<(Vec<kitbag_core::scriptrunner::Script>, Option<String>)>,
    script_confirm: Option<String>,
    repair_result: Option<Result<kitbag_core::repair::RepairResult, String>>,
    is_admin: bool,
    smart: Option<Result<Vec<kitbag_core::smart::SmartDisk>, String>>,
    similar: Option<kitbag_core::media::SimilarReport>,
    similar_dist: u32,
    bad_files: Option<Vec<kitbag_core::media::BadFile>>,
    speed_mb: u64,
    speed: Option<Result<SpeedResult, String>>,
    scan_slow_ms: u64,
    scan: Option<ReadScanReport>,
    long_limit: usize,
    long_paths: Option<Vec<(usize, String)>>,
    perms: Option<Result<String, String>>,

    // utilities
    hash_path: String,
    hash_result: Option<Result<files::FileHashes, String>>,
    cidr: String,
    pw_len: usize,
    pw_symbols: bool,
    pw_out: String,

    // report
    report_text: String,
    report_path: String,
}

fn home_dir() -> String {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".into())
}

impl App {
    fn new() -> Self {
        let (tx, rx) = channel();
        let volumes = disk::volumes();
        let targets = disk::cleanup_targets();
        let n = targets.len();
        let default_path = if cfg!(windows) {
            volumes
                .iter()
                .find(|v| v.mount.to_uppercase().starts_with("C:"))
                .map(|v| v.mount.clone())
                .unwrap_or_else(home_dir)
        } else {
            home_dir()
        };
        Self {
            page: Page::Home,
            open_cat: None,
            nav_filter: String::new(),
            toasts: Vec::new(),
            settings: kitbag_core::settings::Settings::load(),
            palette_open: false,
            palette_query: String::new(),
            palette_sel: 0,
            prev_crash: ui_support::PrevCrash::detect(),
            temps: Default::default(),
            compliance: None,
            baseline_path: String::new(),
            selfcheck: None,
            update_status: None,
            upd: Default::default(),
            upd_confirmed: false,
            upd_notice: None,
            proxy_input: String::new(),
            audit_verify: None,
            env_shell: Arc::new(std::sync::Mutex::new(None)),
            startup_done: false,
            temps_seen: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            temps_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            page_error: None,
            tx,
            rx,
            busy: false,
            job_name: String::new(),
            progress: Arc::new(Progress::new()),
            status: String::new(),
            summary: system::summary(),
            volumes,
            procs: Vec::new(),
            io_procs: None,
            checks: Vec::new(),
            diagnosis: String::new(),
            trace_host: "example.com".into(),
            trace_result: None,
            dns_host: "example.com".into(),
            dns_result: None,
            port_host: "127.0.0.1".into(),
            port_spec: "22,80,443,3389,8000-8010".into(),
            show_closed: false,
            port_results: Vec::new(),
            shares: None,
            disk_path: default_path,
            health: None,
            tree: None,
            tree_skipped: 0,
            tree_depth: 3,
            large_min_mb: 100,
            large_days: 0,
            large_ext: String::new(),
            large_top: 50,
            large: None,
            dup_min_mb: 1,
            dupes: None,
            cleanup_targets: targets,
            cleanup_stats: vec![None; n],
            cleanup_sel: vec![false; n],
            cleanup_confirm: false,
            cleanup_result: None,
            empty_dirs: None,
            security: None,
            accounts: None,
            devices: None,
            printers: None,
            programs: None,
            updates: None,
            software_filter: String::new(),
            ping_host: "1.1.1.1".into(),
            live: Arc::new(std::sync::Mutex::new(Vec::new())),
            live_seen: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            live_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            ping_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            ping_samples: Arc::new(std::sync::Mutex::new(Vec::new())),
            export_msg: None,
            battery: None,
            health_report: Arc::new(std::sync::Mutex::new(ui_new::HealthState::default())),
            health_started: false,
            tables: std::collections::HashMap::new(),
            tasks: None,
            tasks_all: false,
            lan: None,
            hosts: None,
            services: None,
            services_filter: String::new(),
            startup_filter: String::new(),
            hardware: None,
            public_ip: None,
            startup: None,
            events: None,
            events_days: 7,
            wifi: None,
            listen: None,
            repair_confirm: None,
            tool_reports: Default::default(),
            page_note: None,
            snap_label: String::new(),
            snap_msg: None,
            snap_list: Vec::new(),
            snap_a: 1,
            snap_b: 0,
            snap_diff: None,
            snap_loaded: false,
            about_tex: None,
            license_open: false,
            notes_cache: None,
            toolbox_found: None,
            summary_text: String::new(),
            summary_technical: false,
            note_input: String::new(),
            note_msg: None,
            help_query: String::new(),
            help_sel: None,
            scripts: None,
            script_confirm: None,
            repair_result: None,
            is_admin: kitbag_core::repair::is_admin(),
            smart: None,
            similar: None,
            similar_dist: 5,
            bad_files: None,
            speed_mb: 256,
            speed: None,
            scan_slow_ms: 500,
            scan: None,
            long_limit: 260,
            long_paths: None,
            perms: None,
            hash_path: String::new(),
            hash_result: None,
            cidr: "192.168.1.10/24".into(),
            pw_len: 16,
            pw_symbols: true,
            pw_out: password::generate(16, true).unwrap_or_default(),
            report_text: String::new(),
            report_path: format!("{}{}kitbag-report.txt", home_dir(), std::path::MAIN_SEPARATOR),
        }
    }

    /// Optional launch shortcut: `KITBAG_PAGE=diskspace kitbag` opens that tool directly
    /// (page names are the enum names, case-insensitive). `KITBAG_AUTORUN=1` also starts
    /// the page's main scan; handy for shortcuts and screenshots.
    fn apply_launch_options(&mut self, ctx: &egui::Context) {
        #[cfg(feature = "update-test")]
        if let Ok(v) = std::env::var("KITBAG_FAKE_UPDATE") {
            // Screenshots and manual checks of the update card only.
            self.update_status = Some(Ok(kitbag_core::update::Status::Available(kitbag_core::update::Info {
                version: v,
                page: "https://github.com/aljaz-h/kitbag/releases/tag/v9.9.9".into(),
                url: String::new(),
                sha256: "0".repeat(64),
                size: 7_200_000,
                msi_sha256: "0".repeat(64),
                msi_size: 6_000_000,
                notes: "Faster scans.\nBetter accessibility.".into(),
                published: "2026-12-10".into(),
            })));
        }
        if let Ok(p) = std::env::var("KITBAG_PATH") {
            self.disk_path = p;
        }
        let Ok(want) = std::env::var("KITBAG_PAGE") else {
            // No page asked for on the command line: honour the start page from Settings.
            if let Some(p) = self.settings.start_page.as_deref().and_then(Page::from_id) {
                self.go(p);
            }
            return;
        };
        let want = want.to_lowercase();
        let found = Page::from_id(&want);
        let Some(page) = found else { return };
        self.go(page);
        if std::env::var_os("KITBAG_AUTORUN").is_some() {
            match page {
                Page::NetDoctor => self.start_doctor(ctx),
                Page::DiskSpace => self.start_tree(ctx),
                Page::DiskCleanup => self.start_measure_cleanup(ctx),
                Page::Report => self.start_report(ctx),
                Page::NetPing => self.start_ping(ctx),
                Page::HealthCheck => self.start_health_check(ctx),
                Page::NetHosts => self.hosts = Some(kitbag_core::hosts::read()),
                Page::SysTasks => {
                    self.spawn(ctx, "Reading scheduled tasks", |_| Msg::Tasks(kitbag_core::tasks::list(false)));
                }
                Page::NetLan => {
                    self.spawn(ctx, "Scanning the local network", |_| Msg::Lan(kitbag_core::lan::scan()));
                }
                Page::DiskVolumes => self.start_health(ctx),
                Page::DiskSpeed => {
                    let (dir, mb) = (self.target_path(), self.speed_mb);
                    self.spawn(ctx, "Testing drive speed", move |p| Msg::Speed(disk::speed_test(&dir, mb, p)));
                }
                _ => {
                    if let Some(id) = ui_diag::page_tool(page).or(ui_diag::embedded_tool(page)) {
                        self.start_tool(ctx, id);
                    }
                }
            }
        }
    }

    /// Navigate to a page and expand its sidebar group.
    fn go(&mut self, page: Page) {
        if page != Page::Home && !self.settings.is_favourite(&page.id()) {
            self.settings.touch_recent(&page.id());
            let _ = self.settings.save();
        }
        self.page = page;
        self.page_error = None;
        // Pages that read files cache the result; reopening the page refreshes it.
        self.snap_loaded = false;
        self.notes_cache = None;
        self.toolbox_found = None;
        kitbag_core::crash::set_context(&format!("page: {}", page.title()));
        self.open_cat = page.category();
        self.status.clear();
    }

    /// Run `job` on a background thread; the UI stays responsive and can cancel.
    fn spawn<F>(&mut self, ctx: &egui::Context, name: &str, job: F)
    where
        F: FnOnce(&Progress) -> Msg + Send + 'static,
    {
        self.busy = true;
        self.job_name = name.into();
        self.status.clear();
        let prog = Arc::new(Progress::new());
        self.progress = prog.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let label = name.to_string();
        kitbag_core::crash::log(&format!("start: {label}"));
        let started = std::thread::Builder::new().name(format!("job: {label}")).spawn(move || {
            let msg = match kitbag_core::crash::guard(|| job(&prog)) {
                Ok(m) => m,
                Err(e) => Msg::Failed(format!("{label} failed: {e}")),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
        if started.is_err() {
            self.busy = false;
            self.status = format!("Could not start {name}");
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            if !matches!(msg, Msg::UpdateAuto(_) | Msg::Upd(_)) {
                self.busy = false;
            }
            match msg {
                Msg::Doctor(c, d) => {
                    self.checks = c;
                    self.diagnosis = d;
                }
                Msg::Ports(r) => self.port_results = r,
                Msg::Dns(r) => self.dns_result = Some(r),
                Msg::Trace(r) => self.trace_result = Some(r),
                Msg::Shares(r) => self.shares = Some(r),
                Msg::Hash(r) => self.hash_result = Some(r),
                Msg::Report(t) => self.report_text = t,
                Msg::Procs(p) => self.procs = p,
                Msg::IoProcs(p) => self.io_procs = Some(p),
                Msg::Health(h) => self.health = Some(h),
                Msg::Tree(t, skipped) => {
                    self.tree = Some(t);
                    self.tree_skipped = skipped;
                }
                Msg::Large(l) => self.large = Some(l),
                Msg::Dupes(d) => self.dupes = Some(d),
                Msg::Empty(e) => self.empty_dirs = Some(e),
                Msg::Security(r) => self.security = Some(r),
                Msg::Accounts(r) => self.accounts = Some(r),
                Msg::Devices(r) => self.devices = Some(r),
                Msg::Printers(r) => self.printers = Some(r),
                Msg::Programs(r) => self.programs = Some(r),
                Msg::Updates(r) => self.updates = Some(r),
                Msg::Battery(r) => self.battery = Some(r),
                Msg::Services(r) => self.services = Some(r),
                Msg::Hardware(r) => self.hardware = Some(r),
                Msg::PublicIp(r) => self.public_ip = Some(r),
                Msg::Tasks(r) => self.tasks = Some(r),
                Msg::Compliance(r) => self.compliance = Some(r),
                Msg::SelfCheck(r) => self.selfcheck = Some(r),
                Msg::Upd(m) => self.on_upd_msg(ctx, m),
                Msg::Update(r) | Msg::UpdateAuto(r) => {
                    self.settings.last_update_check = kitbag_core::timefmt::now_unix();
                    self.settings.last_update_result = Some(match &r {
                        Ok(s) => kitbag_core::update::summarise(s),
                        Err(e) => e.clone(),
                    });
                    let _ = self.settings.save();
                    self.update_status = Some(r);
                }
                Msg::Failed(e) => {
                    kitbag_core::crash::log(&e);
                    self.status = e;
                }
                Msg::Lan(r) => self.lan = Some(r),
                Msg::Startup(r) => self.startup = Some(r),
                Msg::Events(r) => self.events = Some(r),
                Msg::Wifi(r) => self.wifi = Some(r),
                Msg::Listen(r) => self.listen = Some(r),
                Msg::Repaired(r) => self.repair_result = Some(r),
                Msg::Tool(id, r) => {
                    self.tool_reports.insert(id, r);
                }
                Msg::Snap(r) => {
                    self.snap_msg = Some(match r {
                        Ok((s, p)) => format!("Saved \"{}\" ({} items) to {}", s.label, s.metrics.len() + s.lists.values().map(|l| l.len()).sum::<usize>(), p.display()),
                        Err(e) => e,
                    });
                    self.snap_list = kitbag_core::snapshot::list();
                    self.snap_loaded = true;
                    self.snap_a = if self.snap_list.len() > 1 { 1 } else { 0 };
                    self.snap_b = 0;
                    self.snap_diff = None;
                }
                Msg::Smart(r) => self.smart = Some(r),
                Msg::Similar(r) => self.similar = Some(r),
                Msg::Bad(b) => self.bad_files = Some(b),
                Msg::CleanupMeasured(s) => {
                    self.cleanup_stats = s.into_iter().map(Some).collect();
                }
                Msg::CleanupDone(s) => {
                    self.cleanup_result = Some(s);
                    self.cleanup_stats = vec![None; self.cleanup_targets.len()];
                    self.volumes = disk::volumes();
                }
                Msg::Speed(r) => self.speed = Some(r),
                Msg::Scan(r) => self.scan = Some(r),
                Msg::LongPaths(l) => self.long_paths = Some(l),
                Msg::Perms(r) => self.perms = Some(r),
            }
            // A cancelled scan returns whatever it had found so far; say so on every page.
            if self.progress.is_cancelled() {
                self.status = "Cancelled - results are incomplete".into();
            }
        }
    }

    // ---- job starters (also used by the Home quick actions) ----

    fn start_doctor(&mut self, ctx: &egui::Context) {
        self.spawn(ctx, "Network doctor", |_| {
            let c = net::network_doctor();
            let d = net::diagnose(&c);
            Msg::Doctor(c, d)
        });
    }

    fn start_report(&mut self, ctx: &egui::Context) {
        self.spawn(ctx, "Building report", |_| Msg::Report(report::build().to_text()));
    }

    fn start_tree(&mut self, ctx: &egui::Context) {
        let path = PathBuf::from(self.disk_path.trim().trim_matches('"'));
        let depth = self.tree_depth;
        self.spawn(ctx, "Scanning folder sizes", move |p| {
            let tree = disk::scan_tree(&path, depth, p);
            Msg::Tree(tree, p.skipped())
        });
    }

    fn start_measure_cleanup(&mut self, ctx: &egui::Context) {
        let targets = self.cleanup_targets.clone();
        self.spawn(ctx, "Measuring cleanup targets", move |p| {
            Msg::CleanupMeasured(targets.iter().map(|t| disk::measure_target(t, p)).collect())
        });
    }

    fn start_health(&mut self, ctx: &egui::Context) {
        self.spawn(ctx, "Reading drive health", |_| Msg::Health(kitbag_core::platform::physical_disks()));
    }

    fn start_hash(&mut self, ctx: &egui::Context) {
        let p = PathBuf::from(self.hash_path.trim().trim_matches('"'));
        self.spawn(ctx, "Hashing file", move |_| Msg::Hash(files::hash_file(&p)));
    }

    fn target_path(&self) -> PathBuf {
        PathBuf::from(self.disk_path.trim().trim_matches('"'))
    }

    // ---- small shared widgets ----

    /// "Target" bar shared by all path-based disk tools, with a drive picker.
    fn path_bar(&mut self, ui: &mut egui::Ui) {
        use crate::widgets as w;
        w::card(ui, |ui| {
            w::field_label(ui, "Folder or drive");
            ui.horizontal(|ui| {
                let drives: Vec<String> = self.volumes.iter().map(|v| format!("{}  ({})", v.mount, v.kind)).collect();
                let pick_w = 160.0;
                w::input_mono(ui, &mut self.disk_path, "C:\\", "Folder to scan", ui.available_width() - pick_w - theme::S2);
                let mut sel = usize::MAX;
                let opts: Vec<&str> = drives.iter().map(|d| d.as_str()).collect();
                egui::ComboBox::from_id_salt("drivepick")
                    .selected_text("Drives")
                    .width(pick_w - 2.0 * ui.spacing().button_padding.x - ui.spacing().icon_width - ui.spacing().icon_spacing)
                    .show_ui(ui, |ui| {
                        for (i, o) in opts.iter().enumerate() {
                            ui.selectable_value(&mut sel, i, *o);
                        }
                    })
                    .response
                    .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, "Pick a drive"));
                if let Some(v) = self.volumes.get(sel) {
                    self.disk_path = v.mount.clone();
                }
            });
            ui.label(theme::muted("Type a path, pick a drive, or drag a folder onto the window."));
        });
    }

    /// A second action on a tool page (secondary button; disabled while a job runs).
    fn run_button_secondary(&self, ui: &mut egui::Ui, label: &str) -> bool {
        ui.add_enabled_ui(!self.busy, |ui| crate::widgets::btn(ui, egui_phosphor::regular::PLAY, label)).inner.clicked()
    }

    /// The main action of a tool page (primary button; disabled while a job runs).
    fn run_button(&self, ui: &mut egui::Ui, label: &str) -> bool {
        ui.add_enabled_ui(!self.busy, |ui| crate::widgets::primary(ui, egui_phosphor::regular::PLAY, label)).inner.clicked()
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        self.upd_tick(ctx);
        if !self.upd_confirmed {
            // First frame is up: if this is a freshly installed version, confirm it (so the
            // update is kept); if an update was interrupted, undo it.
            self.upd_confirmed = true;
            self.upd_notice = kitbag_core::selfupdate::flow::startup(env!("CARGO_PKG_VERSION"), true);
        }
        self.startup_tasks(ctx);
        self.palette_keys(ctx);
        if !self.health_started {
            self.health_started = true;
            self.start_health_check(ctx);
        }
        if self.busy {
            ctx.request_repaint_after(Duration::from_millis(150));
        }

        // Drag and drop: a folder/file lands in whichever tool is open.
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone())) {
            if self.page.uses_path() {
                self.disk_path = p.display().to_string();
            } else {
                self.hash_path = p.display().to_string();
                self.go(Page::UtilHash);
                self.start_hash(ctx);
            }
        }

        self.sidebar(ctx);
        self.status_bar(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::PAGE).inner_margin(egui::Margin { left: theme::PAGE_PAD, right: theme::PAGE_PAD, top: theme::S6, bottom: 0.0 }))
            .show(ctx, |ui| {
                let page_w = ui.available_width();
                egui::ScrollArea::vertical().auto_shrink([false, false]).max_width(page_w).show(ui, |ui| {
                  crate::widgets::centered(ui, page_w - theme::S3, |ui| {
                    let crumb = match self.page.category() {
                        Some(c) => format!("{} / {}", c.name(), self.page.title()),
                        None => String::new(),
                    };
                    let pinned = (!matches!(self.page, Page::Home | Page::Settings | Page::About | Page::Gallery)).then(|| self.settings.is_favourite(&self.page.id()));
                    // Home draws its own header (this PC's name and details).
                    if self.page != Page::Home && crate::widgets::page_header(ui, &crumb, self.page.title(), self.page.blurb(), pinned) {
                        self.settings.toggle_favourite(&self.page.id());
                        let _ = self.settings.save();
                    }
                    if self.page.uses_path() {
                        self.path_bar(ui);
                    }
                    self.admin_hint(ui, ctx);
                    if matches!(&self.page_error, Some((p, _)) if *p == self.page) {
                        self.page_error_card(ui);
                        return;
                    }
                    let page = self.page;
                    let drawn = kitbag_core::crash::guard(std::panic::AssertUnwindSafe(|| {
                    match page {
                        Page::Home => self.ui_home(ui, ctx),
                        Page::SysOverview => self.ui_sys_overview(ui, ctx),
                        Page::SysProcs => self.ui_sys_procs(ui, ctx),
                        Page::NetDoctor => self.ui_net_doctor(ui, ctx),
                        Page::NetTrace => self.ui_net_trace(ui, ctx),
                        Page::NetDns => self.ui_net_dns(ui, ctx),
                        Page::NetPorts => self.ui_net_ports(ui, ctx),
                        Page::NetShares => self.ui_net_shares(ui, ctx),
                        Page::DiskVolumes => self.ui_disk_volumes(ui, ctx),
                        Page::DiskSmart => self.ui_disk_smart(ui, ctx),
                        Page::SysSecurity => self.ui_sys_security(ui, ctx),
                        Page::SysAccounts => self.ui_sys_accounts(ui, ctx),
                        Page::SysDevices => self.ui_sys_devices(ui, ctx),
                        Page::SysPrinters => self.ui_sys_printers(ui, ctx),
                        Page::SysSoftware => self.ui_sys_software(ui, ctx),
                        Page::NetPing => self.ui_net_ping(ui, ctx),
                        Page::SysServices => self.ui_sys_services(ui, ctx),
                        Page::SysHardware => self.ui_sys_hardware(ui, ctx),
                        Page::SysBattery => self.ui_sys_battery(ui, ctx),
                        Page::NetPublicIp => self.ui_net_publicip(ui, ctx),
                        Page::SysStartup => self.ui_sys_startup(ui, ctx),
                        Page::SysEvents => self.ui_sys_events(ui, ctx),
                        Page::NetListen => self.ui_net_listen(ui, ctx),
                        Page::NetWifi => self.ui_net_wifi(ui, ctx),
                        Page::FixIt => self.ui_fixit(ui, ctx),
                        Page::DiskSpace => self.ui_disk_space(ui, ctx),
                        Page::DiskLarge => self.ui_disk_large(ui, ctx),
                        Page::DiskDupes => self.ui_disk_dupes(ui, ctx),
                        Page::DiskSimilar => self.ui_disk_similar(ui, ctx),
                        Page::DiskBad => self.ui_disk_bad(ui, ctx),
                        Page::DiskCleanup => self.ui_disk_cleanup(ui, ctx),
                        Page::DiskEmpty => self.ui_disk_empty(ui, ctx),
                        Page::DiskSpeed => self.ui_disk_speed(ui, ctx),
                        Page::DiskScan => self.ui_disk_scan(ui, ctx),
                        Page::DiskLongPaths => self.ui_disk_longpaths(ui, ctx),
                        Page::DiskPerms => self.ui_disk_perms(ui, ctx),
                        Page::UtilHash => self.ui_util_hash(ui, ctx),
                        Page::UtilSubnet => self.ui_util_subnet(ui),
                        Page::UtilPass => self.ui_util_pass(ui),
                        Page::Report => self.ui_util_report(ui, ctx),
                        Page::HealthCheck => self.ui_health(ui, ctx),
                        Page::SysTasks => self.ui_sys_tasks(ui, ctx),
                        Page::SysTemps => self.ui_sys_temps(ui, ctx),
                        Page::NetLan => self.ui_net_lan(ui, ctx),
                        Page::NetHosts => self.ui_net_hosts(ui, ctx),
                        Page::Support => self.ui_support(ui, ctx),
                        Page::Compliance => self.ui_compliance(ui, ctx),
                        Page::Settings => self.ui_settings(ui, ctx),
                        Page::About => self.ui_about(ui, ctx),
                        Page::Gallery => self.ui_gallery(ui, ctx),
                        Page::DiagSlow | Page::DiagCrashes | Page::DiagReliability | Page::DiagUpdate | Page::NetSpeed | Page::DiagStress | Page::DiagMemory | Page::DiagSoft | Page::DiagProcs | Page::Snapshots | Page::CustomerSummary | Page::Notes | Page::Help | Page::Toolbox => {
                            self.diag_page(ui, ctx);
                        }
                    }
                    self.diag_embedded(ui, ctx);
                    }));
                    if let Err(e) = drawn {
                        self.page_error = Some((page, e));
                    }
                    self.export_bar(ui, ctx);
                    ui.add_space(theme::PAGE_PAD);
                  });
                });
            });

        self.cleanup_confirm_window(ctx);
        self.repair_confirm_window(ctx);
        self.script_confirm_window(ctx);
        self.license_window(ctx);
        // Ctrl +/- zoom is built into egui; remember where the user left it.
        if (ctx.zoom_factor() - self.settings.zoom_clamped()).abs() > 0.001 {
            self.settings.zoom = ctx.zoom_factor();
            let _ = self.settings.save();
        }
        self.palette_window(ctx);
        self.crash_window(ctx);
        crate::widgets::show_toasts(ctx, &mut self.toasts);
    }

    /// Debug builds: KITBAG_CLICKS="x,y;x,y" clicks those points (one per second, starting after
    /// 3 s). Used to take design screenshots of pages after their tool has run.
    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // KITBAG_TABS=n presses Tab n times (one per frame) after 3 s, to check keyboard focus.
        if let Some(n) = std::env::var("KITBAG_TABS").ok().and_then(|v| v.parse::<usize>().ok()) {
            let t = ctx.input(|i| i.time);
            let done = ctx.data_mut(|d| *d.get_temp_mut_or(egui::Id::new("dbg-tabs"), 0usize));
            // No window manager under the screenshot X server, so say the window has focus.
            raw_input.focused = true;
            if t > 3.0 && done < n {
                raw_input.events.push(egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("dbg-tabs"), done + 1));
            }
            if done < n {
                let c = ctx.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(120));
                    c.request_repaint();
                });
            }
        }
        // KITBAG_CTRLK=1 opens the quick launcher once after 3 s.
        if std::env::var("KITBAG_CTRLK").is_ok() && ctx.input(|i| i.time) > 3.0 && !ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or(egui::Id::new("dbg-ctrlk"), false), true)) {
            raw_input.modifiers = egui::Modifiers::COMMAND;
            raw_input.events.push(egui::Event::Key { key: egui::Key::K, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
        }
        let Ok(spec) = std::env::var("KITBAG_CLICKS") else { return };
        let t = ctx.input(|i| i.time);
        let pts: Vec<egui::Pos2> = spec
            .split(';')
            .filter_map(|p| p.split_once(',').and_then(|(x, y)| Some(egui::pos2(x.trim().parse().ok()?, y.trim().parse().ok()?))))
            .collect();
        if t < 0.5 && !ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or(egui::Id::new("dbg-ticker"), false), true)) {
            // Keep frames coming while the clicks play out.
            let c = ctx.clone();
            std::thread::spawn(move || {
                for _ in 0..200 {
                    std::thread::sleep(Duration::from_millis(100));
                    c.request_repaint();
                }
            });
        }
        let k = ((t - 3.0) / 1.0).floor();
        if k < 0.0 {
            return;
        }
        let k = k as usize;
        // Step 2n moves and presses, step 2n+1 releases (a click needs two frames).
        let step = ctx.data_mut(|d| *d.get_temp_mut_or(egui::Id::new("dbg-clicks"), 0usize));
        if step / 2 < pts.len() && step / 2 <= k {
            let pos = pts[step / 2];
            raw_input.events.push(egui::Event::PointerMoved(pos));
            raw_input.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: step.is_multiple_of(2), modifiers: Default::default() });
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("dbg-clicks"), step + 1));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        kitbag_core::crash::log("clean exit");
        kitbag_core::crash::session_end();
    }
}

impl App {
    /// Grouped navigation: categories are collapsed, only the active one is open.
    fn sidebar(&mut self, ctx: &egui::Context) {
        use crate::widgets::{sidebar_group, sidebar_row};
        let mut goto: Option<Page> = None;
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(theme::SIDEBAR_W)
            .frame(egui::Frame::none().fill(theme::SIDEBAR).inner_margin(egui::Margin { left: theme::S3, right: theme::S3, top: theme::S4, bottom: theme::S2 }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(theme::S1);
                    ui.label(theme::semibold("Kitbag", 18.0).color(theme::TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if crate::widgets::icon_button(ui, egui_phosphor::regular::INFO, "About Kitbag: version, licence and credits").clicked() {
                            goto = Some(Page::About);
                        }
                        if crate::widgets::icon_button(ui, egui_phosphor::regular::GEAR, "Settings").clicked() {
                            goto = Some(Page::Settings);
                        }
                    });
                });
                crate::widgets::text_row(ui, |ui| {
                    ui.add_space(theme::S1);
                    ui.label(theme::muted("IT troubleshooting toolkit"));
                });
                ui.add_space(theme::S3);
                crate::widgets::search(ui, &mut self.nav_filter, "Search tools", "Search tools");
                ui.add_space(theme::S2);

                let filter = self.nav_filter.trim().to_lowercase();
                let current = self.page;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if !filter.is_empty() {
                        // Search mode: a flat list of matching tools, best matches first.
                        let mut hits: Vec<Page> = Page::all().into_iter().filter(|p| *p != Page::Home && p.matches(&filter)).collect();
                        hits.sort_by_key(|p| p.match_rank(&filter));
                        for page in &hits {
                            if sidebar_row(ui, current == *page, page.icon(), page.title(), 0.0).clicked() {
                                goto = Some(*page);
                            }
                        }
                        if hits.is_empty() {
                            ui.label(theme::muted("No tools match."));
                        }
                        return;
                    }

                    if sidebar_row(ui, current == Page::Home, Page::Home.icon(), "Home", 0.0).clicked() {
                        goto = Some(Page::Home);
                    }
                    #[cfg(debug_assertions)]
                    if sidebar_row(ui, current == Page::Gallery, Page::Gallery.icon(), "Component gallery", 0.0).clicked() {
                        goto = Some(Page::Gallery);
                    }
                    let heading = |ui: &mut egui::Ui, text: &str| {
                        ui.add_space(theme::S2);
                        ui.horizontal(|ui| {
                            ui.add_space(theme::S3);
                            ui.label(theme::muted(text));
                        });
                    };
                    let favs: Vec<Page> = self.settings.favourites.iter().filter_map(|id| Page::from_id(id)).collect();
                    if !favs.is_empty() {
                        heading(ui, "Favourites");
                        for page in &favs {
                            if sidebar_row(ui, current == *page, page.icon(), page.title(), 0.0).clicked() {
                                goto = Some(*page);
                            }
                        }
                    }
                    let recents: Vec<Page> = self
                        .settings
                        .recents
                        .iter()
                        .filter_map(|id| Page::from_id(id))
                        .filter(|p| !favs.contains(p) && *p != Page::Home)
                        .take(4)
                        .collect();
                    if !recents.is_empty() {
                        heading(ui, "Recent");
                        for page in &recents {
                            if sidebar_row(ui, current == *page, page.icon(), page.title(), 0.0).clicked() {
                                goto = Some(*page);
                            }
                        }
                    }
                    heading(ui, "Tools");
                    for cat in Category::ALL {
                        let open = self.open_cat == Some(cat);
                        if sidebar_group(ui, open, cat.icon(), cat.name(), theme::MUTED).clicked() {
                            self.open_cat = if open { None } else { Some(cat) };
                        }
                        if open {
                            for page in cat.pages() {
                                if sidebar_row(ui, current == *page, "", page.title(), theme::S6 + theme::S1).clicked() {
                                    goto = Some(*page);
                                }
                            }
                        }
                    }
                });
            });
        if let Some(p) = goto {
            self.go(p);
            self.nav_filter.clear();
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status")
            .exact_height(36.0)
            .frame(egui::Frame::none().fill(theme::SIDEBAR).stroke(egui::Stroke::new(1.0_f32, theme::BORDER)).inner_margin(egui::Margin::symmetric(theme::S4, 0.0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if self.busy {
                        ui.add(egui::Spinner::new().size(14.0).color(theme::ACCENT));
                        ui.label(RichText::new(&self.job_name).size(theme::T_LABEL).color(theme::TEXT));
                        let p = &self.progress;
                        if p.items() > 0 || p.bytes() > 0 {
                            ui.label(theme::muted(format!("{} items, {}", p.items(), system::human_bytes(p.bytes()))));
                        }
                        if crate::widgets::button_sized(ui, crate::widgets::Kind::Ghost, egui_phosphor::regular::X, "Cancel", 28.0).clicked() {
                            self.progress.cancel();
                        }
                    } else if !self.status.is_empty() {
                        ui.label(RichText::new(egui_phosphor::regular::WARNING).color(theme::WARN));
                        ui.label(RichText::new(&self.status).size(theme::T_LABEL).color(theme::WARN));
                    } else if let Some(n) = &self.upd_notice {
                        ui.label(RichText::new(n).size(theme::T_LABEL).color(theme::OK));
                    } else {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.5, theme::OK);
                        ui.label(theme::muted("Ready"));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(theme::muted(format!("v{}", env!("CARGO_PKG_VERSION"))));
                        self.upd_indicator(ui);
                    });
                });
            });
    }

    /// Cleanup deletes files, so it always goes through an explicit confirmation.
    fn cleanup_confirm_window(&mut self, ctx: &egui::Context) {
        if !self.cleanup_confirm {
            return;
        }
        let chosen: Vec<usize> = (0..self.cleanup_targets.len()).filter(|i| self.cleanup_sel[*i]).collect();
        let lines: Vec<String> = chosen
            .iter()
            .map(|i| {
                let t = &self.cleanup_targets[*i];
                let size = self.cleanup_stats[*i].map(|s| format!("{} in {} files", system::human_bytes(s.bytes), s.files)).unwrap_or_else(|| "size not measured".into());
                format!("{}  ({size})", t.name)
            })
            .collect();
        let answer = crate::widgets::confirm_dialog_with(
            ctx,
            "cleanup-confirm",
            &format!("Delete the files in {} location{}?", chosen.len(), if chosen.len() == 1 { "" } else { "s" }),
            "These files will be deleted permanently (not sent to the Recycle Bin):",
            "No backup is made. Files in use or without permission are skipped.",
            "Delete files",
            |ui| {
                for l in &lines {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(egui_phosphor::regular::TRASH).color(theme::DANGER));
                        ui.add(egui::Label::new(RichText::new(l).color(theme::TEXT)).wrap());
                    });
                }
            },
        );
        let (run, close) = (answer == crate::widgets::Confirm::Go, answer == crate::widgets::Confirm::Cancel);
        if run {
            let targets: Vec<CleanupTarget> = chosen.iter().map(|i| self.cleanup_targets[*i].clone()).collect();
            self.cleanup_confirm = false;
            self.spawn(ctx, "Cleaning up", move |p| {
                let mut total = CleanupStats::default();
                for t in &targets {
                    let s = disk::clean_target(t, p);
                    total.files += s.files;
                    total.bytes += s.bytes;
                    total.errors += s.errors;
                }
                Msg::CleanupDone(total)
            });
        }
        if close {
            self.cleanup_confirm = false;
        }
    }
}

pub(crate) fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon-256.png")).unwrap_or_default()
}

fn main() -> eframe::Result<()> {
    // Elevated helper that runs a verified installer for an installed copy (no window).
    let args: Vec<String> = std::env::args().collect();
    if let Some(h) = kitbag_core::selfupdate::msi::parse_helper_args(&args) {
        std::process::exit(kitbag_core::selfupdate::msi::run_helper(&h, env!("CARGO_PKG_VERSION")));
    }
    kitbag_core::crash::install("kitbag", env!("CARGO_PKG_VERSION"));
    kitbag_core::crash::log(&format!("kitbag {} starting", env!("CARGO_PKG_VERSION")));
    let app = App::new(); // reads leftovers from an earlier crash
    kitbag_core::crash::session_begin();
    if std::env::args().any(|a| a == "--test-crash") {
        // Used by CI and by people checking that crash reports work.
        panic!("test crash requested with --test-crash");
    }
    // Debug builds: KITBAG_WINDOW=1400x900 sets the starting size (used for design screenshots).
    let size = std::env::var("KITBAG_WINDOW")
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .and_then(|v| v.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])))
        .unwrap_or([1100.0, 720.0]);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Kitbag")
            .with_inner_size(size)
            .with_min_inner_size([820.0, 520.0])
            .with_icon(window_icon())
            .with_drag_and_drop(true),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Kitbag",
        options,
        Box::new(move |cc| {
            let mut app = app;
            theme::apply(&cc.egui_ctx, app.settings.high_contrast, app.settings.reduce_motion);
            cc.egui_ctx.set_zoom_factor(app.settings.zoom_clamped());
            app.apply_launch_options(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = &result {
        // No window could be opened (broken graphics driver, for example).
        let report = kitbag_core::crash::build_report("startup failure", &e.to_string(), "", "", "main");
        let saved = kitbag_core::crash::write_report_in(&kitbag_core::crash::crash_dir(), &report);
        kitbag_core::crash::session_end();
        let where_ = saved.map(|p| format!("\n\nDetails were saved to:\n{}", p.display())).unwrap_or_default();
        kitbag_core::crash::fatal_dialog(
            "Kitbag could not start",
            &format!("The window could not be opened.\n\n{e}\n\nTry updating your graphics driver.{where_}"),
        );
    }
    result
}
