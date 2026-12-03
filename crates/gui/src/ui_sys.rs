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
        use crate::widgets as w;
        ensure_live_sampler(self, ctx);
        let live = self.live.lock().map(|v| v.clone()).unwrap_or_default();
        let cpu: Vec<f32> = live.iter().map(|s| s.cpu_percent).collect();
        let mem: Vec<f32> = live.iter().map(|s| s.mem_percent).collect();
        let recent = |v: &[f32]| -> (f32, f32) {
            let last: Vec<f32> = v.iter().rev().take(60).copied().collect();
            if last.is_empty() {
                return (0.0, 0.0);
            }
            (last.iter().sum::<f32>() / last.len() as f32, last.iter().copied().fold(0.0_f32, f32::max))
        };
        let (cpu_avg, cpu_peak) = recent(&cpu);
        let (mem_avg, _) = recent(&mem);
        w::pair(
            ui,
            |ui| {
                w::card_titled(ui, "Processor", |ui| {
                    w::LineGraph::new("Live, every second", &cpu, 100.0, "%", theme::ACCENT).show(ui);
                    if !cpu.is_empty() {
                        ui.label(theme::muted(format!("Average {cpu_avg:.0}%, peak {cpu_peak:.0}% over the last minute")));
                    }
                });
            },
            |ui| {
                w::card_titled(ui, "Memory", |ui| {
                    w::LineGraph::new("Live, every second", &mem, 100.0, "%", theme::MEMORY).show(ui);
                    if !mem.is_empty() {
                        ui.label(theme::muted(format!("Average {mem_avg:.0}% over the last minute")));
                    }
                });
            },
        );
        let s = self.summary.clone();
        let mut refresh = false;
        w::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::card_title("This computer"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    refresh = w::button_compact(ui, w::Kind::Secondary, egui_phosphor::regular::ARROWS_CLOCKWISE, "Refresh").clicked();
                });
            });
            w::kv_list(ui, &[
                ("Host", s.hostname.clone()),
                ("Operating system", s.os.clone()),
                ("Kernel / build", s.kernel.clone()),
                ("Uptime", human_duration(s.uptime_secs)),
                ("Processor", format!("{} ({} cores)", s.cpu_brand.trim(), s.cpu_cores)),
                ("Memory", format!("{} used of {}", human_bytes(s.ram_used_bytes), human_bytes(s.ram_total_bytes))),
            ]);
        });
        if refresh {
            self.summary = system::summary();
        }
    }

    pub(crate) fn ui_sys_procs(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::widgets as w;
        w::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if self.run_button(ui, "Top memory users") {
                    // Every process, so programs with many processes are added up correctly.
                    self.spawn(ctx, "Reading processes", |_| Msg::Procs(system::top_processes(usize::MAX)));
                }
                if ui.add_enabled_ui(!self.busy, |ui| w::btn(ui, egui_phosphor::regular::HARD_DRIVES, "Disk activity (3 s sample)")).inner.clicked() {
                    self.spawn(ctx, "Sampling disk activity", |_| {
                        Msg::IoProcs(system::top_io_processes(Duration::from_secs(3), 15))
                    });
                }
            });
            ui.label(theme::muted("Programs are grouped by name; open one to see each of its processes."));
        });

        if !self.procs.is_empty() {
            // Group by program name, largest first.
            let mut groups: std::collections::BTreeMap<String, Vec<&kitbag_core::system::ProcInfo>> = Default::default();
            for p in &self.procs {
                groups.entry(p.name.clone()).or_default().push(p);
            }
            let mut groups: Vec<(String, u64, Vec<&kitbag_core::system::ProcInfo>)> =
                groups.into_iter().map(|(n, v)| (n, v.iter().map(|p| p.memory_bytes).sum(), v)).collect();
            groups.sort_by_key(|g| std::cmp::Reverse(g.1));
            let total = self.summary.ram_total_bytes.max(1);
            let procs_count = self.procs.len();
            w::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::card_title("Memory by program"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(theme::muted(format!("{} programs, {} processes", groups.len(), procs_count)));
                    });
                });
                for (name, bytes, list) in groups.iter().take(25) {
                    let frac = *bytes as f32 / total as f32;
                    let id = format!("proc-{name}");
                    w::expandable_rich(
                        ui,
                        &id,
                        false,
                        |ui| {
                            let name_w = (ui.available_width() * 0.34).clamp(140.0, 320.0);
                            let used = ui
                                .allocate_ui_with_layout(egui::vec2(name_w, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.label(theme::semibold(w::truncate(name, 30), theme::T_BODY).color(theme::TEXT));
                                    if list.len() > 1 {
                                        ui.label(theme::muted(format!("× {}", list.len())));
                                    }
                                })
                                .response
                                .rect
                                .width();
                            ui.add_space((name_w - used).max(0.0));
                            let bar_w = (ui.available_width() - 170.0).max(60.0);
                            ui.allocate_ui_with_layout(egui::vec2(bar_w, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                w::bar(ui, frac, theme::usage_color(frac));
                            });
                            ui.label(RichText::new(format!("{}  ·  {:.1}%", human_bytes(*bytes), frac * 100.0)).color(theme::TEXT))
                        },
                        &format!("{name}: {} in {} processes", human_bytes(*bytes), list.len()),
                        |ui| {
                            let rows: Vec<Vec<Cell>> = list
                                .iter()
                                .map(|p| vec![Cell::num(p.pid as f64, p.pid.to_string()).mono(), Cell::num(p.memory_bytes as f64, human_bytes(p.memory_bytes))])
                                .collect();
                            crate::table::data_table_mem(ui, &id, &[col("Process ID"), col("Memory")], &rows, false);
                        },
                    );
                    ui.add_space(theme::S1);
                }
                if groups.len() > 25 {
                    ui.label(theme::muted(format!("Showing the 25 largest of {} programs.", groups.len())));
                }
            });
        }
        if let Some(io) = self.io_procs.clone() {
            w::card_titled(ui, "Disk activity during the sample", |ui| {
                if io.is_empty() {
                    ui.label(theme::dim("No process touched the disk during the sample."));
                    return;
                }
                let rows: Vec<Vec<Cell>> = io
                    .iter()
                    .map(|p| {
                        vec![
                            Cell::text(p.name.clone()).strong(),
                            Cell::num(p.read_bytes as f64, human_bytes(p.read_bytes)),
                            Cell::num(p.written_bytes as f64, human_bytes(p.written_bytes)),
                            Cell::num(p.pid as f64, p.pid.to_string()).color(theme::MUTED),
                        ]
                    })
                    .collect();
                self.table(ui, "iotable", &[col_w("Program", 40), col("Read"), col("Written"), col("PID")], &rows, false);
            });
        }
    }
}
