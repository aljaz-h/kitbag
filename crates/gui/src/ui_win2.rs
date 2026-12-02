//! Security check, accounts, devices, printers, software and the ping graph.

use crate::{theme, App, Msg};
use eframe::egui::{self, Color32, RichText};
use kitbag_core::security::Status;
use std::sync::atomic::Ordering;
use std::time::Duration;

fn note(ui: &mut egui::Ui, text: &str) {
    theme::card(ui, |ui| {
        ui.label(theme::muted(text));
    });
}

fn error_card(ui: &mut egui::Ui, e: &str) {
    theme::card(ui, |ui| {
        ui.label(theme::warn_text(e));
    });
}

impl App {
    pub(crate) fn ui_sys_security(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "Run security check") {
            self.spawn(ctx, "Checking security settings", |_| Msg::Security(kitbag_core::security::run()));
        }
        ui.label(theme::muted("Read only. Some items need Run as administrator to be read; those show as unknown."));
        match &self.security {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(v)) => {
                let bad = v.iter().filter(|c| c.status == Status::Bad).count();
                let warn = v.iter().filter(|c| c.status == Status::Warning).count();
                theme::card(ui, |ui| {
                    let (txt, col) = if bad > 0 {
                        (format!("{bad} problem(s) need attention"), theme::BAD)
                    } else if warn > 0 {
                        (format!("{warn} item(s) worth a look"), theme::WARN)
                    } else {
                        ("No problems found".to_string(), theme::OK)
                    };
                    ui.label(RichText::new(txt).size(18.0).strong().color(col));
                });
                for c in v {
                    theme::card(ui, |ui| {
                        let (tag, col) = match c.status {
                            Status::Good => ("OK", theme::OK),
                            Status::Warning => ("CHECK", theme::WARN),
                            Status::Bad => ("FIX", theme::BAD),
                            Status::Unknown => ("?", theme::MUTED),
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tag).strong().color(col));
                            ui.label(RichText::new(&c.name).strong());
                        });
                        ui.label(&c.detail);
                    });
                }
            }
            None => {}
        }
    }

    pub(crate) fn ui_sys_accounts(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "List accounts") {
            self.spawn(ctx, "Reading accounts", |_| Msg::Accounts(kitbag_core::accounts::list()));
        }
        ui.label(theme::muted("Local accounts only. Domain accounts are listed when they are members of Administrators."));
        match &self.accounts {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(r)) => {
                for a in &r.accounts {
                    theme::card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&a.name).strong());
                            if a.is_admin {
                                ui.label(theme::warn_text("administrator"));
                            }
                            if !a.enabled {
                                ui.label(theme::muted("disabled"));
                            }
                        });
                        let last = if a.last_logon.is_empty() { "never".to_string() } else { a.last_logon.replace('T', " ") };
                        ui.label(theme::muted(format!("Last sign-in: {last}")));
                        for w in &a.warnings {
                            ui.label(theme::warn_text(w));
                        }
                    });
                }
                if !r.other_admins.is_empty() {
                    theme::section(ui, "Other administrators");
                    theme::card(ui, |ui| {
                        for o in &r.other_admins {
                            ui.label(o);
                        }
                    });
                }
            }
            None => {}
        }
    }

    pub(crate) fn ui_sys_devices(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "Scan devices") {
            self.spawn(ctx, "Scanning devices", |_| Msg::Devices(kitbag_core::devices::scan()));
        }
        match &self.devices {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(r)) => {
                if r.problems.is_empty() {
                    theme::card(ui, |ui| {
                        ui.label(theme::ok_text("No devices report a problem."));
                    });
                }
                for p in &r.problems {
                    theme::card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&p.name).strong());
                            ui.label(theme::muted(format!("{}  |  error code {}", p.class, p.code)));
                        });
                        ui.label(&p.explanation);
                    });
                }
                theme::section(ui, "Oldest installed drivers");
                ui.label(theme::muted("Age alone is not a fault; old drivers are worth a look when a device misbehaves."));
                theme::card(ui, |ui| {
                    egui::Grid::new("drvgrid").num_columns(4).spacing([18.0, 4.0]).striped(true).show(ui, |ui| {
                        for h in ["Date", "Device", "Version", "Maker"] {
                            ui.label(theme::muted(h));
                        }
                        ui.end_row();
                        for d in &r.oldest_drivers {
                            ui.label(&d.date);
                            ui.label(&d.device);
                            ui.label(&d.version);
                            ui.label(theme::muted(&d.maker));
                            ui.end_row();
                        }
                    });
                });
            }
            None => {}
        }
    }

    pub(crate) fn ui_sys_printers(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "List printers") {
            self.spawn(ctx, "Reading printers", |_| Msg::Printers(kitbag_core::printers::list()));
        }
        match &self.printers {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(v)) if v.is_empty() => note(ui, "No printers are installed."),
            Some(Ok(v)) => {
                for p in v {
                    theme::card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&p.name).strong());
                            if p.is_default {
                                ui.label(theme::muted("default"));
                            }
                            let normal = p.status.eq_ignore_ascii_case("Normal") || p.status.is_empty();
                            if normal {
                                ui.label(theme::ok_text(if p.status.is_empty() { "ready" } else { &p.status }));
                            } else {
                                ui.label(theme::warn_text(&p.status));
                            }
                        });
                        ui.label(theme::muted(format!("{}  |  port {}  |  {} job(s) queued", p.driver, p.port, p.jobs)));
                        if let Some(a) = &p.advice {
                            ui.label(a);
                        }
                    });
                }
            }
            None => {}
        }
    }

    pub(crate) fn ui_sys_software(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                if self.run_button(ui, "List installed programs") {
                    self.spawn(ctx, "Reading installed programs", |_| Msg::Programs(kitbag_core::software::installed()));
                }
                if self.run_button(ui, "Check for updates") {
                    self.spawn(ctx, "Checking for updates (winget)", |_| Msg::Updates(kitbag_core::software::updates()));
                }
                ui.add(egui::TextEdit::singleline(&mut self.software_filter).hint_text("Filter by name...").desired_width(200.0));
            });
            ui.label(theme::muted("Update check uses winget and can take up to a minute. Kitbag only lists updates; it does not install anything."));
        });
        let f = self.software_filter.trim().to_lowercase();
        match &self.updates {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(v)) if v.is_empty() => note(ui, "Everything winget knows about is up to date."),
            Some(Ok(v)) => {
                theme::section(ui, &format!("Updates available ({})", v.len()));
                theme::card(ui, |ui| {
                    egui::Grid::new("updgrid").num_columns(3).spacing([18.0, 4.0]).striped(true).show(ui, |ui| {
                        for x in v.iter().filter(|x| f.is_empty() || x.name.to_lowercase().contains(&f)) {
                            ui.label(&x.name);
                            ui.label(theme::muted(&x.current));
                            ui.label(theme::ok_text(&x.available));
                            ui.end_row();
                        }
                    });
                });
            }
            None => {}
        }
        match &self.programs {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(v)) => {
                let shown: Vec<_> = v.iter().filter(|p| f.is_empty() || p.name.to_lowercase().contains(&f)).collect();
                theme::section(ui, &format!("Installed programs ({} of {})", shown.len(), v.len()));
                theme::card(ui, |ui| {
                    egui::Grid::new("proggrid").num_columns(4).spacing([18.0, 4.0]).striped(true).show(ui, |ui| {
                        for p in shown.iter().take(800) {
                            ui.label(&p.name);
                            ui.label(theme::muted(&p.version));
                            ui.label(theme::muted(&p.publisher));
                            ui.label(theme::muted(&p.installed));
                            ui.end_row();
                        }
                    });
                });
            }
            None => {}
        }
    }

    pub(crate) fn start_ping(&mut self, ctx: &egui::Context) {
        let host = self.ping_host.trim().to_string();
        if !kitbag_core::ping::valid_host(&host) {
            self.status = "Enter a hostname or IP address.".into();
            return;
        }
        self.ping_running.store(false, Ordering::Relaxed); // stop any older run
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        self.ping_running = flag.clone();
        self.ping_samples = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let samples = self.ping_samples.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            while flag.load(Ordering::Relaxed) {
                let t0 = std::time::Instant::now();
                let r = kitbag_core::ping::ping_once(&host, 1500);
                if let Ok(mut s) = samples.lock() {
                    s.push(r);
                    if s.len() > 3600 {
                        s.remove(0);
                    }
                }
                ctx2.request_repaint();
                let spent = t0.elapsed();
                if spent < Duration::from_millis(1000) {
                    std::thread::sleep(Duration::from_millis(1000) - spent);
                }
            }
        });
    }

    pub(crate) fn ui_net_ping(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let running = self.ping_running.load(Ordering::Relaxed);
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_enabled(!running, egui::TextEdit::singleline(&mut self.ping_host).desired_width(260.0));
                if !running {
                    if ui.button(RichText::new(format!("{}  Start", egui_phosphor::regular::PLAY)).strong()).clicked() {
                        self.start_ping(ctx);
                    }
                } else if ui.button(RichText::new(format!("{}  Stop", egui_phosphor::regular::X)).strong()).clicked() {
                    self.ping_running.store(false, Ordering::Relaxed);
                }
            });
            ui.label(theme::muted("One ping per second. Try 1.1.1.1 for the internet, or your router's address (often 192.168.1.1) for the local network."));
        });
        let samples = self.ping_samples.lock().map(|s| s.clone()).unwrap_or_default();
        if samples.is_empty() {
            return;
        }
        let st = kitbag_core::ping::stats(&samples);
        theme::card(ui, |ui| {
            ui.label(RichText::new(&st.verdict).strong());
            let f = |v: Option<f64>| v.map(|x| format!("{x:.0} ms")).unwrap_or("-".into());
            ui.label(theme::muted(format!(
                "sent {}  |  lost {} ({:.1}%)  |  min {}  avg {}  max {}  |  jitter {}",
                st.sent,
                st.lost,
                st.loss_percent,
                f(st.min_ms),
                f(st.avg_ms),
                f(st.max_ms),
                st.jitter_ms.map(|j| format!("{j:.1} ms")).unwrap_or("-".into())
            )));
        });
        theme::card(ui, |ui| {
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 170.0), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 4.0, Color32::from_rgb(0x14, 0x16, 0x18));
            let shown: Vec<Option<f64>> = samples.iter().rev().take(180).rev().cloned().collect();
            let max_ms = shown.iter().flatten().cloned().fold(50.0_f64, f64::max) * 1.15;
            let n = shown.len().max(2);
            let x_at = |i: usize| rect.left() + 6.0 + (rect.width() - 12.0) * i as f32 / (n - 1) as f32;
            let y_at = |ms: f64| rect.bottom() - 6.0 - (rect.height() - 12.0) * (ms / max_ms) as f32;
            for frac in [0.25_f64, 0.5, 0.75] {
                let y = y_at(max_ms * frac);
                painter.line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], egui::Stroke::new(1.0_f32, Color32::from_rgb(0x2c, 0x30, 0x35)));
                painter.text(egui::pos2(rect.left() + 4.0, y - 2.0), egui::Align2::LEFT_BOTTOM, format!("{:.0} ms", max_ms * frac), egui::FontId::proportional(10.0), theme::MUTED);
            }
            let mut prev: Option<egui::Pos2> = None;
            for (i, s) in shown.iter().enumerate() {
                match s {
                    Some(ms) => {
                        let p = egui::pos2(x_at(i), y_at(*ms));
                        if let Some(q) = prev {
                            painter.line_segment([q, p], egui::Stroke::new(1.6_f32, theme::ACCENT));
                        }
                        prev = Some(p);
                    }
                    None => {
                        prev = None;
                        painter.line_segment([egui::pos2(x_at(i), rect.top() + 4.0), egui::pos2(x_at(i), rect.bottom() - 4.0)], egui::Stroke::new(2.0_f32, theme::BAD));
                    }
                }
            }
            ui.label(theme::muted("Blue line = response time. Red bars = lost packets. Shows the last 3 minutes."));
        });
    }
}
