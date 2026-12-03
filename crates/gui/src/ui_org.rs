//! Organisation features in the window: the Compliance page, administrator helpers and the
//! read-only notice.

use crate::charts::{empty_state, tile_row};
use crate::table::{col, col_w, Cell, SortKey};
use crate::{theme, App, Msg};
use eframe::egui::{self, Color32};
use egui_phosphor::regular as ic;
use kitbag_core::compliance::{FactState, Outcome};
use kitbag_core::{platform, policy};

pub fn outcome_style(o: Outcome) -> (&'static str, Color32, f64) {
    match o {
        Outcome::Fail => ("FAIL", theme::FIX, 0.0),
        Outcome::Unknown => ("UNKNOWN", theme::WARN, 1.0),
        Outcome::Pass => ("PASS", theme::OK, 2.0),
        Outcome::NotApplicable => ("N/A", theme::MUTED, 3.0),
    }
}

fn severity_rank(s: &str) -> f64 {
    match s {
        "high" => 0.0,
        "medium" => 1.0,
        _ => 2.0,
    }
}

impl App {
    /// Start a fresh copy of Kitbag with administrator rights and close this one.
    pub(crate) fn restart_as_admin(&mut self, ctx: &egui::Context) {
        match platform::restart_elevated() {
            Ok(()) => {
                kitbag_core::crash::log("restarting as administrator");
                kitbag_core::crash::session_end();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.status = e,
        }
    }

    pub(crate) fn admin_button(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if cfg!(windows) && !self.is_admin && crate::widgets::btn(ui, ic::SHIELD_STAR, "Restart as administrator").clicked() {
            self.restart_as_admin(ctx);
        }
    }

    /// Shown above pages that give fuller answers with administrator rights.
    pub(crate) fn admin_hint(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !cfg!(windows) || self.is_admin || !kitbag_core::selfcheck::page_needs_admin(&self.page.id()) {
            return;
        }
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::muted(format!("{}  Some results on this page need administrator rights.", ic::INFO)));
                self.admin_button(ui, ctx);
            });
        });
    }

    /// True (and a notice is shown) when policy blocks everything that changes the computer.
    pub(crate) fn read_only_notice(&self, ui: &mut egui::Ui) -> bool {
        if !policy::current().read_only() {
            return false;
        }
        let by = policy::current().source(policy::READ_ONLY).unwrap_or("policy").to_string();
        crate::widgets::card(ui, |ui| {
            ui.label(theme::warn_text(format!("{}  Read-only mode is on ({by}). Changes are blocked; looking is still allowed.", ic::LOCK)));
        });
        true
    }

    pub(crate) fn ui_compliance(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let managed = policy::current().is_managed(policy::BASELINE_PATH);
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                if self.run_button(ui, "Check this PC") {
                    let path = (!self.baseline_path.trim().is_empty() && !managed).then(|| std::path::PathBuf::from(self.baseline_path.trim()));
                    self.spawn(ctx, "Checking against the baseline", move |_| Msg::Compliance(kitbag_core::compliance::run(path.as_deref())));
                }
                if ui.add_enabled(!self.busy, egui::Button::new(format!("{}  Check baseline file", ic::CHECK))).clicked() {
                    let path = (!self.baseline_path.trim().is_empty()).then(|| std::path::PathBuf::from(self.baseline_path.trim()));
                    self.status = match kitbag_core::compliance::load_baseline(path.as_deref()) {
                        Ok((b, src)) => format!("Baseline \"{}\" from {src} is valid ({} rules).", b.name, b.rules.len()),
                        Err(e) => e,
                    };
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(theme::muted("Baseline file (optional)"));
                crate::widgets::named(ui.add_enabled(!managed, egui::TextEdit::singleline(&mut self.baseline_path).desired_width(360.0).hint_text("built-in \"Kitbag standard\"")), "Baseline file path");
                if managed {
                    ui.label(theme::muted("Set by your organisation"));
                }
            });
            ui.label(theme::muted("Unknown means Kitbag could not measure something (often because it needs administrator rights). It is never counted as a failure."));
        });
        if self.is_admin || !cfg!(windows) {
        } else {
            crate::widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::muted(format!("{}  BitLocker, TPM and a few other checks need administrator rights.", ic::INFO)));
                    self.admin_button(ui, ctx);
                });
            });
        }

        match self.compliance.clone() {
            None => empty_state(ui, ic::SEAL_CHECK, "Not checked yet", "Check this PC against the baseline: encryption, firewall, antivirus, updates, remote access, local administrators and domain health."),
            Some(Err(e)) => crate::ui_win::error_card(ui, &e),
            Some(Ok(r)) => {
                let c = r.counts();
                tile_row(ui, &[
                    ("PASSED", c.pass.to_string(), "", theme::OK),
                    ("FAILED", c.fail.to_string(), "", if c.fail > 0 { theme::FIX } else { theme::OK }),
                    ("COULD NOT CHECK", c.unknown.to_string(), "", if c.unknown > 0 { theme::WARN } else { theme::OK }),
                    ("NOT APPLICABLE", c.not_applicable.to_string(), "", theme::MUTED),
                ]);
                ui.add_space(4.0);
                ui.label(theme::muted(format!("Baseline: {} ({}). Checked {}.", r.baseline, r.baseline_source, r.time)));
                ui.add_space(6.0);
                let rows: Vec<Vec<Cell>> = r
                    .results
                    .iter()
                    .map(|x| {
                        let (label, color, rank) = outcome_style(x.outcome);
                        vec![
                            Cell::chip(label, color).sort_by(SortKey::Num(rank)),
                            Cell::text(x.severity.clone()).sort_by(SortKey::Num(severity_rank(&x.severity))),
                            Cell::text(x.title.clone()).strong(),
                            Cell::text(x.observed.clone()).color(if x.outcome == Outcome::Fail { theme::FIX } else { theme::MUTED }),
                        ]
                    })
                    .collect();
                crate::widgets::section(ui, "Rules");
                crate::widgets::card(ui, |ui| {
                    self.table(ui, "compliance_rules", &[col("Result"), col("Severity"), col_w("Rule", 52), col_w("Measured", 60)], &rows, true);
                });
                let fact_rows: Vec<Vec<Cell>> = r
                    .facts
                    .iter()
                    .map(|f| {
                        let (label, color) = match &f.state {
                            FactState::Known(_) => ("measured", theme::OK),
                            FactState::Unknown(_) => ("unknown", theme::WARN),
                            FactState::NotApplicable(_) => ("n/a", theme::MUTED),
                        };
                        vec![Cell::text(f.label.clone()).strong(), Cell::text(f.shown()), Cell::chip(label, color)]
                    })
                    .collect();
                crate::widgets::section(ui, "Everything that was measured");
                crate::widgets::card(ui, |ui| {
                    self.table(ui, "compliance_facts", &[col_w("What", 52), col_w("Value", 70), col("State")], &fact_rows, false);
                });
                ui.horizontal(|ui| {
                    if crate::widgets::btn(ui, ic::FLOPPY_DISK, "Save JSON copy").clicked() {
                        let dir = kitbag_core::export::reports_dir();
                        let file = dir.join(r.file_name());
                        self.status = match std::fs::write(&file, serde_json::to_string_pretty(&r).unwrap_or_default()) {
                            Ok(()) => format!("Saved {}", file.display()),
                            Err(e) => format!("Could not save: {e}"),
                        };
                    }
                    ui.label(theme::muted("The JSON copy is what you collect from many PCs: kb compliance --out \\\\server\\share"));
                });
            }
        }
    }
}
