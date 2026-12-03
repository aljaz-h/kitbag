//! Full health check, scheduled tasks, local network scan and hosts file pages, plus the
//! health summary that the Home screen shows.

use crate::charts::{empty_state, tile_row};
use crate::pages::Page;
use crate::table::{col, col_w, Cell, SortKey};
use crate::{theme, App, Msg};
use eframe::egui;
use egui_phosphor::regular as ic;
use kitbag_core::healthreport::{Health, HealthReport, HealthSection};
use kitbag_core::hosts::HostKind;

#[derive(Default)]
pub struct HealthState {
    pub running: bool,
    pub report: Option<HealthReport>,
}

pub fn section_page(id: &str) -> Option<Page> {
    Some(match id {
        "storage" => Page::DiskVolumes,
        "memory" => Page::SysProcs,
        "security" => Page::SysSecurity,
        "updates" => Page::SysSoftware,
        "battery" => Page::SysBattery,
        "startup" => Page::SysStartup,
        "services" => Page::SysServices,
        "events" => Page::SysEvents,
        _ => return None,
    })
}


/// One health area: status badge, title and summary, then each item, then a link to its page.
fn section_body(ui: &mut egui::Ui, sec: &HealthSection, goto: &mut Option<Page>) {
    use crate::widgets as w;
    for (k, it) in sec.items.iter().enumerate() {
        if k > 0 {
            w::divider(ui);
        }
        ui.horizontal_top(|ui| {
            ui.add_space(theme::S1);
            w::badge_slot(ui, crate::charts::health_status(it.status), 104.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(theme::semibold(&it.name, theme::T_BODY).color(theme::TEXT));
                ui.add(egui::Label::new(theme::dim(&it.detail)).wrap());
            });
        });
    }
    if let Some(p) = section_page(&sec.id) {
        ui.add_space(theme::S1);
        if w::button_compact(ui, w::Kind::Ghost, ic::ARROW_SQUARE_OUT, &format!("Open {}", p.title())).clicked() {
            *goto = Some(p);
        }
    }
}

