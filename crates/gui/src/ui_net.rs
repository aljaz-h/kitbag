use crate::table::{col, col_w, Cell};
use crate::widgets::{self as w, Status};
use crate::{theme, App, Msg};
use eframe::egui;
use kitbag_core::{net, platform};
use std::time::Duration;

/// Enter in a text box runs the page's action.
fn entered(r: &egui::Response, ui: &egui::Ui) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

impl App {
    pub(crate) fn ui_net_doctor(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        w::card(ui, |ui| {
            if self.run_button(ui, "Run diagnostics") {
                self.start_doctor(ctx);
            }
            ui.label(theme::muted("Checks each layer in turn: adapter, address, gateway, DNS, internet."));
        });
        if self.checks.is_empty() && !self.busy {
            crate::charts::empty_state(ui, egui_phosphor::regular::STETHOSCOPE, "No diagnosis yet", "Run the diagnostics to check each network layer and find out where it breaks.");
        }
        if !self.checks.is_empty() {
            if !self.diagnosis.is_empty() {
                let failed = self.checks.iter().any(|c| !c.ok);
                if failed {
                    w::issue_banner(ui, w::Severity::Fix, &self.diagnosis, "", None);
                } else {
                    w::card(ui, |ui| {
                        ui.horizontal(|ui| {
                            w::badge(ui, Status::Ok);
                            ui.label(theme::semibold(&self.diagnosis, theme::T_BODY).color(theme::TEXT));
                        });
                    });
                }
            }
            w::card_titled(ui, "Steps", |ui| {
                w::rows(ui, &self.checks, |ui, _, c| {
                    w::status_row(ui, Some(if c.ok { Status::Ok } else { Status::Fix }), &c.name, &[&c.detail]);
                });
            });
        }
    }

