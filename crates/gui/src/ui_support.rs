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
                    if ui.button(format!("{}  Show folder", ic::FOLDER_OPEN)).clicked() {
                        folder = true;
                    }
                    if have_report {
                        if ui.button(format!("{}  Copy report", ic::COPY)).clicked() {
                            copy = true;
                        }
                        if ui.button(format!("{}  Report on GitHub", ic::GITHUB_LOGO)).clicked() {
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
                if ui.button(format!("{}  Try again", ic::ARROW_CLOCKWISE)).clicked() {
                    retry = true;
                }
                if ui.button(format!("{}  Show reports", ic::FOLDER_OPEN)).clicked() {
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
        s.push_str("\nRecent log\n");
        for l in crash::recent_log(30) {
            s.push_str(&l);
            s.push('\n');
        }
        crash::redact(&s)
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
        let mut open_dir = false;
        let mut copy = false;
        let mut issue = false;
        let mut open_report: Option<PathBuf> = None;

        theme::card(ui, |ui| {
            ui.label(RichText::new(format!("Kitbag {}", version())).strong());
            ui.label(theme::muted(format!("Reports and the log are kept in {}", dir.display())).monospace());
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(format!("{}  Open crash folder", ic::FOLDER_OPEN)).clicked() {
                    open_dir = true;
                }
                if ui.button(format!("{}  Copy diagnostics", ic::COPY)).clicked() {
                    copy = true;
                }
                if ui.button(format!("{}  Report an issue", ic::GITHUB_LOGO)).clicked() {
                    issue = true;
                }
            });
        });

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
