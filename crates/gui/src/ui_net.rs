use crate::{theme, App, Msg};
use eframe::egui::{self, RichText};
use kitbag_core::{net, platform};
use std::time::Duration;

impl App {
    pub(crate) fn ui_net_doctor(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "Run diagnostics") {
            self.start_doctor(ctx);
        }
        if !self.checks.is_empty() {
            theme::card(ui, |ui| {
                for c in &self.checks {
                    ui.horizontal(|ui| {
                        if c.ok {
                            ui.label(theme::ok_text("OK  "));
                        } else {
                            ui.label(theme::bad_text("FAIL"));
                        }
                        ui.label(RichText::new(&c.name).strong());
                        ui.label(theme::muted(&c.detail));
                    });
                }
            });
            if !self.diagnosis.is_empty() {
                theme::card(ui, |ui| {
                    ui.label(RichText::new(&self.diagnosis).strong());
                });
            }
        }
    }

    pub(crate) fn ui_net_dns(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.dns_host).desired_width(320.0));
                if self.run_button(ui, "Resolve") {
                    let h = self.dns_host.trim().to_string();
                    self.spawn(ctx, "Resolving", move |_| Msg::Dns(net::dns_lookup(&h)));
                }
            });
        });
        if let Some(r) = &self.dns_result {
            theme::card(ui, |ui| match &r.error {
                Some(e) => {
                    ui.label(theme::bad_text(format!("{}: {e}", r.host)));
                }
                None => {
                    for a in &r.addresses {
                        ui.monospace(a.to_string());
                    }
                    ui.label(theme::muted(format!("answered in {} ms", r.elapsed_ms)));
                }
            });
        }
    }

    pub(crate) fn ui_net_ports(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        theme::card(ui, |ui| {
            egui::Grid::new("portform").num_columns(2).show(ui, |ui| {
                ui.label(theme::muted("Host"));
                ui.add(egui::TextEdit::singleline(&mut self.port_host).desired_width(300.0));
                ui.end_row();
                ui.label(theme::muted("Ports"));
                ui.add(egui::TextEdit::singleline(&mut self.port_spec).desired_width(300.0));
                ui.end_row();
            });
            ui.checkbox(&mut self.show_closed, "Show closed ports");
            if self.run_button(ui, "Scan") {
                match net::parse_ports(&self.port_spec) {
                    Ok(list) => {
                        let host = self.port_host.trim().to_string();
                        self.spawn(ctx, "Scanning ports", move |_| {
                            Msg::Ports(net::scan_ports(&host, &list, Duration::from_millis(1500), 64))
                        });
                    }
                    Err(e) => self.status = e,
                }
            }
        });
        if !self.port_results.is_empty() {
            let open = self.port_results.iter().filter(|r| r.open).count();
            theme::card(ui, |ui| {
                ui.label(theme::muted(format!("{open} open / {} scanned", self.port_results.len())));
                for r in self.port_results.iter().filter(|r| self.show_closed || r.open) {
                    if r.open {
                        ui.label(theme::ok_text(format!("{:>5}  open   {} ms", r.port, r.latency_ms.unwrap_or(0))));
                    } else {
                        ui.label(theme::muted(format!("{:>5}  closed  {}", r.port, r.error.as_deref().unwrap_or(""))));
                    }
                }
            });
        }
    }

    pub(crate) fn ui_net_shares(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "List mapped drives") {
            self.spawn(ctx, "Reading mapped drives", |_| Msg::Shares(platform::mapped_drives()));
        }
        match &self.shares {
            Some(Ok(t)) => {
                theme::card(ui, |ui| {
                    ui.label(RichText::new(t.trim()).monospace());
                });
            }
            Some(Err(e)) => {
                theme::card(ui, |ui| {
                    ui.label(theme::warn_text(e));
                });
            }
            None => {}
        }
    }
}
