use crate::{theme, App};
use eframe::egui::{self, RichText};
use kitbag_core::{password, subnet};

impl App {
    pub(crate) fn ui_util_hash(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.label(theme::muted("Type or paste a path, or drag and drop a file onto this window."));
            ui.horizontal(|ui| {
                crate::widgets::named(ui.add(egui::TextEdit::singleline(&mut self.hash_path).desired_width(ui.available_width() - 90.0)), "File to hash");
                if self.run_button(ui, "Hash") {
                    self.start_hash(ctx);
                }
            });
        });
        let mut copy: Option<String> = None;
        match &self.hash_result {
            Some(Ok(h)) => {
                crate::widgets::card(ui, |ui| {
                    ui.label(theme::muted("SHA-256"));
                    ui.label(RichText::new(&h.sha256).monospace());
                    ui.label(theme::muted("MD5"));
                    ui.label(RichText::new(&h.md5).monospace());
                    ui.label(theme::muted(format!("{} bytes", h.size)));
                    if crate::widgets::btn(ui, egui_phosphor::regular::COPY_SIMPLE, "Copy SHA-256").clicked() {
                        copy = Some(h.sha256.clone());
                    }
                });
            }
            Some(Err(e)) => {
                crate::widgets::card(ui, |ui| {
                    ui.label(theme::bad_text(e));
                });
            }
            None => {}
        }
        if let Some(t) = copy {
            ctx.copy_text(t);
        }
    }

    pub(crate) fn ui_util_subnet(&mut self, ui: &mut egui::Ui) {
        crate::widgets::card(ui, |ui| {
            crate::widgets::named(ui.add(egui::TextEdit::singleline(&mut self.cidr).desired_width(260.0).hint_text("192.168.1.10/24")), "Network address and prefix");
        });
        crate::widgets::card(ui, |ui| match subnet::calculate(&self.cidr) {
            Ok(s) => {
                ui.label(RichText::new(s.to_text()).monospace());
            }
            Err(e) => {
                ui.label(theme::warn_text(e));
            }
        });
    }

    pub(crate) fn ui_util_pass(&mut self, ui: &mut egui::Ui) {
        let mut copy: Option<String> = None;
        crate::widgets::card(ui, |ui| {
            ui.add(egui::Slider::new(&mut self.pw_len, 8..=64).text("Length"));
            ui.checkbox(&mut self.pw_symbols, "Include symbols");
            ui.horizontal(|ui| {
                if crate::widgets::btn(ui, egui_phosphor::regular::KEY, "Generate").clicked() {
                    self.pw_out = password::generate(self.pw_len, self.pw_symbols).unwrap_or_default();
                }
                if ui.button("Copy").clicked() {
                    copy = Some(self.pw_out.clone());
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new(&self.pw_out).monospace().size(18.0));
        });
        if let Some(t) = copy {
            ui.ctx().copy_text(t);
        }
    }

    pub(crate) fn ui_util_report(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut copy: Option<String> = None;
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                if self.run_button(ui, "Generate report") {
                    self.start_report(ctx);
                }
                if !self.report_text.is_empty() && ui.button("Copy to clipboard").clicked() {
                    copy = Some(self.report_text.clone());
                }
            });
            if !self.report_text.is_empty() {
                ui.horizontal(|ui| {
                    crate::widgets::named(ui.add(egui::TextEdit::singleline(&mut self.report_path).desired_width(ui.available_width() - 90.0)), "Report file path");
                    if ui.button("Save").clicked() {
                        self.status = match std::fs::write(&self.report_path, &self.report_text) {
                            Ok(()) => format!("Saved to {}", self.report_path),
                            Err(e) => format!("Could not save: {e}"),
                        };
                    }
                });
            }
        });
        if !self.report_text.is_empty() {
            crate::widgets::card(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.report_text)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(18)
                        .desired_width(f32::INFINITY),
                );
            });
        }
        if let Some(t) = copy {
            ctx.copy_text(t);
        }
    }
}