    pub(crate) fn ui_net_trace(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        w::card(ui, |ui| {
            w::field_label(ui, "Host or address");
            ui.horizontal(|ui| {
                let r = w::input_mono(ui, &mut self.trace_host, "example.com", "Host to trace", 320.0);
                if self.run_button(ui, "Trace route") || (entered(&r, ui) && !self.busy) {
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
        if let Some(r) = self.trace_result.clone() {
            if let Some(e) = &r.error {
                crate::ui_win::error_card(ui, e);
                return;
            }
            let rows: Vec<Vec<Cell>> = r
                .hops
                .iter()
                .map(|h| {
                    let loss = h.loss_percent();
                    vec![
                        Cell::num(h.number as f64, h.number.to_string()),
                        match &h.addr {
                            Some(a) => Cell::text(a.clone()).mono(),
                            None => Cell::text("no answer").color(theme::MUTED),
                        },
                        match h.avg_ms() {
                            Some(a) => Cell::num(a, format!("{a:.0} ms")),
                            None => Cell::num(-1.0, "-").color(theme::MUTED),
                        },
                        Cell::num(loss, format!("{loss:.0}%")).color(if loss == 0.0 { theme::MUTED } else if loss < 100.0 { theme::WARN } else { theme::FIX }),
                    ]
                })
                .collect();
            w::card(ui, |ui| {
                ui.label(theme::card_title("Route"));
                ui.add(egui::Label::new(theme::dim(&r.summary)).wrap());
                self.table(ui, "tracegrid", &[col("Hop"), col_w("Router", 48), col("Average"), col("Lost")], &rows, false);
            });
        }
    }

    pub(crate) fn ui_net_dns(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        w::card(ui, |ui| {
            w::field_label(ui, "Name to look up");
            ui.horizontal(|ui| {
                let r = w::input_mono(ui, &mut self.dns_host, "example.com", "Name to look up", 320.0);
                if self.run_button(ui, "Resolve") || (entered(&r, ui) && !self.busy) {
                    let h = self.dns_host.trim().to_string();
                    self.spawn(ctx, "Resolving", move |_| Msg::Dns(net::dns_lookup(&h)));
                }
            });
        });
        if let Some(r) = &self.dns_result {
            match &r.error {
                Some(e) => {
                    w::issue_row(ui, w::Severity::Fix, &format!("{} did not resolve", r.host), e, None);
                }
                None => {
                    w::card_titled(ui, &format!("Addresses for {}", r.host), |ui| {
                        for a in &r.addresses {
                            ui.add(egui::Label::new(theme::mono(a.to_string()).color(theme::TEXT)).selectable(true));
                        }
                        ui.label(theme::muted(format!("Answered in {} ms", r.elapsed_ms)));
                    });
                }
            }
        }
    }

    pub(crate) fn ui_net_ports(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        w::card(ui, |ui| {
            w::pair(
                ui,
                |ui| {
                    w::field_label(ui, "Host");
                    w::input_mono(ui, &mut self.port_host, "192.168.1.1", "Host to check", ui.available_width());
                },
                |ui| {
                    w::field_label(ui, "Ports");
                    w::input_mono(ui, &mut self.port_spec, "22,80,443,3389 or 1-1024", "Ports to check", ui.available_width());
                },
            );
            ui.horizontal(|ui| {
                if self.run_button(ui, "Scan") {
                    match net::parse_ports(&self.port_spec) {
                        Ok(list) => {
                            let host = self.port_host.trim().to_string();
                            self.spawn(ctx, "Scanning ports", move |_| Msg::Ports(net::scan_ports(&host, &list, Duration::from_millis(1500), 64)));
                        }
                        Err(e) => self.status = e,
                    }
                }
                w::checkbox(ui, &mut self.show_closed, "Show closed ports");
            });
        });
        if !self.port_results.is_empty() {
            let open = self.port_results.iter().filter(|r| r.open).count();
            let rows: Vec<Vec<Cell>> = self
                .port_results
                .iter()
                .filter(|r| self.show_closed || r.open)
                .map(|r| {
                    vec![
                        Cell::num(r.port as f64, r.port.to_string()).mono(),
                        if r.open { Cell::chip("Open", theme::OK).sort_by(crate::table::SortKey::Num(0.0)) } else { Cell::chip("Closed", theme::MUTED).sort_by(crate::table::SortKey::Num(1.0)) },
                        match r.latency_ms {
                            Some(ms) if r.open => Cell::num(ms as f64, format!("{ms} ms")),
                            _ => Cell::num(-1.0, ""),
                        },
                        Cell::text(r.error.clone().unwrap_or_default()).color(theme::MUTED),
                    ]
                })
                .collect();
            w::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::card_title("Results"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(theme::muted(format!("{open} open of {} scanned", self.port_results.len())));
                    });
                });
                if rows.is_empty() {
                    ui.label(theme::dim("No open ports. Tick \"Show closed ports\" to see the rest."));
                } else {
                    self.table(ui, "portresults", &[col("Port"), col("State"), col("Answer time"), col_w("Note", 50)], &rows, false);
                }
            });
        }
    }

    pub(crate) fn ui_net_shares(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        w::card(ui, |ui| {
            if self.run_button(ui, "List mapped drives") {
                self.spawn(ctx, "Reading mapped drives", |_| Msg::Shares(platform::mapped_drives()));
            }
        });
        match self.shares.clone() {
            Some(Ok(t)) => {
                w::card_titled(ui, "Mapped drives", |ui| {
                    let saved = match w::command_output(ui, "shares-out", t.trim(), 320.0) {
                        w::OutputAction::SaveText => Some(kitbag_core::export::save("Mapped drives", t.trim(), false)),
                        w::OutputAction::SaveHtml => Some(kitbag_core::export::save("Mapped drives", t.trim(), true)),
                        _ => None,
                    };
                    if let Some(r) = saved {
                        let until = ui.input(|i| i.time) + 4.0;
                        let (ok, text) = match r {
                            Ok(p) => (true, format!("Saved {}", p.display())),
                            Err(e) => (false, e),
                        };
                        self.toasts.push(w::Toast { ok, text, until });
                    }
                });
            }
            Some(Err(e)) => crate::ui_win::error_card(ui, &e),
            None => crate::charts::empty_state(ui, egui_phosphor::regular::LINK, "Not read yet", "Show the network drives mapped on this PC and whether they are connected."),
        }
    }
}
