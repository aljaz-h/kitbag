//! Component gallery: every widget in every state, for checking the design.
//! Shown in debug builds only. Values here are sample data, labelled as such.

use crate::table::{col, Cell, SortKey, TableState};
use crate::theme::{self, *};
use crate::widgets::{self as w, Kind, Status, Step, Tip};
use crate::App;
use eframe::egui::{self, RichText};
use egui_phosphor::regular as ic;

#[derive(Clone)]
struct Gallery {
    search: String,
    drop: usize,
    check_a: bool,
    check_b: bool,
    radio: u8,
    switch: bool,
    tab: usize,
    chips: [bool; 3],
    notes: String,
    subnet: String,
    length: f64,
    path: String,
    count: String,
    date: String,
    table: TableState,
    page: usize,
    confirm: bool,
    toast_t: f64,
    output_msg: String,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            search: String::new(),
            drop: 1,
            check_a: true,
            check_b: false,
            radio: 0,
            switch: true,
            tab: 0,
            chips: [false, true, false],
            notes: String::new(),
            subnet: "192.168.1.300".into(),
            length: 20.0,
            path: "C:\\Reports".into(),
            count: "4".into(),
            date: "26/11/2026".into(),
            table: TableState::default(),
            page: 0,
            confirm: false,
            toast_t: 0.0,
            output_msg: String::new(),
        }
    }
}

type Section = Box<dyn FnMut(&mut egui::Ui, &mut Gallery)>;

/// Deterministic sample series for the graphs.
fn sample(n: usize, base: f32, amp: f32, seed: f32) -> Vec<f32> {
    (0..n).map(|i| (base + amp * ((i as f32 * 0.37 + seed).sin() * 0.6 + (i as f32 * 0.11 + seed * 2.0).cos() * 0.4)).clamp(0.0, 100.0)).collect()
}

