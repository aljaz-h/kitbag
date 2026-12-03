//! Crash recovery UI: the "closed unexpectedly" window, the page error card
//! and the Diagnostics & support page.

use crate::{theme, App};
use eframe::egui::{self, RichText};
use egui_phosphor::regular as ic;
use kitbag_core::{crash, platform};
use std::path::PathBuf;

/// What was found at startup.
pub struct PrevCrash {
    pub reports: Vec<PathBuf>,
    pub unclean: usize,
    /// Text of the newest report, if there is one.
    pub text: String,
}

impl PrevCrash {
    /// Look for evidence of a crash in an earlier run. Call before `session_begin`.
    pub fn detect() -> Option<PrevCrash> {
        let unclean = crash::stale_sessions().len();
        let reports = crash::unseen_reports();
        if unclean == 0 && reports.is_empty() {
            return None;
        }
        let text = reports.first().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        Some(PrevCrash { reports, unclean, text })
    }

    fn headline(&self) -> String {
        for l in self.text.lines() {
            if let Some(m) = l.strip_prefix("Message:") {
                return m.trim().to_string();
            }
        }
        String::new()
    }

    fn where_(&self) -> String {
        for l in self.text.lines() {
            if let Some(m) = l.strip_prefix("Location:") {
                return m.trim().to_string();
            }
        }
        String::new()
    }
}

fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

