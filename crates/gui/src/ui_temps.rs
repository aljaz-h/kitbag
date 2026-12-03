//! Temperatures page: live CPU, graphics, drive and board sensors.

use crate::charts::{empty_state, history_chart, meter_with_label, tile_row};
use crate::{theme, App};
use eframe::egui::{self, Color32, RichText};
use egui_phosphor::regular as ic;
use kitbag_core::temps::{self, Heat, Kind, TempReport};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const KINDS: [Kind; 5] = [Kind::Cpu, Kind::Gpu, Kind::Disk, Kind::Board, Kind::Other];
const KEEP: usize = 120;

#[derive(Default)]
pub struct TempState {
    pub report: Option<TempReport>,
    /// Hottest reading of each kind, one value per refresh.
    pub history: HashMap<&'static str, Vec<f32>>,
}

pub type SharedTemps = Arc<Mutex<TempState>>;

fn heat_color(h: Heat) -> Color32 {
    match h {
        Heat::Cool => theme::OK,
        Heat::Warm => theme::WARN,
        Heat::Hot => theme::FIX,
    }
}

fn kind_icon(k: Kind) -> &'static str {
    match k {
        Kind::Cpu => ic::CPU,
        Kind::Gpu => ic::GRAPHICS_CARD,
        Kind::Disk => ic::HARD_DRIVES,
        Kind::Board => ic::CIRCUITRY,
        Kind::Other => ic::THERMOMETER,
    }
}

impl App {
    /// Start the sampling thread if it is not running. It stops by itself a few
    /// seconds after the page stops being drawn.
    fn ensure_temp_sampler(&self, ctx: &egui::Context) {
        self.temps_seen.store(kitbag_core::timefmt::now_unix(), Ordering::Relaxed);
        if self.temps_running.swap(true, Ordering::Relaxed) {
            return;
        }
        let (state, seen, running, ctx) = (self.temps.clone(), self.temps_seen.clone(), self.temps_running.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("temperature sampler".into()).spawn(move || {
            while kitbag_core::timefmt::now_unix().saturating_sub(seen.load(Ordering::Relaxed)) < 10 {
                let report = kitbag_core::crash::guard(temps::read).unwrap_or_else(|e| TempReport {
                    readings: vec![],
                    notes: vec![format!("Reading sensors failed: {e}")],
                });
                if let Ok(mut st) = state.lock() {
                    for k in KINDS {
                        let hottest = report.of(k).iter().map(|r| r.celsius).fold(f32::MIN, f32::max);
                        if hottest > f32::MIN {
                            let h = st.history.entry(k.label()).or_default();
                            h.push(hottest);
                            if h.len() > KEEP {
                                h.remove(0);
                            }
                        }
                    }
                    st.report = Some(report);
                }
                ctx.request_repaint();
                std::thread::sleep(Duration::from_secs(4));
            }
            running.store(false, Ordering::Relaxed);
        });
    }

    pub(crate) fn temps_text(&self) -> Option<String> {
        let st = self.temps.lock().ok()?;
        st.report.as_ref().map(|r| r.to_text())
    }

    pub(crate) fn ui_sys_temps(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.ensure_temp_sampler(ctx);
        let (report, history) = match self.temps.lock() {
            Ok(st) => (st.report.clone(), st.history.clone()),
            Err(_) => (None, HashMap::new()),
        };
        let Some(report) = report else {
            crate::widgets::card(ui, |ui| {
                ui.label(theme::muted("Reading sensors..."));
            });
            ctx.request_repaint_after(Duration::from_millis(500));
            return;
        };
        ctx.request_repaint_after(Duration::from_secs(2));

        if report.readings.is_empty() {
            empty_state(ui, ic::THERMOMETER, "No temperature sensors found", "This computer does not expose any sensors Kitbag can read. See the notes below.");
        } else {
            let tiles: Vec<(&str, String, &str, Color32)> = [Kind::Cpu, Kind::Gpu, Kind::Disk]
                .iter()
                .map(|k| {
                    let label = match k {
                        Kind::Cpu => "PROCESSOR",
                        Kind::Gpu => "GRAPHICS",
                        _ => "HOTTEST DRIVE",
                    };
                    match report.of(*k).into_iter().max_by(|a, b| a.celsius.total_cmp(&b.celsius)) {
                        Some(r) => (label, format!("{:.0}", r.celsius), "\u{b0}C", heat_color(temps::heat(r))),
                        None => (label, "n/a".to_string(), "", theme::MUTED),
                    }
                })
                .collect();
            tile_row(ui, &tiles);
            ui.add_space(8.0);
        }

        for k in KINDS {
            let rows = report.of(k);
            if rows.is_empty() {
                continue;
            }
            crate::widgets::section(ui, k.label());
            crate::widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(kind_icon(k)).size(18.0).color(theme::ACCENT));
                    ui.label(theme::muted(format!("{} sensor{}", rows.len(), if rows.len() == 1 { "" } else { "s" })));
                });
                ui.add_space(6.0);
                for r in &rows {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&r.name).family(crate::theme::semibold_family()));
                        ui.label(theme::muted(format!("via {}", r.source)));
                    });
                    let label = match r.limit {
                        Some(l) => format!("{:.0}\u{b0}C  (limit {:.0}\u{b0}C)", r.celsius, l),
                        None => format!("{:.0}\u{b0}C", r.celsius),
                    };
                    meter_with_label(ui, (r.celsius / 110.0).clamp(0.0, 1.0), heat_color(temps::heat(r)), &label);
                    ui.add_space(4.0);
                }
                if let Some(h) = history.get(k.label()) {
                    if h.len() > 1 {
                        ui.add_space(6.0);
                        ui.label(theme::muted("Hottest sensor over time"));
                        history_chart(ui, h, 110.0, KEEP, "\u{b0}C", theme::ACCENT, 120.0);
                    }
                }
            });
        }

        for n in &report.notes {
            crate::widgets::card(ui, |ui| {
                ui.label(theme::muted(format!("{}  {n}", ic::INFO)));
            });
        }
    }
}
