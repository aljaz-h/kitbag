use crate::pages::Page;
use crate::{theme, App};
use eframe::egui::{self, RichText};
use kitbag_core::disk::Level;
use kitbag_core::system::{human_bytes, human_duration};

const TILE_HEIGHT: f32 = 92.0;

impl App {
    pub(crate) fn ui_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // ---- machine at a glance ----
        let s = self.summary.clone();
        let mem_frac = if s.ram_total_bytes > 0 { s.ram_used_bytes as f32 / s.ram_total_bytes as f32 } else { 0.0 };
        ui.columns(4, |cols| {
            tile(&mut cols[0], &format!("{}  Computer", egui_phosphor::regular::MONITOR), &s.hostname, &s.os);
            tile(&mut cols[1], &format!("{}  Uptime", egui_phosphor::regular::CLOCK), &human_duration(s.uptime_secs), "since last restart");
            tile(&mut cols[2], &format!("{}  Processor", egui_phosphor::regular::CPU), &format!("{} cores", s.cpu_cores), &s.cpu_brand);
            theme::card(&mut cols[3], |ui| {
                ui.set_min_height(TILE_HEIGHT);
                ui.label(theme::muted(format!("{}  Memory", egui_phosphor::regular::MEMORY)));
                ui.label(RichText::new(format!("{:.0}% used", mem_frac * 100.0)).size(18.0).strong());
                crate::charts::meter(ui, mem_frac, bar_color(mem_frac), 10.0);
                ui.label(theme::muted(format!("{} of {}", human_bytes(s.ram_used_bytes), human_bytes(s.ram_total_bytes))));
            });
        });

        // ---- needs attention ----
        let low: Vec<_> = self.volumes.iter().filter(|v| v.level != Level::Ok).cloned().collect();
        theme::section(ui, "Needs attention");
        if low.is_empty() {
            theme::card(ui, |ui| {
                ui.label(theme::ok_text("All volumes have healthy free space."));
            });
        } else {
            for v in low {
                theme::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        let col = theme::level_color(v.level);
                        ui.label(RichText::new("LOW SPACE").small().strong().color(col));
                        ui.label(format!(
                            "{} has only {} free ({:.0}%)",
                            v.mount,
                            human_bytes(v.free_bytes),
                            v.percent_free
                        ));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled(!self.busy, egui::Button::new("Find what's using it")).clicked() {
                                self.disk_path = v.mount.clone();
                                self.go(Page::DiskSpace);
                                self.start_tree(ctx);
                            }
                        });
                    });
                });
            }
        }

        // ---- volumes ----
        theme::section(ui, "Volumes");
        for v in self.volumes.clone() {
            theme::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&v.mount).strong());
                    ui.label(theme::muted(format!(
                        "{} {}{}",
                        v.fs,
                        v.kind,
                        if v.removable { " removable" } else { "" }
                    )));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(format!("{} free of {}", human_bytes(v.free_bytes), human_bytes(v.total_bytes)));
                    });
                });
                let used = 1.0 - v.percent_free / 100.0;
                crate::charts::meter_with_label(ui, used, theme::level_color(v.level), &format!("{:.0}%", used * 100.0));
            });
        }

        // ---- quick actions ----
        theme::section(ui, "Quick actions");
        ui.horizontal_wrapped(|ui| {
            if self.run_button(ui, "Run network doctor") {
                self.go(Page::NetDoctor);
                self.start_doctor(ctx);
            }
            if self.run_button(ui, "Analyze disk space") {
                self.go(Page::DiskSpace);
                self.start_tree(ctx);
            }
            if self.run_button(ui, "Scan for cleanup") {
                self.go(Page::DiskCleanup);
                self.start_measure_cleanup(ctx);
            }
            if self.run_button(ui, "Generate ticket report") {
                self.go(Page::Report);
                self.start_report(ctx);
            }
        });
        ui.add_space(6.0);
        ui.label(theme::muted("Tip: drop any file onto the window to hash it."));
    }
}

fn tile(ui: &mut egui::Ui, label: &str, value: &str, sub: &str) {
    theme::card(ui, |ui| {
        ui.set_min_height(TILE_HEIGHT);
        ui.label(theme::muted(label));
        ui.label(RichText::new(value).size(18.0).strong());
        ui.label(theme::muted(sub));
    });
}

fn bar_color(frac: f32) -> egui::Color32 {
    if frac > 0.9 {
        theme::BAD
    } else if frac > 0.75 {
        theme::WARN
    } else {
        theme::ACCENT
    }
}
