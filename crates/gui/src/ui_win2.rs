//! Security check, accounts, devices, printers, software and the ping graph.

use crate::table::{col, col_w, Cell};
use crate::{theme, App, Msg};
use eframe::egui::{self, Color32, RichText};
use kitbag_core::security::Status;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::ui_win::error_card;
use crate::widgets::{self as w, Status as St};

fn note(ui: &mut egui::Ui, text: &str) {
    w::card(ui, |ui| {
        ui.label(theme::dim(text));
    });
}

fn sec_status(s: Status) -> St {
    match s {
        Status::Good => St::Ok,
        Status::Warning => St::Check,
        Status::Bad => St::Fix,
        Status::Unknown => St::NotChecked,
    }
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
                let count = |st: Status| v.iter().filter(|c| c.status == st).count();
                w::tile_row(ui, &[
                    ("OK", count(Status::Good).to_string(), "items", theme::OK),
                    ("Check", count(Status::Warning).to_string(), "items", theme::WARN),
                    ("Fix", count(Status::Bad).to_string(), "items", theme::FIX),
                    ("Not checked", count(Status::Unknown).to_string(), "items", theme::MUTED),
                ]);
                ui.add_space(theme::GAP - ui.spacing().item_spacing.y);
                let mut order: Vec<_> = v.iter().collect();
                order.sort_by_key(|c| match c.status {
                    Status::Bad => 0,
                    Status::Warning => 1,
                    Status::Unknown => 2,
                    Status::Good => 3,
                });
                w::card_titled(ui, "Security settings", |ui| {
                    w::rows(ui, &order, |ui, _, c| w::status_row(ui, Some(sec_status(c.status)), &c.name, &[&c.detail]));
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::SHIELD_CHECK, "Not checked yet", "Check antivirus, firewall, encryption, updates and activation on one page."),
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
                w::card_titled(ui, "Local accounts", |ui| {
                    w::rows(ui, &r.accounts, |ui, _, a| {
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                w::pill_row(ui, |ui| {
                                    ui.label(theme::semibold(&a.name, theme::T_BODY).color(theme::TEXT));
                                    if a.is_admin {
                                        w::pill(ui, "", "Administrator", theme::WARN, theme::WARN_BG);
                                    }
                                    if !a.enabled {
                                        w::pill(ui, "", "Disabled", theme::MUTED, theme::NEUTRAL_BG);
                                    }
                                });
                                let last = if a.last_logon.is_empty() { "never".to_string() } else { a.last_logon.replace('T', " ") };
                                ui.label(theme::muted(format!("Last sign-in: {last}")));
                                for warn in &a.warnings {
                                    ui.add(egui::Label::new(theme::warn_text(warn)).wrap());
                                }
                            });
                        });
                    });
                });
                if !r.other_admins.is_empty() {
                    w::card_titled(ui, "Other administrators", |ui| {
                        for o in &r.other_admins {
                            ui.label(o);
                        }
                    });
                }
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::USERS, "Not checked yet", "List local accounts, who is an administrator, and risky settings."),
        }
    }

    pub(crate) fn ui_sys_devices(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "Scan devices") {
            self.spawn(ctx, "Scanning devices", |_| Msg::Devices(kitbag_core::devices::scan()));
        }
        match &self.devices {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(r)) => {
                w::card_titled(ui, "Devices with a problem", |ui| {
                    if r.problems.is_empty() {
                        ui.horizontal(|ui| {
                            w::badge(ui, St::Ok);
                            ui.label("No devices report a problem.");
                        });
                    }
                    w::rows(ui, &r.problems, |ui, _, p| {
                        w::status_row(ui, Some(St::Fix), &p.name, &[&format!("{}  ·  error code {}", p.class, p.code), &p.explanation]);
                    });
                });
                let rows: Vec<Vec<Cell>> = r
                    .oldest_drivers
                    .iter()
                    .map(|d| vec![Cell::text(d.date.clone()), Cell::text(d.device.clone()).strong(), Cell::text(d.version.clone()).mono(), Cell::text(d.maker.clone()).color(theme::MUTED)])
                    .collect();
                w::card_titled(ui, "Oldest installed drivers", |ui| {
                    ui.label(theme::muted("Age alone is not a fault; old drivers are worth a look when a device misbehaves."));
                    self.table(ui, "drvgrid", &[col("Date"), col_w("Device", 44), col("Version"), col_w("Maker", 30)], &rows, false);
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::USB, "Not checked yet", "Find devices Windows flags with an error and the oldest drivers."),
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
                w::card_titled(ui, "Printers", |ui| {
                    w::rows(ui, v, |ui, _, p| {
                        let normal = p.status.eq_ignore_ascii_case("Normal") || p.status.is_empty();
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            w::pill_row(ui, |ui| {
                                ui.label(theme::semibold(&p.name, theme::T_BODY).color(theme::TEXT));
                                if normal {
                                    w::pill(ui, egui_phosphor::regular::CHECK, if p.status.is_empty() { "Ready" } else { &p.status }, theme::OK, theme::OK_BG);
                                } else {
                                    w::pill(ui, egui_phosphor::regular::EXCLAMATION_MARK, &p.status, theme::WARN, theme::WARN_BG);
                                }
                                if p.is_default {
                                    w::pill(ui, "", "Default", theme::LINK, theme::SELECTED);
                                }
                            });
                            ui.label(theme::muted(format!("{}  ·  port {}  ·  {} job(s) queued", p.driver, p.port, p.jobs)));
                            if let Some(a) = &p.advice {
                                ui.add(egui::Label::new(RichText::new(a).color(theme::TEXT)).wrap());
                            }
                        });
                    });
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::PRINTER, "Not listed yet", "Show installed printers, their status and queued jobs."),
        }
    }

    pub(crate) fn ui_sys_software(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                if self.run_button(ui, "List installed programs") {
                    self.spawn(ctx, "Reading installed programs", |_| Msg::Programs(kitbag_core::software::installed()));
                }
                if self.run_button_secondary(ui, "Check for updates") {
                    self.spawn(ctx, "Checking for updates (winget)", |_| Msg::Updates(kitbag_core::software::updates()));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    w::input_w(ui, &mut self.software_filter, "Filter by name", "Filter software by name", 240.0);
                });
            });
            ui.label(theme::muted("Update check uses winget and can take up to a minute. Kitbag only lists updates; it does not install anything."));
        });
        let f = self.software_filter.trim().to_lowercase();
        match self.updates.clone() {
            Some(Err(e)) => error_card(ui, &e),
            Some(Ok(v)) if v.is_empty() => note(ui, "Everything winget knows about is up to date."),
            Some(Ok(v)) => {

                let rows: Vec<Vec<Cell>> = v
                    .iter()
                    .filter(|x| f.is_empty() || x.name.to_lowercase().contains(&f))
                    .map(|x| vec![Cell::text(x.name.clone()).strong(), Cell::text(x.current.clone()).color(theme::MUTED), Cell::text(x.available.clone()).color(theme::OK), Cell::text(x.source.clone()).color(theme::MUTED)])
                    .collect();
                w::card_titled(ui, &format!("Updates available ({})", v.len()), |ui| {
                    self.table(ui, "updtable", &[col_w("Program", 44), col("Installed"), col("Available"), col("Source")], &rows, false);
                });
            }
            None => {}
        }
        match self.programs.clone() {
            Some(Err(e)) => error_card(ui, &e),
            Some(Ok(v)) => {
                let shown: Vec<_> = v.iter().filter(|p| f.is_empty() || p.name.to_lowercase().contains(&f)).collect();
                let title = format!("Installed programs ({} of {})", shown.len(), v.len());
                let rows: Vec<Vec<Cell>> = shown
                    .iter()
                    .map(|p| {
                        vec![
                            Cell::text(p.name.clone()).strong(),
                            Cell::text(p.version.clone()).color(theme::MUTED),
                            Cell::text(p.publisher.clone()).color(theme::MUTED),
                            Cell::text(p.installed.clone()).color(theme::MUTED),
                            p.size_mb.map(|m| Cell::num(m as f64, format!("{m} MB")).mono()).unwrap_or_else(|| Cell::num(-1.0, "")),
                        ]
                    })
                    .collect();
                w::card_titled(ui, &title, |ui| {
                    self.table(ui, "progtable", &[col_w("Program", 44), col_w("Version", 18), col_w("Publisher", 30), col("Installed"), col("Size")], &rows, false);
                });
            }
            None => {
                if self.updates.is_none() {
                    crate::charts::empty_state(ui, egui_phosphor::regular::PACKAGE, "Nothing listed yet", "List what is installed, or check which programs have newer versions available.");
                }
            }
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
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                let enter = ui.add_enabled_ui(!running, |ui| w::input_mono(ui, &mut self.ping_host, "1.1.1.1", "Host to ping", 280.0)).inner;
                let go = enter.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !running {
                    if w::primary(ui, egui_phosphor::regular::PLAY, "Start").clicked() || go {
                        self.start_ping(ctx);
                    }
                } else if w::btn(ui, egui_phosphor::regular::STOP, "Stop").clicked() {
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
        let lat_color = |ms: f64| if ms < 60.0 { theme::OK } else if ms < 150.0 { theme::WARN } else { theme::FIX };
        let loss_color = if st.loss_percent == 0.0 { theme::OK } else if st.loss_percent < 2.0 { theme::WARN } else { theme::FIX };
        let headline = if st.loss_percent >= 2.0 || st.avg_ms.map_or(false, |a| a >= 150.0) {
            theme::FIX
        } else if st.loss_percent > 0.0 || st.avg_ms.map_or(false, |a| a >= 60.0) {
            theme::WARN
        } else {
            theme::OK
        };
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                w::badge(ui, if headline == theme::OK { St::Ok } else if headline == theme::WARN { St::Check } else { St::Fix });
                ui.label(theme::semibold(&st.verdict, theme::T_BODY).color(theme::TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(theme::muted(format!("{} sent, {} lost", st.sent, st.lost)));
                });
            });
            ui.add_space(theme::S2);
            let ms = |v: Option<f64>| v.map(|x| format!("{x:.0}")).unwrap_or("-".into());
            let tiles: [(&str, String, &str, Color32); 5] = [
                ("AVERAGE", ms(st.avg_ms), "ms", st.avg_ms.map(&lat_color).unwrap_or(theme::MUTED)),
                ("BEST", ms(st.min_ms), "ms", st.min_ms.map(&lat_color).unwrap_or(theme::MUTED)),
                ("WORST", ms(st.max_ms), "ms", st.max_ms.map(&lat_color).unwrap_or(theme::MUTED)),
                ("JITTER", st.jitter_ms.map(|j| format!("{j:.1}")).unwrap_or("-".into()), "ms", theme::TEXT),
                ("LOST", format!("{:.1}", st.loss_percent), "%", loss_color),
            ];
            crate::charts::tile_row(ui, &tiles);
        });
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::card_title("Response time"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (kind, text) in [(2, "Lost packet"), (1, "Average"), (0, "Response")] {
                        ui.label(theme::muted(text));
                        let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 14.0), egui::Sense::hover());
                        let p = ui.painter();
                        match kind {
                            0 => p.line_segment([r.left_center(), r.right_center()], egui::Stroke::new(2.2_f32, theme::ACCENT)),
                            1 => p.line_segment([r.left_center(), r.right_center()], egui::Stroke::new(1.2_f32, theme::MUTED)),
                            _ => p.circle_filled(r.center(), 3.5, theme::FIX),
                        };
                        ui.add_space(theme::S2);
                    }
                });
            });
            ui.add_space(theme::S1);

            const SLOTS: usize = 180; // 3 minutes at one ping a second
            let width = ui.available_width();
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 190.0), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            let plot = egui::Rect::from_min_max(rect.min + egui::vec2(46.0, 14.0), rect.max - egui::vec2(14.0, 26.0));

            let shown: Vec<Option<f64>> = samples.iter().rev().take(SLOTS).rev().cloned().collect();
            let offset = SLOTS - shown.len(); // newest sample is always at the right edge
            let peak = shown.iter().flatten().cloned().fold(0.0_f64, f64::max);
            let max_ms = [50.0, 100.0, 150.0, 200.0, 300.0, 500.0, 1000.0, 1500.0]
                .into_iter()
                .find(|c| *c >= peak * 1.1)
                .unwrap_or(peak * 1.1);
            let x_at = |slot: usize| plot.left() + plot.width() * slot as f32 / (SLOTS - 1) as f32;
            let y_at = |ms: f64| plot.bottom() - plot.height() * (ms.min(max_ms) / max_ms) as f32;
            let grid = theme::BORDER.gamma_multiply(0.7);

            // grid + y labels
            for k in 0..=4 {
                let ms = max_ms * k as f64 / 4.0;
                let y = y_at(ms);
                let stroke = egui::Stroke::new(1.0_f32, if k == 0 { theme::RAISED } else { grid });
                painter.line_segment([egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)], stroke);
                painter.text(egui::pos2(plot.left() - 8.0, y), egui::Align2::RIGHT_CENTER, if k == 4 { format!("{ms:.0} ms") } else { format!("{ms:.0}") }, theme::font(theme::T_LABEL), theme::MUTED);
            }
            // x labels
            for (ago, label) in [(179usize, "3 min ago"), (120, "2 min"), (60, "1 min"), (0, "now")] {
                let x = x_at(SLOTS - 1 - ago);
                let align = if ago == 179 { egui::Align2::LEFT_TOP } else if ago == 0 { egui::Align2::RIGHT_TOP } else { egui::Align2::CENTER_TOP };
                painter.text(egui::pos2(x, plot.bottom() + 8.0), align, label, theme::font(theme::T_LABEL), theme::MUTED);
                if ago != 0 && ago != 179 {
                    painter.line_segment([egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())], egui::Stroke::new(1.0_f32, grid));
                }
            }

            // lost packets: soft red band with a marker on the baseline
            let band = (plot.width() / (SLOTS - 1) as f32).max(4.0);
            for (i, s) in shown.iter().enumerate() {
                if s.is_none() {
                    let x = x_at(offset + i);
                    painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x - band / 2.0, plot.top()), egui::pos2(x + band / 2.0, plot.bottom())), 0.0, theme::FIX.gamma_multiply(0.14));
                    painter.circle_filled(egui::pos2(x, plot.bottom()), 3.5, theme::FIX);
                }
            }

            // average line
            if let Some(avg) = st.avg_ms {
                let y = y_at(avg);
                painter.extend(egui::Shape::dashed_line(&[egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)], egui::Stroke::new(1.0_f32, theme::MUTED.gamma_multiply(0.8)), 5.0, 4.0));
            }

            // gradient area under the line, then the line itself
            let mut mesh = egui::epaint::Mesh::default();
            // 14 % area fill, as on every graph.
            let top = Color32::from_rgba_unmultiplied(theme::ACCENT.r(), theme::ACCENT.g(), theme::ACCENT.b(), 36);
            let bottom = top;
            let mut prev: Option<egui::Pos2> = None;
            let mut points: Vec<egui::Pos2> = Vec::new();
            for (i, s) in shown.iter().enumerate() {
                match s {
                    Some(ms) => {
                        let p = egui::pos2(x_at(offset + i), y_at(*ms));
                        if let Some(q) = prev {
                            let base = mesh.vertices.len() as u32;
                            for (pos, color) in [(q, top), (p, top), (egui::pos2(p.x, plot.bottom()), bottom), (egui::pos2(q.x, plot.bottom()), bottom)] {
                                mesh.vertices.push(egui::epaint::Vertex { pos, uv: egui::epaint::WHITE_UV, color });
                            }
                            mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                        }
                        prev = Some(p);
                        points.push(p);
                    }
                    None => prev = None,
                }
            }
            painter.add(egui::Shape::mesh(mesh));
            // redraw lines above the fill so they stay crisp
            let mut prev: Option<egui::Pos2> = None;
            for s in shown.iter().enumerate() {
                match s.1 {
                    Some(ms) => {
                        let p = egui::pos2(x_at(offset + s.0), y_at(*ms));
                        if let Some(q) = prev {
                            painter.line_segment([q, p], egui::Stroke::new(2.0_f32, theme::ACCENT));
                        }
                        prev = Some(p);
                    }
                    None => prev = None,
                }
            }
            if points.len() <= 60 {
                for p in &points {
                    painter.circle_filled(*p, 2.5, theme::ACCENT);
                }
            }
            // latest reading gets a halo
            if let Some(Some(last)) = shown.last() {
                let p = egui::pos2(x_at(SLOTS - 1), y_at(*last));
                let c = lat_color(*last);
                painter.circle_filled(p, 8.0, c.gamma_multiply(0.22));
                painter.circle_filled(p, 4.0, c);
                painter.circle_stroke(p, 4.0, egui::Stroke::new(1.5_f32, theme::PAGE));
            }

            // hover read-out
            if let Some(pos) = resp.hover_pos().filter(|p| plot.expand2(egui::vec2(6.0, 0.0)).contains(*p)) {
                let slot = (((pos.x - plot.left()) / plot.width()) * (SLOTS - 1) as f32).round().clamp(0.0, (SLOTS - 1) as f32) as usize;
                if slot >= offset {
                    let s = shown[slot - offset];
                    let x = x_at(slot);
                    painter.line_segment([egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())], egui::Stroke::new(1.0_f32, theme::MUTED.gamma_multiply(0.6)));
                    let ago = SLOTS - 1 - slot;
                    let when = if ago == 0 { "now".to_string() } else { format!("{ago} s ago") };
                    let (text, color) = match s {
                        Some(ms) => {
                            painter.circle_filled(egui::pos2(x, y_at(ms)), 4.5, lat_color(ms));
                            (format!("{ms:.0} ms   {when}"), theme::TEXT)
                        }
                        None => ("Lost packet   ".to_string() + &when, theme::FIX),
                    };
                    let _ = color;
                    w::hover_note(&painter, plot, x, &text);
                }
            }
        });
    }
}
