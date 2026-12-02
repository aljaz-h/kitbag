use crate::{theme, App, Msg};
use eframe::egui::{self, RichText};
use kitbag_core::system::{self, human_bytes, human_duration};
use std::time::Duration;

impl App {
    pub(crate) fn ui_sys_overview(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, |ui| {
            let s = &self.summary;
            egui::Grid::new("sys").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                let rows = [
                    ("Host", s.hostname.clone()),
                    ("OS", s.os.clone()),
                    ("Kernel / build", s.kernel.clone()),
                    ("Uptime", human_duration(s.uptime_secs)),
                    ("CPU", format!("{} ({} cores)", s.cpu_brand, s.cpu_cores)),
                    ("Memory", format!("{} used of {}", human_bytes(s.ram_used_bytes), human_bytes(s.ram_total_bytes))),
                ];
                for (k, v) in rows {
                    ui.label(theme::muted(k));
                    ui.label(v);
                    ui.end_row();
                }
            });
        });
        if ui.button(format!("{}  Refresh", egui_phosphor::regular::ARROWS_CLOCKWISE)).clicked() {
            self.summary = system::summary();
        }
    }

    pub(crate) fn ui_sys_procs(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            if self.run_button(ui, "Top memory users") {
                self.spawn(ctx, "Reading processes", |_| Msg::Procs(system::top_processes(20)));
            }
            if self.run_button(ui, "Disk activity (3 s sample)") {
                self.spawn(ctx, "Sampling disk activity", |_| {
                    Msg::IoProcs(system::top_io_processes(Duration::from_secs(3), 15))
                });
            }
        });

        if !self.procs.is_empty() {
            theme::section(ui, "Memory");
            theme::card(ui, |ui| {
                egui::Grid::new("procs").striped(true).num_columns(3).spacing([24.0, 4.0]).show(ui, |ui| {
                    for p in &self.procs {
                        ui.label(theme::muted(p.pid.to_string()));
                        ui.label(RichText::new(human_bytes(p.memory_bytes)).monospace());
                        ui.label(&p.name);
                        ui.end_row();
                    }
                });
            });
        }
        if let Some(io) = &self.io_procs {
            theme::section(ui, "Disk activity during the sample");
            theme::card(ui, |ui| {
                if io.is_empty() {
                    ui.label(theme::muted("No process touched the disk during the sample."));
                }
                egui::Grid::new("io").striped(true).num_columns(4).spacing([24.0, 4.0]).show(ui, |ui| {
                    for p in io {
                        ui.label(theme::muted(p.pid.to_string()));
                        ui.label(RichText::new(format!("read {}", human_bytes(p.read_bytes))).monospace());
                        ui.label(RichText::new(format!("wrote {}", human_bytes(p.written_bytes))).monospace());
                        ui.label(&p.name);
                        ui.end_row();
                    }
                });
            });
        }
    }
}
