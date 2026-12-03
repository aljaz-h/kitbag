use crate::widgets as w;
use crate::{theme, App};
use eframe::egui;
use kitbag_core::{password, subnet};

impl App {
    fn toast(&mut self, ui: &egui::Ui, ok: bool, text: impl Into<String>) {
        let until = ui.input(|i| i.time) + 3.5;
        self.toasts.push(w::Toast { ok, text: text.into(), until });
    }

    pub(crate) fn ui_util_hash(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        w::card(ui, |ui| {
            w::field_label(ui, "File");
            ui.horizontal(|ui| {
                let run_w = 120.0;
                let r = w::input_mono(ui, &mut self.hash_path, "C:\\path\\to\\file", "File to hash", ui.available_width() - run_w);
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if self.run_button(ui, "Hash") || (enter && !self.busy) {
                    self.start_hash(ctx);
                }
            });
            ui.label(theme::muted("Type or paste a path, or drag and drop a file onto this window."));
        });
        let mut copied = false;
        match &self.hash_result {
            Some(Ok(h)) => {
                w::card_titled(ui, "Checksums", |ui| {
                    w::kv_list(ui, &[("SHA-256", h.sha256.clone()), ("MD5", h.md5.clone()), ("Size", format!("{} bytes", h.size))]);
                    if w::btn(ui, egui_phosphor::regular::COPY_SIMPLE, "Copy SHA-256").clicked() {
                        ctx.copy_text(h.sha256.clone());
                        copied = true;
                    }
                });
            }
            Some(Err(e)) => crate::ui_win::error_card(ui, e),
            None => {}
        }
        if copied {
            self.toast(ui, true, "SHA-256 copied");
        }
    }

    pub(crate) fn ui_util_subnet(&mut self, ui: &mut egui::Ui) {
        let result = subnet::calculate(&self.cidr);
        w::card(ui, |ui| {
            w::field_label(ui, "Network address and prefix");
            let r = w::input_mono(ui, &mut self.cidr, "192.168.1.10/24", "Network address and prefix", ui.available_width().min(360.0));
            if let Err(e) = &result {
                if !self.cidr.trim().is_empty() {
                    w::field_error(ui, &r, e);
                }
            }
        });
        if let Ok(s) = result {
            w::card_titled(ui, "Result", |ui| {
                let text = s.to_text();
                let rows: Vec<(String, String)> = text
                    .lines()
                    .filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())))
                    .collect();
                if rows.is_empty() {
                    ui.label(theme::mono(text));
                } else {
                    let kv: Vec<(&str, String)> = rows.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
                    w::kv_list(ui, &kv);
                }
            });
        }
    }

    pub(crate) fn ui_util_pass(&mut self, ui: &mut egui::Ui) {
        let mut copied = false;
        w::card(ui, |ui| {
            let mut len = self.pw_len as f64;
            ui.allocate_ui(egui::vec2(ui.available_width().min(480.0), 0.0), |ui| {
                w::slider(ui, "Password length", &mut len, 8.0..=64.0, 1.0, "");
            });
            self.pw_len = len as usize;
            w::checkbox(ui, &mut self.pw_symbols, "Include symbols");
            ui.horizontal(|ui| {
                if w::primary(ui, egui_phosphor::regular::KEY, "Generate").clicked() {
                    self.pw_out = password::generate(self.pw_len, self.pw_symbols).unwrap_or_default();
                }
                if ui.add_enabled_ui(!self.pw_out.is_empty(), |ui| w::btn(ui, egui_phosphor::regular::COPY_SIMPLE, "Copy")).inner.clicked() {
                    ui.ctx().copy_text(self.pw_out.clone());
                    copied = true;
                }
            });
            if !self.pw_out.is_empty() {
                egui::Frame::none().fill(theme::OUTPUT).stroke(egui::Stroke::new(1.0_f32, theme::BORDER)).rounding(theme::R_CONTROL).inner_margin(theme::S3).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(theme::mono(&self.pw_out).size(18.0).color(theme::TEXT)).selectable(true).wrap());
                });
            }
        });
        if copied {
            self.toast(ui, true, "Password copied");
        }
    }

    pub(crate) fn ui_util_report(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut copied = false;
        let mut saved: Option<Result<String, String>> = None;
        w::card(ui, |ui| {
            ui.horizontal(|ui| {
                if self.run_button(ui, "Generate report") {
                    self.start_report(ctx);
                }
                if !self.report_text.is_empty() && w::btn(ui, egui_phosphor::regular::COPY_SIMPLE, "Copy to clipboard").clicked() {
                    ctx.copy_text(self.report_text.clone());
                    copied = true;
                }
            });
            if !self.report_text.is_empty() {
                w::field_label(ui, "Save to");
                ui.horizontal(|ui| {
                    w::input_mono(ui, &mut self.report_path, "C:\\Reports\\report.txt", "Report file path", ui.available_width() - 90.0);
                    if w::btn(ui, egui_phosphor::regular::FLOPPY_DISK, "Save").clicked() {
                        saved = Some(match std::fs::write(&self.report_path, &self.report_text) {
                            Ok(()) => Ok(format!("Saved to {}", self.report_path)),
                            Err(e) => Err(format!("Could not save: {e}")),
                        });
                    }
                });
            }
        });
        if !self.report_text.is_empty() {
            w::card_titled(ui, "Report (you can edit it before saving)", |ui| {
                egui::Frame::none().fill(theme::OUTPUT).stroke(egui::Stroke::new(1.0_f32, theme::BORDER)).rounding(theme::R_CONTROL).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.report_text)
                            .font(theme::font_mono(theme::T_MONO))
                            .frame(false)
                            .margin(egui::Margin::same(theme::S3))
                            .desired_rows(18)
                            .desired_width(f32::INFINITY),
                    );
                });
            });
        }
        if copied {
            self.toast(ui, true, "Report copied");
        }
        if let Some(r) = saved {
            match r {
                Ok(m) => self.toast(ui, true, m),
                Err(e) => {
                    self.status = e.clone();
                    self.toast(ui, false, e);
                }
            }
        }
    }
}