impl App {
    pub(crate) fn start_health_check(&mut self, ctx: &egui::Context) {
        {
            let Ok(mut st) = self.health_report.lock() else { return };
            if st.running {
                return;
            }
            st.running = true;
        }
        let (state, ctx) = (self.health_report.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = kitbag_core::healthreport::run();
            if let Ok(mut st) = state.lock() {
                st.report = Some(r);
                st.running = false;
            }
            ctx.request_repaint();
        });
    }

    pub(crate) fn health_snapshot(&self) -> (bool, Option<HealthReport>) {
        self.health_report.lock().map(|s| (s.running, s.report.clone())).unwrap_or((false, None))
    }

    pub(crate) fn table(&mut self, ui: &mut egui::Ui, id: &'static str, cols: &[crate::table::Col], rows: &[Vec<Cell>], filter: bool) {
        let mut st = self.tables.remove(id).unwrap_or_default();
        crate::table::data_table(ui, id, &mut st, cols, rows, filter);
        self.tables.insert(id.to_string(), st);
    }

    pub(crate) fn ui_health(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::widgets as w;
        let (running, report) = self.health_snapshot();
        w::card(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.add_enabled_ui(!running, |ui| w::primary(ui, ic::PLAY, "Run full health check")).inner.clicked() {
                    self.start_health_check(ctx);
                }
                if running {
                    w::loading(ui, "Checking... this takes a few seconds.");
                }
            });
            ui.label(theme::muted("Read only. Leaves out the slow checks (software updates, drive SMART details, network scan); run those from their own pages."));
        });
        let Some(r) = report else {
            if !running {
                empty_state(ui, ic::HEART_STRAIGHT, "No health check yet", "Press the button above to check storage, memory, security, updates, start-up and recent errors in one go.");
            }
            return;
        };
        let count = |h: Health| r.sections.iter().filter(|s| s.status == h).count();
        let areas = |n: usize| if n == 1 { "area" } else { "areas" };
        let (good, warn, bad, unknown) = (count(Health::Good), count(Health::Warning), count(Health::Bad), count(Health::Unknown));
        tile_row(ui, &[
            ("All good", good.to_string(), areas(good), theme::OK),
            ("Check", warn.to_string(), areas(warn), theme::WARN),
            ("Fix", bad.to_string(), areas(bad), theme::FIX),
            ("Not checked", unknown.to_string(), areas(unknown), theme::MUTED),
        ]);
        ui.add_space(theme::GAP - ui.spacing().item_spacing.y);
        ui.label(theme::muted(format!("{}  ·  {}  ·  checked {}", r.headline, r.hostname, kitbag_core::timefmt::display(r.generated_unix))));
        ui.add_space(theme::S2);
        // Fix first, then Check, then OK (collapsed), then not checked (collapsed).
        let mut order: Vec<&HealthSection> = r.sections.iter().collect();
        let rank = |h: Health| match h {
            Health::Bad => 0,
            Health::Warning => 1,
            Health::Good => 2,
            Health::Unknown => 3,
        };
        order.sort_by_key(|s| rank(s.status));
        let mut goto = None;
        w::card_titled(ui, "Areas", |ui| for sec in order {
            let open = matches!(sec.status, Health::Bad | Health::Warning);
            {
                w::expandable_rich(
                    ui,
                    ("health-area", &sec.id),
                    open,
                    |ui| {
                        w::badge_slot(ui, crate::charts::health_status(sec.status), 104.0);
                        ui.label(theme::semibold(&sec.title, theme::T_BODY).color(theme::TEXT));
                        ui.label(theme::muted(w::truncate(&sec.summary, 90)))
                    },
                    &format!("{}: {}", sec.title, sec.summary),
                    |ui| section_body(ui, sec, &mut goto),
                );
                ui.add_space(theme::S1);
            }
        });
        if let Some(p) = goto {
            self.go(p);
        }
    }

    pub(crate) fn ui_sys_tasks(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                if self.run_button(ui, "Scan scheduled tasks") {
                    let all = self.tasks_all;
                    self.spawn(ctx, "Reading scheduled tasks", move |_| Msg::Tasks(kitbag_core::tasks::list(all)));
                }
                crate::widgets::checkbox(ui, &mut self.tasks_all, "Include Microsoft's own tasks (slower)");
            });
            ui.label(theme::muted("Leftover or unwanted tasks usually live outside Microsoft's folder, so those are shown by default."));
        });
        match self.tasks.clone() {
            None => empty_state(ui, ic::CALENDAR_CHECK, "Nothing scanned yet", "Scan to see what runs on a schedule, which tasks are failing and which look suspicious."),
            Some(Err(e)) => crate::ui_win::error_card(ui, &e),
            Some(Ok(list)) => {
                let bad = list.iter().filter(|t| t.problem).count();
                let sus = list.iter().filter(|t| t.suspicious).count();
                let off = list.iter().filter(|t| t.state == "Disabled").count();
                tile_row(ui, &[
                    ("TASKS", list.len().to_string(), "", theme::TEXT),
                    ("FAILING", bad.to_string(), "", if bad > 0 { theme::FIX } else { theme::OK }),
                    ("LOOK ODD", sus.to_string(), "", if sus > 0 { theme::WARN } else { theme::OK }),
                    ("DISABLED", off.to_string(), "", theme::MUTED),
                ]);
                ui.add_space(theme::S2);
                let rows: Vec<Vec<Cell>> = list
                    .iter()
                    .map(|t| {
                        let (label, color, rank) = if t.suspicious {
                            ("CHECK", theme::WARN, 0.0)
                        } else if t.problem {
                            ("FAILED", theme::FIX, 1.0)
                        } else if t.state == "Disabled" {
                            ("OFF", theme::MUTED, 3.0)
                        } else {
                            ("OK", theme::OK, 2.0)
                        };
                        vec![
                            Cell::chip(label, color).sort_by(SortKey::Num(rank)),
                            Cell::text(format!("{}{}", t.path.trim_start_matches('\\'), t.name)).strong(),
                            Cell::text(t.action.clone()),
                            Cell::text(t.triggers.clone()),
                            Cell::text(t.last_run.clone()),
                            Cell::text(t.last_result_text.clone()).color(if t.problem { theme::FIX } else { theme::MUTED }),
                            Cell::text(t.next_run.clone()),
                        ]
                    })
                    .collect();
                crate::widgets::card_titled(ui, "Tasks", |ui| {
                    self.table(ui, "taskstable", &[col("Status"), col_w("Task", 28), col_w("Runs", 34), col_w("When", 16), col("Last run"), col_w("Last result", 26), col("Next run")], &rows, true);
                });
            }
        }
    }

    pub(crate) fn ui_net_lan(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                if self.run_button(ui, "Scan my network") {
                    self.spawn(ctx, "Scanning the local network", |_| Msg::Lan(kitbag_core::lan::scan()));
                }
            });
            ui.label(theme::muted("Pings every address on your subnet (up to 254) and reads who answered. Takes 10 to 25 seconds. Only your own network is touched. Maker names are guessed from the MAC address."));
        });
        match self.lan.clone() {
            None => empty_state(ui, ic::DEVICES, "No scan yet", "Scan to list every device on this network: PCs, phones, printers, cameras, the router."),
            Some(Err(e)) => crate::ui_win::error_card(ui, &e),
            Some(Ok(r)) => {
                let gw = r.devices.iter().find(|d| d.is_gateway).map(|d| d.ip.to_string()).unwrap_or("-".into());
                tile_row(ui, &[
                    ("DEVICES FOUND", r.devices.len().to_string(), "", theme::ACCENT),
                    ("NETWORK", r.network.clone(), "", theme::TEXT),
                    ("ROUTER", gw, "", theme::TEXT),
                    ("SCAN TIME", format!("{:.0}", r.seconds), "s", theme::MUTED),
                ]);
                ui.add_space(theme::S2);
                let rows: Vec<Vec<Cell>> = r
                    .devices
                    .iter()
                    .map(|d| {
                        let (role, color, rank) = if d.is_self {
                            ("THIS PC", theme::ACCENT, 0.0)
                        } else if d.is_gateway {
                            ("ROUTER", theme::WARN, 1.0)
                        } else {
                            ("", theme::MUTED, 2.0)
                        };
                        vec![
                            Cell::num(u32::from(d.ip) as f64, d.ip.to_string()).strong(),
                            if role.is_empty() { Cell::text("") } else { Cell::chip(role, color).sort_by(SortKey::Num(rank)) },
                            Cell::text(d.hostname.clone()),
                            Cell::text(d.vendor.clone()),
                            Cell::text(d.mac.clone()).mono(),
                            d.rtt_ms.map(|m| Cell::num(m, format!("{m:.0} ms"))).unwrap_or_else(|| Cell::num(f64::MAX, "")),
                        ]
                    })
                    .collect();
                crate::widgets::card_titled(ui, "Devices", |ui| {
                    self.table(ui, "lantable", &[col("Address"), col(""), col_w("Name", 40), col_w("Maker", 28), col("MAC"), col("Reply")], &rows, true);
                });
            }
        }
    }

    pub(crate) fn ui_net_hosts(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let _ = ctx;
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                if crate::widgets::primary(ui, ic::PLAY, "Read hosts file").clicked() {
                    self.hosts = Some(kitbag_core::hosts::read());
                }
                ui.label(theme::mono(kitbag_core::hosts::hosts_path().display().to_string()).color(theme::MUTED));
            });
            ui.label(theme::muted("Read only. Kitbag never changes this file."));
        });
        match self.hosts.clone() {
            None => empty_state(ui, ic::LIST_MAGNIFYING_GLASS, "Not read yet", "The hosts file overrides DNS. Malware and old tweaks use it to redirect or block websites."),
            Some(Err(e)) => crate::ui_win::error_card(ui, &e),
            Some(Ok(h)) => {
                let sus = h.suspicious();
                tile_row(ui, &[
                    ("ENTRIES", h.entries.len().to_string(), "", theme::TEXT),
                    ("REDIRECTED", h.count(HostKind::Redirect).to_string(), "", theme::WARN),
                    ("BLOCKED", h.count(HostKind::Blocked).to_string(), "", theme::MUTED),
                    ("SUSPICIOUS", sus.len().to_string(), "", if sus.is_empty() { theme::OK } else { theme::FIX }),
                ]);
                ui.add_space(theme::S2);
                if sus.is_empty() {
                    crate::widgets::card(ui, |ui| {
                        ui.horizontal(|ui| {
                            crate::widgets::badge(ui, crate::widgets::Status::Ok);
                            ui.label("Nothing in the hosts file redirects a well-known site or security product.");
                        });
                    });
                } else {
                    let lines: Vec<String> = sus.iter().map(|e| format!("Line {}: {} → {}", e.line, e.names.join(", "), e.ip)).collect();
                    crate::widgets::issue_row(
                        ui,
                        crate::widgets::Severity::Fix,
                        "These entries send well-known sites somewhere else",
                        &format!("{}\nIf you did not set this up yourself it may be unwanted software. Edit the file as administrator to remove the lines.", lines.join("\n")),
                        None,
                    );
                    ui.add_space(theme::GAP - ui.spacing().item_spacing.y);
                }
                let rows: Vec<Vec<Cell>> = h
                    .entries
                    .iter()
                    .map(|e| {
                        let (label, color, rank) = match (e.suspicious, e.kind) {
                            (true, _) => ("CHECK", theme::FIX, 0.0),
                            (_, HostKind::Redirect) => ("REDIRECT", theme::WARN, 1.0),
                            (_, HostKind::Blocked) => ("BLOCKED", theme::MUTED, 2.0),
                            (_, HostKind::Local) => ("LOCAL", theme::OK, 3.0),
                        };
                        vec![
                            Cell::chip(label, color).sort_by(SortKey::Num(rank)),
                            Cell::text(e.ip.clone()).mono(),
                            Cell::text(e.names.join(", ")).strong(),
                            Cell::text(e.comment.clone()).color(theme::MUTED),
                            Cell::num(e.line as f64, e.line.to_string()),
                        ]
                    })
                    .collect();
                crate::widgets::card_titled(ui, "Entries", |ui| {
                    self.table(ui, "hoststable", &[col("Type"), col("Address"), col_w("Names", 60), col_w("Note", 40), col("Line")], &rows, true);
                });
            }
        }
    }
}


