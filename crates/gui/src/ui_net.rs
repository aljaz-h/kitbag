use crate::{theme, App, Msg};
use eframe::egui::{self, RichText};
use kitbag_core::{net, platform};
use std::time::Duration;

impl App {
    pub(crate) fn ui_net_doctor(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "Run diagnostics") {
            self.start_doctor(ctx);
        }
if self.checks.is_empty() && !self.busy {
            crate::charts::empty_state(ui, egui_phosphor::regular::STETHOSCOPE, "No diagnosis yet", "Run the diagnostics to check each network layer and find out where it breaks.");
        }
        if !self.checks.is_empty() {
            crate::widgets::card(ui, |ui| {
                for c in &self.checks {
                    ui.horizontal(|ui| {
                        if c.ok {
                            ui.label(theme::ok_text("OK  "));
                        } else {
                            ui.label(theme::bad_text("FAIL"));
                        }
                        ui.label(RichText::new(&c.name).family(crate::theme::semibold_family()));
                        ui.label(theme::muted(&c.detail));
                    });
                }
            });
            if !self.diagnosis.is_empty() {
                crate::widgets::card(ui, |ui| {
                    ui.label(RichText::new(&self.diagnosis).family(crate::theme::semibold_family()));
                });
            }
        }
    }

    pub(crate) fn ui_net_trace(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                crate::widgets::named(ui.add(egui::TextEdit::singleline(&mut self.trace_host).desired_width(320.0)), "Host to trace");
                if self.run_button(ui, "Trace route") {
                    let h = self.trace_host.trim().to_string();
                    self.trace_result = None;
                    self.spawn(ctx, "Tracing route", move |_| Msg::Trace(kitbag_core::trace::trace(&h, 30)));
                }
            });
            ui.label(theme::muted("Takes up to a minute or two when routers do not answer."));
        });
if self.trace_result.is_none() && !self.busy {
            crate::charts::empty_state(ui, egui_phosphor::regular::SIGNPOST, "No trace yet", "See every router between this PC and a destination, and where traffic stops.");
        }
        if let Some(r) = &self.trace_result {
            if let Some(e) = &r.error {
                crate::widgets::card(ui, |ui| {
                    ui.label(theme::bad_text(e));
                });
                return;
            }
            crate::widgets::card(ui, |ui| {
                ui.label(RichText::new(&r.summary).family(crate::theme::semibold_family()));
            });
            crate::widgets::card(ui, |ui| {
                egui::Grid::new("tracegrid").num_columns(4).spacing([18.0, 4.0]).striped(true).show(ui, |ui| {
                    ui.label(theme::muted("Hop"));
                    ui.label(theme::muted("Router"));
                    ui.label(theme::muted("Avg"));
                    ui.label(theme::muted("Lost"));
                    ui.end_row();
                    for h in &r.hops {
                        ui.label(h.number.to_string());
                        match &h.addr {
                            Some(a) => ui.monospace(a),
                            None => ui.label(theme::muted("no answer")),
                        };
                        match h.avg_ms() {
                            Some(a) => ui.label(format!("{a:.0} ms")),
                            None => ui.label(theme::muted("-")),
                        };
                        let loss = h.loss_percent();
                        if loss == 0.0 {
                            ui.label(theme::muted("0%"));
                        } else if loss < 100.0 {
                            ui.label(theme::warn_text(format!("{loss:.0}%")));
                        } else {
                            ui.label(theme::bad_text("100%"));
                        }
                        ui.end_row();
                    }
                });
            });
        }
    }

    pub(crate) fn ui_net_dns(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                crate::widgets::named(ui.add(egui::TextEdit::singleline(&mut self.dns_host).desired_width(320.0)), "Name to look up");
                if self.run_button(ui, "Resolve") {
                    let h = self.dns_host.trim().to_string();
                    self.spawn(ctx, "Resolving", move |_| Msg::Dns(net::dns_lookup(&h)));
                }
            });
        });
        if let Some(r) = &self.dns_result {
            crate::widgets::card(ui, |ui| match &r.error {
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
        crate::widgets::card(ui, |ui| {
            egui::Grid::new("portform").num_columns(2).show(ui, |ui| {
                ui.label(theme::muted("Host"));
                crate::widgets::named(ui.add(egui::TextEdit::singleline(&mut self.port_host).desired_width(300.0)), "Host to check");
                ui.end_row();
                ui.label(theme::muted("Ports"));
                crate::widgets::named(ui.add(egui::TextEdit::singleline(&mut self.port_spec).desired_width(300.0)), "Ports to check");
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
            crate::widgets::card(ui, |ui| {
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
                crate::widgets::card(ui, |ui| {
                    ui.label(RichText::new(t.trim()).monospace());
                });
            }
            Some(Err(e)) => {
                crate::widgets::card(ui, |ui| {
                    ui.label(theme::warn_text(e));
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::LINK, "Not read yet", "Show the network drives mapped on this PC and whether they are connected."),
        }
    }
}