impl App {
    pub(crate) fn ui_gallery(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let id = egui::Id::new("component-gallery");
        let mut g: Gallery = ui.data_mut(|d| d.get_temp_mut_or_default::<Gallery>(id).clone());

        w::card_titled(ui, "Colours", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(S3, S3);
                for (name, c) in [
                    ("Page", PAGE),
                    ("Sidebar", SIDEBAR),
                    ("Card", CARD),
                    ("Raised", RAISED),
                    ("Border", BORDER),
                    ("Text", TEXT),
                    ("Muted", MUTED),
                    ("Accent", ACCENT),
                    ("Link", LINK),
                    ("Selected", SELECTED),
                    ("OK", OK),
                    ("Check", WARN),
                    ("Fix", FIX),
                    ("Danger", DANGER),
                    ("Memory", MEMORY),
                ] {
                    // Fixed-size tiles so the row wraps.
                    let (r, _) = ui.allocate_exact_size(egui::vec2(72.0, 76.0), egui::Sense::hover());
                    let sw = egui::Rect::from_min_size(r.min, egui::vec2(72.0, 40.0));
                    ui.painter().rect(sw, R_CONTROL, c, egui::Stroke::new(1.0_f32, BORDER_STRONG));
                    ui.painter().text(egui::pos2(r.left(), sw.bottom() + 4.0), egui::Align2::LEFT_TOP, name, theme::font(T_LABEL), TEXT);
                    ui.painter().text(egui::pos2(r.left(), sw.bottom() + 19.0), egui::Align2::LEFT_TOP, format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()), theme::font(T_LABEL), MUTED);
                }
            });
        });

        let mut sections: Vec<(&str, Section)> = Vec::new();
        sections.push(("Text", Box::new(|ui, _| {
            ui.label(theme::semibold("Page title · 22 semibold", T_TITLE).color(TEXT));
            ui.label(theme::card_title("Card title · 16 semibold"));
            ui.label("Body text and controls · 14 regular");
            ui.label(theme::muted("Helper text and labels · 12 muted"));
            ui.label(theme::mono("C:\\Program Files · 13 mono"));
            ui.horizontal(|ui| {
                ui.label(theme::semibold("42", T_STAT).color(ACCENT));
                ui.label(theme::muted("stat number · 28 semibold"));
            });
        })));
        sections.push(("Buttons and badges", Box::new(|ui, _| {
            ui.horizontal_wrapped(|ui| {
                w::primary(ui, "", "Fix updates");
                w::btn(ui, "", "Check again");
                w::ghost(ui, "", "Full details");
                w::danger(ui, "", "Remove entry");
                w::button(ui, Kind::Warn, "", "Restart as admin");
                w::small_btn(ui, ic::COPY, "Compact");
            });
            ui.add_enabled_ui(false, |ui| w::primary(ui, "", "Running..."));
            w::pill_row(ui, |ui| {
                for s in [Status::Ok, Status::Check, Status::Fix, Status::Missing, Status::NotChecked] {
                    w::badge(ui, s);
                }
            });
            ui.horizontal(|ui| {
                w::fav_button(ui, false);
                w::fav_button(ui, true);
                ui.label(theme::muted("Favourite off / on"));
            });
        })));
        sections.push(("Search and dropdown", Box::new(|ui, g| {
            w::field_label(ui, "Search");
            w::search(ui, &mut g.search, "Search tools", "Search tools");
            w::field_label(ui, "Dropdown");
            w::dropdown(ui, "gal-drop", &mut g.drop, &["Last 24 hours", "Last 7 days", "Last 30 days"], ui.available_width());
        })));
        sections.push(("Checks and switch", Box::new(|ui, g| {
            ui.spacing_mut().item_spacing.y = 0.0;
            w::checkbox(ui, &mut g.check_a, "Include drive details");
            w::checkbox(ui, &mut g.check_b, "Include network scan");
            ui.add_enabled_ui(false, |ui| w::checkbox(ui, &mut true.clone(), "Disabled option"));
            w::radio_value(ui, &mut g.radio, 0, "Save as text");
            w::radio_value(ui, &mut g.radio, 1, "Save as web page");
            w::switch(ui, &mut g.switch, "Auto refresh");
        })));
        sections.push(("Progress bars", Box::new(|ui, _| {
            w::usage(ui, "Memory", 0.40, "40%");
            w::usage(ui, "Drive F: used", 0.86, "86%");
            w::usage(ui, "Example: nearly full", 0.96, "96%");
            ui.label(theme::muted("Accent below 80%, amber from 80%, red from 95%."));
        })));
        sections.push(("Processor graph", Box::new(|ui, _| {
            let v = sample(60, 12.0, 8.0, 1.0);
            w::LineGraph::new("Processor · sample data", &v, 100.0, "%", ACCENT).show(ui);
        })));
        sections.push(("Memory graph", Box::new(|ui, _| {
            let v = sample(60, 40.0, 2.0, 3.0);
            w::LineGraph::new("Memory · sample data", &v, 100.0, "%", MEMORY).show(ui);
        })));
        sections.push(("Graph before data", Box::new(|ui, _| {
            w::LineGraph::new("Processor", &[3.0], 100.0, "%", ACCENT).show(ui);
        })));
        sections.push(("Tabs and chips", Box::new(|ui, g| {
            w::tabs(ui, &mut g.tab, &["Overview", "Details", "History"]);
            ui.label(theme::muted(format!("Showing: {}", ["Overview", "Details", "History"][g.tab])));
            ui.label(theme::muted("Filter chips"));
            ui.horizontal_wrapped(|ui| {
                for (i, l) in ["OK", "Missing", "All users"].iter().enumerate() {
                    if w::filter_chip(ui, g.chips[i], l).clicked() {
                        g.chips[i] = !g.chips[i];
                    }
                }
            });
        })));
        sections.push(("Notes, validation, slider", Box::new(|ui, g| {
            w::field_label(ui, "Notes for this PC");
            w::notes(ui, &mut g.notes, "Replaced the SSD on Tuesday", 2, "Notes for this PC");
            w::field_label(ui, "Subnet address (error state)");
            let r = w::input(ui, &mut g.subnet, "192.168.1.0", "Subnet address");
            let bad = g.subnet.split('.').any(|p| p.parse::<u32>().map_or(true, |n| n > 255)) || g.subnet.split('.').count() != 4;
            if bad {
                w::field_error(ui, &r, "Each part must be 0 to 255.");
            }
            w::slider(ui, "Password length", &mut g.length, 8.0..=64.0, 1.0, "");
        })));
        sections.push(("Path, number, date", Box::new(|ui, g| {
            w::field_label(ui, "Save report to");
            w::path_input(ui, &mut g.path, "Save report to");
            w::field_label(ui, "Ping count");
            w::number_input(ui, &mut g.count, "Ping count", ui.available_width());
            w::field_label(ui, "From date");
            let r = w::date_input(ui, &mut g.date, "From date", ui.available_width());
            if let Err(e) = r {
                ui.label(RichText::new(e).color(DANGER).size(T_LABEL));
            }
        })));
        sections.push(("Key and value list", Box::new(|ui, _| {
            w::kv_list(ui, &[("Host", "SAMPLE-PC".into()), ("OS", "Windows 11 Pro".into()), ("Build", "22631".into()), ("Memory", "31.8 GB".into())]);
        })));
        sections.push(("Donut and bar chart", Box::new(|ui, _| {
            ui.label(theme::muted("Sample data"));
            ui.horizontal(|ui| {
                w::donut(ui, 0.74, "74%", "Disk used", 96.0, ACCENT);
                ui.vertical(|ui| {
                    let bars: Vec<(String, f32)> = ["M", "T", "W", "T", "F", "S", "S"].iter().zip([3.0, 5.0, 2.0, 7.0, 4.0, 2.0, 5.0]).map(|(l, v)| (l.to_string(), v)).collect();
                    w::bar_chart(ui, &bars, " errors", ACCENT, 76.0);
                });
            });
        })));
        sections.push(("Expandable row", Box::new(|ui, _| {
            w::expandable(ui, "gal-exp", "12 services are not running", true, |ui| {
                for s in ["Sample Update Service", "Example Updater Service", "Demo Storage Service"] {
                    ui.label(s);
                }
            });
        })));
        sections.push(("Fix steps", Box::new(|ui, _| {
            w::fix_steps(ui, &[("Stop update services", Step::Done), ("Clear update cache", Step::Running), ("Restart services", Step::Waiting), ("Re-register components", Step::Failed)]);
        })));
        sections.push(("Confirm dialog", Box::new(|ui, g| {
            egui::Frame::none().fill(RAISED).stroke(egui::Stroke::new(1.0_f32, BORDER_STRONG)).rounding(R_ROW).inner_margin(S4).show(ui, |ui| {
                ui.label(theme::card_title("Remove EXAMPLE start-up entry?"));
                ui.label("The program is already gone.");
                ui.label(theme::dim("A backup of the entry is saved first."));
                ui.horizontal(|ui| {
                    w::btn(ui, "", "Cancel");
                    w::danger(ui, "", "Remove entry");
                });
            });
            if w::btn(ui, "", "Open the real dialog").clicked() {
                g.confirm = true;
            }
        })));
        sections.push(("Toasts and tooltip", Box::new(|ui, g| {
            w::toast_row(ui, true, "Report saved");
            w::toast_row(ui, false, "Couldn't save. Choose another folder.");
            w::btn(ui, "", "Hover for a tooltip").tip("Tooltip: full command path");
            if w::btn(ui, "", "Show a toast").clicked() {
                g.toast_t = ui.input(|i| i.time);
            }
        })));
        sections.push(("Context menu", Box::new(|ui, _| {
            egui::Frame::none().fill(RAISED).stroke(egui::Stroke::new(1.0_f32, BORDER_STRONG)).rounding(R_ROW).inner_margin(S1).show(ui, |ui| {
                w::menu_item(ui, "Copy row", "Ctrl+C", false);
                w::menu_item(ui, "Open file location", "", false);
                w::menu_item(ui, "Search online", "", false);
                w::menu_item(ui, "End process", "Del", true);
            });
            ui.label(theme::muted("Right-click any table row for the real menu."));
        })));
        sections.push(("Loading", Box::new(|ui, _| {
            w::loading(ui, "Checking drives...");
            w::skeleton(ui, 3);
        })));
        sections.push(("Empty state", Box::new(|ui, _| {
            w::empty_state(ui, "No snapshots yet", "Take one to compare this PC later.", Some("Take snapshot"));
        })));
        sections.push(("Sidebar rows", Box::new(|ui, _| {
            ui.spacing_mut().item_spacing.y = 2.0;
            w::sidebar_row(ui, false, ic::HOUSE, "Home", 0.0);
            w::sidebar_group(ui, true, ic::GLOBE, "Network", MUTED);
            w::sidebar_row(ui, true, "", "Ping graph", S6 + S1);
            w::sidebar_row(ui, false, "", "DNS lookup", S6 + S1);
        })));
        sections.push(("Stat tiles", Box::new(|ui, _| {
            w::tile_row(ui, &[("All good", "2".into(), "areas", OK), ("Check", "4".into(), "areas", WARN), ("Fix", "1".into(), "area", FIX), ("Not checked", "0".into(), "areas", MUTED)]);
        })));

        // Wide items first need the full width; the rest flow in the grid.
        let n = sections.len();
        w::grid(ui, n, |ui, i| {
            let (title, f) = &mut sections[i];
            w::card_titled(ui, title, |ui| f(ui, &mut g));
        });

        w::card_titled(ui, "Page header and breadcrumb", |ui| {
            w::page_header_with(ui, "System / Startup programs", "Startup programs", "Programs that launch when Windows starts.", Some(false), |ui| {
                w::primary(ui, "", "List programs");
            });
        });
        w::card_titled(ui, "Issue rows", |ui| {
            w::issue_row(ui, w::Severity::Fix, "Windows is 386 days behind on updates", "This PC is likely missing security fixes. (sample)", Some("Fix updates"));
            w::issue_row(ui, w::Severity::Check, "Disk encryption is off", "BitLocker is not protecting any drive. (sample)", Some("Review"));
        });
        w::card_titled(ui, "Table", |ui| {
            let rows = vec![
                vec![Cell::chip("Missing", WARN).sort_by(SortKey::Num(0.0)), Cell::text("electron.app.Example"), Cell::text("This user"), Cell::text("Example.exe").mono(), Cell::num(12.5, "12.5 MB")],
                vec![Cell::chip("Missing", WARN).sort_by(SortKey::Num(0.0)), Cell::text("SampleTool"), Cell::text("This user"), Cell::text("C:\\Program Files\\Sample Vendor\\Sample Tool\\bin\\sampletool-launcher.exe --background --minimized").mono(), Cell::num(3.0, "3.0 MB")],
                vec![Cell::chip("OK", OK).sort_by(SortKey::Num(1.0)), Cell::text("AppControl"), Cell::text("All users"), Cell::text("AppControl.exe").mono(), Cell::num(240.0, "240 MB")],
                vec![Cell::chip("OK", OK).sort_by(SortKey::Num(1.0)), Cell::text("Demo.CAM"), Cell::text("This user"), Cell::text("Demo CAM.exe").mono(), Cell::num(88.0, "88 MB")],
            ];
            crate::table::data_table(ui, "gal-table", &mut g.table, &[col("Status"), col("Name"), col("Applies to"), crate::table::col_w("Program", 40), col("Size")], &rows, true);
        });
        w::card_titled(ui, "Command output and sharing", |ui| {
            let out = "> ipconfig /flushdns\nWindows IP Configuration\nSuccessfully flushed the DNS Resolver Cache.";
            match w::command_output(ui, "gal-out", out, 160.0) {
                w::OutputAction::Copied => g.output_msg = "Copied.".into(),
                w::OutputAction::SaveText => g.output_msg = "Would save as text (gallery only).".into(),
                w::OutputAction::SaveHtml => g.output_msg = "Would save as a web page (gallery only).".into(),
                w::OutputAction::None => {}
            }
            if !g.output_msg.is_empty() {
                ui.label(theme::muted(&g.output_msg));
            }
        });
        w::card_titled(ui, "Admin banner, pagination, status bar", |ui| {
            w::admin_banner(ui, "Some checks need administrator rights.");
            w::pagination(ui, &mut g.page, 5);
            w::divider(ui);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, OK);
                ui.label(theme::muted("Ready"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(theme::muted(format!("v{}", env!("CARGO_PKG_VERSION")))));
            });
        });

        if g.confirm {
            match w::confirm_dialog(ctx, "gal-confirm", "Remove EXAMPLE start-up entry?", "The program is already gone. (Gallery: nothing is removed.)", "A backup of the entry is saved first.", "Remove entry") {
                w::Confirm::Waiting => {}
                _ => g.confirm = false,
            }
        }
        if g.toast_t > 0.0 {
            let now = ui.input(|i| i.time);
            if now - g.toast_t < 4.0 {
                self.toasts.push(w::Toast { ok: true, text: "Report saved (sample)".into(), until: g.toast_t + 4.0 });
                g.toast_t = 0.0;
            }
        }
        ui.data_mut(|d| d.insert_temp(id, g));
    }
}