impl App {
    /// The window shown after an unexpected exit.
    pub(crate) fn crash_window(&mut self, ctx: &egui::Context) {
        let Some(prev) = &self.prev_crash else { return };
        let mut dismiss = false;
        let mut copy = false;
        let mut folder = false;
        let mut issue = false;
        let have_report = !prev.text.is_empty();
        let headline = prev.headline();
        let at = prev.where_();
        let unclean = prev.unclean;
        let count = prev.reports.len();

        egui::Window::new(format!("{}  Kitbag closed unexpectedly last time", ic::WARNING))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(520.0);
                if have_report {
                    ui.label("A crash report was saved. It stays on this computer; nothing was sent.");
                    if !headline.is_empty() {
                        ui.add_space(6.0);
                        ui.label(RichText::new(headline).strong().color(theme::BAD));
                    }
                    if !at.is_empty() {
                        ui.label(theme::muted(at).monospace());
                    }
                    if count > 1 {
                        ui.add_space(4.0);
                        ui.label(theme::muted(format!("{count} reports are waiting; the newest is shown.")));
                    }
                } else {
                    ui.label("The last session ended without closing properly (a crash, a forced close or a power cut). No details were recorded.");
                    if unclean > 1 {
                        ui.label(theme::muted(format!("This happened {unclean} times.")));
                    }
                }
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if crate::theme::btn(ui, ic::FOLDER_OPEN, "Show folder").clicked() {
                        folder = true;
                    }
                    if have_report {
                        if crate::theme::btn(ui, ic::COPY, "Copy report").clicked() {
                            copy = true;
                        }
                        if crate::theme::btn(ui, ic::GITHUB_LOGO, "Report on GitHub").clicked() {
                            issue = true;
                        }
                    }
                    if ui.button("Dismiss").clicked() {
                        dismiss = true;
                    }
                });
            });

        if let Some(prev) = &self.prev_crash {
            if folder {
                platform::open_in_explorer(&crash::crash_dir());
            }
            if copy {
                ctx.copy_text(prev.text.clone());
            }
            if issue {
                platform::open_url(&crash::issue_url(&format!("Crash in Kitbag {}", version()), &prev.text));
            }
        }
        if dismiss {
            if let Some(prev) = self.prev_crash.take() {
                for p in &prev.reports {
                    crash::mark_seen(p);
                }
            }
        }
    }

    /// Shown instead of a page that panicked while drawing.
    pub(crate) fn page_error_card(&mut self, ui: &mut egui::Ui) {
        let Some((_, msg)) = self.page_error.clone() else { return };
        let mut retry = false;
        let mut folder = false;
        theme::card(ui, |ui| {
            ui.label(RichText::new(format!("{}  This page hit an internal error", ic::WARNING)).strong().color(theme::BAD));
            ui.add_space(4.0);
            ui.label(theme::muted(msg).monospace());
            ui.add_space(6.0);
            ui.label("The rest of Kitbag still works. A crash report was saved.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if crate::theme::btn(ui, ic::ARROW_CLOCKWISE, "Try again").clicked() {
                    retry = true;
                }
                if crate::theme::btn(ui, ic::FOLDER_OPEN, "Show reports").clicked() {
                    folder = true;
                }
            });
        });
        if retry {
            self.page_error = None;
        }
        if folder {
            platform::open_in_explorer(&crash::crash_dir());
        }
    }

    /// Diagnostics text a person can paste into a ticket.
    pub(crate) fn diagnostics_text(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("Kitbag {}\n", version()));
        s.push_str(&format!("OS: {} / {}\n", std::env::consts::OS, std::env::consts::ARCH));
        s.push_str(&format!("Page: {}\n", self.page.title()));
        s.push_str(&format!("Crash folder: {}\n", crash::crash_dir().display()));
        s.push_str(&format!("Unseen crash reports: {}\n", crash::unseen_reports().len()));
        let proxy = kitbag_core::http::resolve_proxy();
        s.push_str(&format!("Proxy: {} ({})\n", proxy.url.as_deref().map(kitbag_core::http::redact_proxy).unwrap_or_else(|| "none".into()), proxy.source));
        for (k, v, src) in kitbag_core::policy::current().describe() {
            s.push_str(&format!("Policy {k} = {v} ({src})\n"));
        }
        if let Some(c) = &self.selfcheck {
            s.push_str("\nSelf-check\n");
            s.push_str(&kitbag_core::selfcheck::to_text(c));
        }
        s.push_str("\nRecent log\n");
        for l in crash::recent_log(30) {
            s.push_str(&l);
            s.push('\n');
        }
        crash::redact(&s)
    }

    /// Things done once, on the first frame: probe PowerShell in the background and, only when
    /// the user turned it on, look for a newer version (at most once a day).
    pub(crate) fn startup_tasks(&mut self, ctx: &egui::Context) {
        if self.startup_done {
            return;
        }
        self.startup_done = true;
        self.proxy_input = self.settings.proxy.clone().unwrap_or_default();
        if cfg!(windows) {
            let slot = self.env_shell.clone();
            let ctx2 = ctx.clone();
            let _ = std::thread::Builder::new().name("startup probe".into()).spawn(move || {
                let s = kitbag_core::selfcheck::probe_shell();
                if let Ok(mut g) = slot.lock() {
                    *g = Some(s);
                }
                ctx2.request_repaint();
            });
        }
        let pol = kitbag_core::policy::current();
        if self.settings.check_updates_on_start
            && !pol.updates_disabled()
            && !pol.network_lookups_disabled()
            && kitbag_core::update::due(self.settings.last_update_check, kitbag_core::timefmt::now_unix())
        {
            let tx = self.tx.clone();
            let ctx2 = ctx.clone();
            let _ = std::thread::Builder::new().name("update check".into()).spawn(move || {
                let r = crash::guard(|| kitbag_core::update::check(version())).unwrap_or_else(Err);
                let _ = tx.send(crate::Msg::UpdateAuto(r));
                ctx2.request_repaint();
            });
        }
    }

    /// A short warning for Home when PowerShell is blocked or locked down, or a newer version exists.
    pub(crate) fn home_notices(&mut self, ui: &mut egui::Ui) {
        let mut goto_support = false;
        if let Some(sh) = self.env_shell.lock().ok().and_then(|g| g.clone()) {
            let check = kitbag_core::selfcheck::shell_check(&sh);
            if check.status == kitbag_core::security::Status::Bad {
                theme::card(ui, |ui| {
                    ui.label(theme::warn_text(format!("{}  {}", ic::WARNING, check.detail)));
                    if ui.button("Open diagnostics").clicked() {
                        goto_support = true;
                    }
                });
            }
        }
        if let Some(Ok(kitbag_core::update::Status::Available(i))) = &self.update_status {
            let (v, page) = (i.version.clone(), i.page.clone());
            theme::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}  Kitbag {v} is available", ic::ARROW_CIRCLE_UP)).strong());
                    if !page.is_empty() && ui.button("Open release page").clicked() {
                        platform::open_url(&page);
                    }
                    if ui.button("Details").clicked() {
                        goto_support = true;
                    }
                });
            });
        }
        if goto_support {
            self.go(crate::pages::Page::Support);
        }
    }

    pub(crate) fn ui_support(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let dir = crash::crash_dir();
        let reports = crash::unseen_reports();
        let all: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| {
                let mut v: Vec<PathBuf> = rd
                    .filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("crash-")).unwrap_or(false))
                    .collect();
                v.sort();
                v.reverse();
                v
            })
            .unwrap_or_default();
        let pol = kitbag_core::policy::current();
        let mut open_dir = false;
        let mut copy = false;
        let mut issue = false;
        let mut open_report: Option<PathBuf> = None;

        theme::card(ui, |ui| {
            ui.label(RichText::new(format!("Kitbag {}", version())).strong());
            ui.label(theme::muted(format!("Reports and the log are kept in {}", dir.display())).monospace());
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if crate::theme::btn(ui, ic::FOLDER_OPEN, "Open crash folder").clicked() {
                    open_dir = true;
                }
                if crate::theme::btn(ui, ic::COPY, "Copy diagnostics").clicked() {
                    copy = true;
                }
                if crate::theme::btn(ui, ic::GITHUB_LOGO, "Report an issue").clicked() {
                    issue = true;
                }
            });
        });

        // ---- self-check ----
        theme::section(ui, "Self-check");
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                if self.run_button(ui, "Check that Kitbag can work here") {
                    self.spawn(ctx, "Running the self-check", |_| crate::Msg::SelfCheck(kitbag_core::selfcheck::run()));
                }
                self.admin_button(ui, ctx);
            });
            match &self.selfcheck {
                None => {
                    ui.label(theme::muted("Checks administrator rights, PowerShell, folders, the proxy and organisation policy. Works offline."));
                }
                Some(list) => {
                    ui.add_space(6.0);
                    for c in list {
                        use kitbag_core::security::Status;
                        let color = match c.status {
                            Status::Good => theme::OK,
                            Status::Warning => theme::WARN,
                            Status::Bad => theme::BAD,
                            Status::Unknown => theme::MUTED,
                        };
                        ui.horizontal_top(|ui| {
                            crate::charts::status_dot(ui, color, 14.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&c.name).strong());
                                ui.label(theme::muted(&c.detail));
                            });
                        });
                        ui.add_space(2.0);
                    }
                }
            }
        });

        // ---- updates ----
        theme::section(ui, "Updates");
        let updates_off = pol.updates_disabled() || pol.network_lookups_disabled();
        let mut check_now = false;
        let mut auto = self.settings.check_updates_on_start;
        theme::card(ui, |ui| {
            if updates_off {
                ui.label(theme::warn_text("The update check is turned off by your organisation."));
            } else {
                ui.horizontal(|ui| {
                    if self.run_button(ui, "Check for updates") {
                        check_now = true;
                    }
                    ui.checkbox(&mut auto, "Check when Kitbag starts (once a day)");
                });
                ui.label(theme::muted("Kitbag never checks by itself unless you tick the box. It only reads a small file and never downloads or installs anything."));
            }
            if let Some(last) = &self.settings.last_update_result {
                ui.add_space(4.0);
                ui.label(theme::muted(format!("Last check {}: {last}", kitbag_core::timefmt::display(self.settings.last_update_check))));
            }
            ui.label(theme::muted(format!("Feed: {}", kitbag_core::update::feed_url())).monospace());
            match &self.update_status {
                Some(Ok(kitbag_core::update::Status::Available(i))) => {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("Version {} is available", i.version)).strong().color(theme::OK));
                    if !i.notes.is_empty() {
                        ui.label(theme::muted(i.notes.chars().take(600).collect::<String>()));
                    }
                    ui.horizontal(|ui| {
                        if !i.page.is_empty() && ui.button("Open release page").clicked() {
                            platform::open_url(&i.page);
                        }
                        if !i.sha256.is_empty() && ui.button("Copy SHA-256").clicked() {
                            ctx.copy_text(i.sha256.clone());
                        }
                    });
                }
                Some(Ok(s)) => {
                    ui.label(theme::ok_text(kitbag_core::update::summarise(s)));
                }
                Some(Err(e)) => {
                    ui.label(theme::warn_text(e));
                }
                None => {}
            }
        });
        if auto != self.settings.check_updates_on_start {
            self.settings.check_updates_on_start = auto;
            let _ = self.settings.save();
        }
        if check_now {
            self.spawn(ctx, "Checking for updates", |_| crate::Msg::Update(kitbag_core::update::check(version())));
        }

        // ---- network and proxy ----
        theme::section(ui, "Internet access");
        let proxy = kitbag_core::http::resolve_proxy();
        let proxy_managed = pol.is_managed(kitbag_core::policy::PROXY_URL);
        let mut save_proxy = false;
        theme::card(ui, |ui| {
            ui.label(theme::muted("The only internet requests Kitbag makes are the public IP lookup and the update check, each only when you ask."));
            ui.add_space(4.0);
            let shown = proxy.url.as_deref().map(kitbag_core::http::redact_proxy).unwrap_or_else(|| "none (direct connection)".into());
            ui.label(RichText::new(format!("Proxy in use: {shown}")).strong());
            ui.label(theme::muted(format!("Source: {}", proxy.source)));
            if let Some(n) = &proxy.note {
                ui.label(theme::warn_text(n));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(theme::muted("Proxy address"));
                crate::theme::named(ui.add_enabled(!proxy_managed, egui::TextEdit::singleline(&mut self.proxy_input).desired_width(320.0).hint_text("http://proxy.example.com:8080")), "Proxy address");
                if ui.add_enabled(!proxy_managed, egui::Button::new("Save")).clicked() {
                    save_proxy = true;
                }
                if proxy_managed {
                    ui.label(theme::muted("Set by your organisation"));
                }
            });
        });
        if save_proxy {
            let v = self.proxy_input.trim().to_string();
            self.settings.proxy = (!v.is_empty()).then_some(v);
            self.status = match self.settings.save() {
                Ok(()) => "Proxy saved (applies to the next request)".into(),
                Err(e) => format!("Could not save: {e}"),
            };
        }

        // ---- policy ----
        theme::section(ui, "Organisation policy");
        theme::card(ui, |ui| {
            if !pol.any() {
                ui.label(theme::muted("No policy is set. IT can manage Kitbag with Group Policy or a kitbag-policy.json file next to the program."));
            }
            for (k, v, src) in pol.describe() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(k).strong());
                    ui.label(v);
                    ui.label(theme::muted(format!("({src})")));
                });
            }
        });

        // ---- audit log ----
        theme::section(ui, "Audit log");
        let audit_path = kitbag_core::audit::audit_file();
        let mut verify = false;
        theme::card(ui, |ui| {
            ui.label(theme::muted("Everything Kitbag changes (fixes, cleanup, blocked attempts) is written here with the user name. Each entry is chained to the one before it."));
            ui.label(theme::muted(audit_path.display().to_string()).monospace());
            ui.horizontal(|ui| {
                if crate::theme::btn(ui, ic::SEAL_CHECK, "Verify the log").clicked() {
                    verify = true;
                }
                if crate::theme::btn(ui, ic::FOLDER_OPEN, "Open folder").clicked() {
                    platform::open_in_explorer(&kitbag_core::audit::audit_dir());
                }
            });
            match &self.audit_verify {
                Some(Ok(v)) if v.problem.is_none() => {
                    ui.label(theme::ok_text(format!("{} entries, chain intact.", v.entries)));
                }
                Some(Ok(v)) => {
                    ui.label(theme::bad_text(format!("Problem after {} good entries: {}", v.entries, v.problem.clone().unwrap_or_default())));
                }
                Some(Err(e)) => {
                    ui.label(theme::warn_text(e));
                }
                None => {}
            }
            let recent = kitbag_core::audit::read_recent(&audit_path, 8);
            if recent.is_empty() {
                ui.label(theme::muted("No entries yet."));
            }
            for e in recent {
                ui.label(RichText::new(format!("{}  {}  {}: {} -> {}", e.time, e.user, e.action, e.detail, e.result)).monospace().size(11.5));
            }
        });
        if verify {
            self.audit_verify = Some(kitbag_core::audit::verify_file(&audit_path));
        }

        // ---- crash reports ----
        theme::section(ui, "Crash reports");
        if all.is_empty() {
            crate::charts::empty_state(ui, ic::CHECK_CIRCLE, "No crashes recorded", "If Kitbag ever stops unexpectedly, the report will be listed here.");
        } else {
            theme::card(ui, |ui| {
                for p in all.iter().take(12) {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let new = reports.contains(p);
                    ui.horizontal(|ui| {
                        if new {
                            ui.label(theme::bad_text(ic::DOT_OUTLINE));
                        }
                        if ui.link(name).clicked() {
                            open_report = Some(p.clone());
                        }
                    });
                }
            });
        }

        theme::section(ui, "Recent activity");
        theme::card(ui, |ui| {
            let lines = crash::recent_log(12);
            if lines.is_empty() {
                ui.label(theme::muted("Nothing logged in this session yet."));
            }
            for l in lines {
                ui.label(RichText::new(l).monospace().size(11.5));
            }
        });

        if open_dir {
            platform::open_in_explorer(&dir);
        }
        if copy {
            ctx.copy_text(self.diagnostics_text());
            self.status = "Diagnostics copied".into();
        }
        if issue {
            platform::open_url(&crash::issue_url("Issue in Kitbag", &self.diagnostics_text()));
        }
        if let Some(p) = open_report {
            platform::open_in_explorer(&p);
        }
    }
}