impl App {
    /// Ctrl+K (Cmd+K on a Mac) opens the quick launcher; Ctrl+K again or Esc closes it.
    pub(crate) fn palette_keys(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
            self.palette_open = !self.palette_open;
            self.palette_query.clear();
            self.palette_sel = 0;
        }
    }

    fn palette_results(&self) -> Vec<Page> {
        let q = self.palette_query.trim();
        let mut out: Vec<Page> = Vec::new();
        if q.is_empty() {
            let from_ids = |ids: &[String]| ids.iter().filter_map(|id| Page::from_id(id)).collect::<Vec<_>>();
            for p in from_ids(&self.settings.favourites).into_iter().chain(from_ids(&self.settings.recents)) {
                if p != Page::Home && !out.contains(&p) {
                    out.push(p);
                }
            }
            for p in [Page::HealthCheck, Page::NetDoctor, Page::SysHardware, Page::DiskSpace, Page::SysSecurity, Page::FixIt] {
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        } else {
            out = Page::all().into_iter().filter(|p| *p != Page::Home && p.matches(q)).collect();
            out.sort_by_key(|p| p.match_rank(q));
        }
        out.truncate(8);
        out
    }

    pub(crate) fn palette_window(&mut self, ctx: &egui::Context) {
        if !self.palette_open {
            return;
        }
        let results = self.palette_results();
        let (down, up, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if esc {
            self.palette_open = false;
            return;
        }
        let n = results.len().max(1);
        if down {
            self.palette_sel = (self.palette_sel + 1) % n;
        }
        if up {
            self.palette_sel = (self.palette_sel + n - 1) % n;
        }
        self.palette_sel = self.palette_sel.min(n - 1);

        let mut chosen: Option<Page> = None;
        egui::Window::new("quick_launch")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 80.0])
            .fixed_size([560.0, 0.0])
            .frame(egui::Frame::window(&ctx.style()).fill(theme::RAISED).stroke(egui::Stroke::new(1.0_f32, theme::BORDER_STRONG)).rounding(theme::R_ROW).inner_margin(theme::S3))
            .show(ctx, |ui| {
                let r = crate::widgets::search(ui, &mut self.palette_query, "Jump to a tool", "Jump to a tool");
                r.request_focus();
                if r.changed() {
                    self.palette_sel = 0;
                }
                ui.add_space(theme::S1);
                if self.palette_query.trim().is_empty() {
                    ui.label(theme::muted("Favourites and recent tools"));
                }
                ui.spacing_mut().item_spacing.y = 2.0;
                for (i, p) in results.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), theme::CONTROL_H), egui::Sense::click());
                    let selected = i == self.palette_sel;
                    let bg = if selected { theme::SELECTED } else if resp.hovered() { theme::RAISED_HOVER } else { egui::Color32::TRANSPARENT };
                    ui.painter().rect_filled(rect, theme::R_CONTROL, bg);
                    let fg = if selected { theme::LINK } else { theme::TEXT };
                    ui.painter().text(rect.left_center() + egui::vec2(theme::S3 + 9.0, 0.0), egui::Align2::CENTER_CENTER, p.icon(), theme::font(theme::T_ICON), if selected { theme::LINK } else { theme::MUTED });
                    ui.painter().text(rect.left_center() + egui::vec2(theme::S3 + 18.0 + theme::S3, 0.0), egui::Align2::LEFT_CENTER, p.title(), theme::font(theme::T_BODY), fg);
                    if let Some(c) = p.category() {
                        ui.painter().text(rect.right_center() - egui::vec2(theme::S3, 0.0), egui::Align2::RIGHT_CENTER, c.name(), theme::font(theme::T_LABEL), theme::MUTED);
                    }
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, p.title()));
                    if resp.clicked() {
                        chosen = Some(*p);
                    }
                }
                if results.is_empty() {
                    ui.label(theme::dim("No tools match."));
                }
                ui.add_space(theme::S1);
                ui.label(theme::muted("Up/Down to move, Enter to open, Esc to close"));
            });
        if enter {
            chosen = results.get(self.palette_sel).copied();
        }
        if let Some(p) = chosen {
            self.palette_open = false;
            self.nav_filter.clear();
            self.go(p);
        }
    }
}
