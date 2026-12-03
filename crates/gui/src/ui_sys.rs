use crate::table::{col, col_w, Cell};
use crate::{theme, App, Msg};
use eframe::egui::{self, RichText};
use kitbag_core::system::{self, human_bytes, human_duration};
use std::time::Duration;

/// Start the 1-per-second sampler if it is not running. It stops by itself a few
/// seconds after this page stops being drawn.
pub(crate) fn ensure_live_sampler(app: &App, ctx: &egui::Context) {
    use std::sync::atomic::Ordering;
    let now = kitbag_core::timefmt::now_unix();
    app.live_seen.store(now, Ordering::Relaxed);
    if app.live_running.swap(true, Ordering::Relaxed) {
        return;
    }
    let (samples, seen, running, ctx) = (app.live.clone(), app.live_seen.clone(), app.live_running.clone(), ctx.clone());
    std::thread::spawn(move || {
        let mut sampler = system::LiveSampler::new();
        std::thread::sleep(Duration::from_millis(400));
        while kitbag_core::timefmt::now_unix().saturating_sub(seen.load(Ordering::Relaxed)) < 4 {
            let s = sampler.sample();
            if let Ok(mut v) = samples.lock() {
                v.push(s);
                if v.len() > 600 {
                    v.remove(0);
                }
            }
            ctx.request_repaint();
            std::thread::sleep(Duration::from_millis(1000));
        }
        running.store(false, Ordering::Relaxed);
    });
}

impl App {
    pub(crate) fn ui_sys_overview(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ensure_live_sampler(self, ctx);
        let live = self.live.lock().map(|v| v.clone()).unwrap_or_default();
        if let Some(last) = live.last() {
            let col = |v: f32| if v < 70.0 { theme::OK } else if v < 90.0 { theme::WARN } else { theme::FIX };
            let avg_cpu = live.iter().rev().take(60).map(|s| s.cpu_percent).sum::<f32>() / live.iter().rev().take(60).count() as f32;
            let peak_cpu = live.iter().rev().take(60).map(|s| s.cpu_percent).fold(0.0_f32, f32::max);
            crate::widgets::card(ui, |ui| {
                ui.label(RichText::new("Live load").strong());
                ui.add_space(6.0);
                crate::charts::tile_row(ui, &[
                    ("PROCESSOR NOW", format!("{:.0}", last.cpu_percent), "%", col(last.cpu_percent)),
                    ("AVG, LAST MIN", format!("{avg_cpu:.0}"), "%", col(avg_cpu)),
                    ("PEAK, LAST MIN", format!("{peak_cpu:.0}"), "%", col(peak_cpu)),
                    ("MEMORY IN USE", format!("{:.0}", last.mem_percent), "%", col(last.mem_percent)),
                ]);
                ui.add_space(10.0);
                ui.label(theme::muted("Processor"));
                let cpu: Vec<f32> = live.iter().map(|s| s.cpu_percent).collect();
                crate::charts::history_chart(ui, &cpu, 100.0, 60, "%", theme::ACCENT, 150.0);
                ui.add_space(8.0);
                ui.label(theme::muted("Memory"));
                let mem: Vec<f32> = live.iter().map(|s| s.mem_percent).collect();
                crate::charts::history_chart(ui, &mem, 100.0, 60, "%", theme::WARN, 110.0);
            });
        } else {
            crate::widgets::card(ui, |ui| {
                ui.label(theme::muted("Measuring processor and memory load..."));
            });
        }
        let s = &self.summary;
        crate::charts::info_card(ui, "sys", egui_phosphor::regular::DESKTOP, "This computer", &[
            (egui_phosphor::regular::DESKTOP_TOWER, "Host", s.hostname.clone()),
            (egui_phosphor::regular::APP_WINDOW, "OS", s.os.clone()),
            (egui_phosphor::regular::TERMINAL_WINDOW, "Kernel / build", s.kernel.clone()),
            (egui_phosphor::regular::CLOCK, "Uptime", human_duration(s.uptime_secs)),
            (egui_phosphor::regular::CPU, "CPU", format!("{} ({} cores)", s.cpu_brand, s.cpu_cores)),
            (egui_phosphor::regular::MEMORY, "Memory", format!("{} used of {}", human_bytes(s.ram_used_bytes), human_bytes(s.ram_total_bytes))),
        ]);
        if crate::widgets::btn(ui, egui_phosphor::regular::ARROWS_CLOCKWISE, "Refresh").clicked() {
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
            crate::widgets::section(ui, "Memory");
            let rows: Vec<Vec<Cell>> = self
                .procs
                .iter()
                .map(|p| vec![Cell::text(p.name.clone()).strong(), Cell::num(p.memory_bytes as f64, human_bytes(p.memory_bytes)).mono(), Cell::num(p.pid as f64, p.pid.to_string()).color(theme::MUTED)])
                .collect();
            crate::widgets::card(ui, |ui| {
                self.table(ui, "procstable", &[col_w("Program", 40), col("Memory"), col("PID")], &rows, true);
            });
        }
        if let Some(io) = self.io_procs.clone() {
            crate::widgets::section(ui, "Disk activity during the sample");
            crate::widgets::card(ui, |ui| {
                if io.is_empty() {
                    ui.label(theme::muted("No process touched the disk during the sample."));
                    return;
                }
                let rows: Vec<Vec<Cell>> = io
                    .iter()
                    .map(|p| {
                        vec![
                            Cell::text(p.name.clone()).strong(),
                            Cell::num(p.read_bytes as f64, human_bytes(p.read_bytes)).mono(),
                            Cell::num(p.written_bytes as f64, human_bytes(p.written_bytes)).mono(),
                            Cell::num(p.pid as f64, p.pid.to_string()).color(theme::MUTED),
                        ]
                    })
                    .collect();
                self.table(ui, "iotable", &[col_w("Program", 40), col("Read"), col("Written"), col("PID")], &rows, false);
            });
        }
    }
}
