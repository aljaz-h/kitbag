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

        let closed = crate::widgets::dialog(ctx, "crash-dialog", "Kitbag closed unexpectedly last time", 520.0, |ui| {
            if have_report {
                ui.label("A crash report was saved. It stays on this computer; nothing was sent.");
                if !headline.is_empty() {
                    ui.add_space(theme::S1);
                    ui.add(egui::Label::new(theme::semibold(headline, theme::T_BODY).color(theme::FIX)).wrap());
                }
                if !at.is_empty() {
                    ui.label(theme::mono(at).color(theme::MUTED));
                }
                if count > 1 {
                    ui.label(theme::muted(format!("{count} reports are waiting; the newest is shown.")));
                }
            } else {
                ui.add(egui::Label::new("The last session ended without closing properly (a crash, a forced close or a power cut). No details were recorded.").wrap());
                if unclean > 1 {
                    ui.label(theme::muted(format!("This happened {unclean} times.")));
                }
            }
            ui.add_space(theme::S3);
            ui.horizontal_wrapped(|ui| {
                if crate::widgets::primary(ui, "", "Dismiss").clicked() {
                    dismiss = true;
                }
                if crate::widgets::btn(ui, ic::FOLDER_OPEN, "Show folder").clicked() {
                    folder = true;
                }
                if have_report {
                    if crate::widgets::btn(ui, ic::COPY, "Copy report").clicked() {
                        copy = true;
                    }
                    if crate::widgets::ghost(ui, ic::GITHUB_LOGO, "Report on GitHub").clicked() {
                        issue = true;
                    }
                }
            });
        });
        if closed {
            dismiss = true;
        }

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
        crate::widgets::issue_row(ui, crate::widgets::Severity::Fix, "This page hit an internal error", "The rest of Kitbag still works. A crash report was saved.", None);
        crate::widgets::card(ui, |ui| {
            ui.label(theme::mono(msg).color(theme::MUTED));
            ui.horizontal(|ui| {
                if crate::widgets::primary(ui, ic::ARROW_CLOCKWISE, "Try again").clicked() {
                    retry = true;
                }
                if crate::widgets::btn(ui, ic::FOLDER_OPEN, "Show reports").clicked() {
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
            if check.status == kitbag_core::security::Status::Bad && crate::widgets::issue_row(ui, crate::widgets::Severity::Check, "PowerShell is blocked or locked down", &check.detail, Some("Open diagnostics")) {
                goto_support = true;
            }
        }
        if let Some(Ok(kitbag_core::update::Status::Available(i))) = &self.update_status {
            let (v, page) = (i.version.clone(), i.page.clone());
            crate::widgets::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(ic::ARROW_CIRCLE_UP).size(theme::T_ICON).color(theme::ACCENT));
                    ui.label(theme::semibold(format!("Kitbag {v} is available"), theme::T_BODY).color(theme::TEXT));
                    if crate::widgets::button_compact(ui, crate::widgets::Kind::Secondary, "", "Details").clicked() {
                        goto_support = true;
                    }
                    if !page.is_empty() && crate::widgets::button_compact(ui, crate::widgets::Kind::Ghost, "", "Open release page").clicked() {
                        platform::open_url(&page);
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

        crate::widgets::card(ui, |ui| {
            ui.label(theme::card_title(format!("Kitbag {}", version())));
            ui.label(theme::muted("Reports and the log are kept in"));
            ui.label(theme::mono(dir.display().to_string()).color(theme::TEXT));
            ui.add_space(theme::S2);
            ui.horizontal_wrapped(|ui| {
                if crate::widgets::btn(ui, ic::FOLDER_OPEN, "Open crash folder").clicked() {
                    open_dir = true;
                }
                if crate::widgets::btn(ui, ic::COPY, "Copy diagnostics").clicked() {
                    copy = true;
                }
                if crate::widgets::btn(ui, ic::GITHUB_LOGO, "Report an issue").clicked() {
                    issue = true;
                }
            });
        });

        // ---- self-check ----
        crate::widgets::card_titled(ui, "Self-check", |ui| {
            ui.horizontal_wrapped(|ui| {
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
                    use kitbag_core::security::Status;
                    let st = |s: Status| match s {
                        Status::Good => crate::widgets::Status::Ok,
                        Status::Warning => crate::widgets::Status::Check,
                        Status::Bad => crate::widgets::Status::Fix,
                        Status::Unknown => crate::widgets::Status::NotChecked,
                    };
                    crate::widgets::rows(ui, list, |ui, _, c| crate::widgets::status_row(ui, Some(st(c.status)), &c.name, &[&c.detail]));
                }
            }
        });

        // ---- updates ----
        let updates_off = pol.updates_disabled() || pol.network_lookups_disabled();
        let mut check_now = false;
        let mut auto = self.settings.check_updates_on_start;
        crate::widgets::card_titled(ui, "Updates", |ui| {
            if updates_off {
                ui.label(theme::warn_text("The update check is turned off by your organisation."));
            } else {
                ui.horizontal(|ui| {
                    if self.run_button_secondary(ui, "Check for updates") {
                        check_now = true;
                    }
                    crate::widgets::checkbox(ui, &mut auto, "Check when Kitbag starts (once a day)");
                });
                ui.label(theme::muted("Kitbag never checks by itself unless you tick the box. A check only reads a small file. Nothing is downloaded until you click Update now."));
            }
            if let Some(last) = &self.settings.last_update_result {
                ui.add_space(theme::S1);
                ui.label(theme::muted(format!("Last check {}: {last}", kitbag_core::timefmt::display(self.settings.last_update_check))));
            }
            ui.label(theme::mono(format!("Feed: {}", kitbag_core::update::feed_url())).color(theme::MUTED));
            match &self.update_status {
                Some(Ok(kitbag_core::update::Status::Available(i))) => {
                    let i = i.clone();
                    self.update_panel(ui, ctx, &i);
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
        let proxy = kitbag_core::http::resolve_proxy();
        let proxy_managed = pol.is_managed(kitbag_core::policy::PROXY_URL);
        let mut save_proxy = false;
        crate::widgets::card_titled(ui, "Internet access", |ui| {
            ui.label(theme::muted("The only internet requests Kitbag makes are the public IP lookup and the update check, each only when you ask."));
            ui.add_space(theme::S1);
            let shown = proxy.url.as_deref().map(kitbag_core::http::redact_proxy).unwrap_or_else(|| "none (direct connection)".into());
            ui.label(RichText::new(format!("Proxy in use: {shown}")).family(crate::theme::semibold_family()));
            ui.label(theme::muted(format!("Source: {}", proxy.source)));
            if let Some(n) = &proxy.note {
                ui.label(theme::warn_text(n));
            }
            ui.add_space(theme::S1);
            crate::widgets::field_label(ui, if proxy_managed { "Proxy address (set by your organisation)" } else { "Proxy address" });
            ui.add_enabled_ui(!proxy_managed, |ui| {
                ui.horizontal(|ui| {
                    crate::widgets::input_mono(ui, &mut self.proxy_input, "http://proxy.example.com:8080", "Proxy address", ui.available_width().min(420.0));
                    if crate::widgets::btn(ui, ic::FLOPPY_DISK, "Save").clicked() {
                        save_proxy = true;
                    }
                });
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
        crate::widgets::card_titled(ui, "Organisation policy", |ui| {
            if !pol.any() {
                ui.label(theme::muted("No policy is set. IT can manage Kitbag with Group Policy or a kitbag-policy.json file next to the program."));
            }
            let rows: Vec<(String, String)> = pol.describe().into_iter().map(|(k, v, src)| (k.to_string(), format!("{v}  ({src})"))).collect();
            let kv: Vec<(&str, String)> = rows.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            crate::widgets::kv_list(ui, &kv);
        });

        // ---- audit log ----
        let audit_path = kitbag_core::audit::audit_file();
        let mut verify = false;
        crate::widgets::card_titled(ui, "Audit log", |ui| {
            ui.label(theme::muted("Everything Kitbag changes (fixes, cleanup, blocked attempts) is written here with the user name. Each entry is chained to the one before it."));
            ui.label(theme::mono(audit_path.display().to_string()).color(theme::MUTED));
            ui.horizontal(|ui| {
                if crate::widgets::btn(ui, ic::SEAL_CHECK, "Verify the log").clicked() {
                    verify = true;
                }
                if crate::widgets::btn(ui, ic::FOLDER_OPEN, "Open folder").clicked() {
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
            if !recent.is_empty() {
                let text = recent.iter().map(|e| format!("{}  {}  {}: {} -> {}", e.time, e.user, e.action, e.detail, e.result)).collect::<Vec<_>>().join("\n");
                egui::Frame::none().fill(theme::OUTPUT).stroke(egui::Stroke::new(1.0_f32, theme::BORDER)).rounding(theme::R_CONTROL).inner_margin(theme::S3).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(theme::mono(text).color(theme::TEXT)).selectable(true).wrap());
                });
            }
        });
        if verify {
            self.audit_verify = Some(kitbag_core::audit::verify_file(&audit_path));
        }

        // ---- crash reports ----
        if all.is_empty() {
            crate::widgets::card_titled(ui, "Crash reports", |ui| {
                crate::charts::empty_state(ui, ic::CHECK_CIRCLE, "No crashes recorded", "If Kitbag ever stops unexpectedly, the report will be listed here.");
            });
        } else {
            crate::widgets::card_titled(ui, "Crash reports", |ui| {
                for p in all.iter().take(12) {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let new = reports.contains(p);
                    ui.horizontal(|ui| {
                        if new {
                            crate::widgets::pill(ui, "", "New", theme::FIX, theme::FIX_BG);
                        }
                        if crate::widgets::button_compact(ui, crate::widgets::Kind::Ghost, "", &name).clicked() {
                            open_report = Some(p.clone());
                        }
                    });
                }
            });
        }

        crate::widgets::card_titled(ui, "Recent activity", |ui| {
            let lines = crash::recent_log(12);
            if lines.is_empty() {
                ui.label(theme::muted("Nothing logged in this session yet."));
            }
            if !lines.is_empty() {
                egui::Frame::none().fill(theme::OUTPUT).stroke(egui::Stroke::new(1.0_f32, theme::BORDER)).rounding(theme::R_CONTROL).inner_margin(theme::S3).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(theme::mono(lines.join("\n")).color(theme::TEXT)).selectable(true).wrap());
                });
            }
        });

        if open_dir {
            platform::open_in_explorer(&dir);
        }
        if copy {
            ctx.copy_text(self.diagnostics_text());
            let until = ctx.input(|i| i.time) + 3.5;
            self.toasts.push(crate::widgets::Toast { ok: true, text: "Diagnostics copied".into(), until });
        }
        if issue {
            platform::open_url(&crash::issue_url("Issue in Kitbag", &self.diagnostics_text()));
        }
        if let Some(p) = open_report {
            platform::open_in_explorer(&p);
        }
    }
}
