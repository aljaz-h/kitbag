//! Chart and status helpers kept for the pages; they draw with the shared widgets.

use crate::{theme, widgets};
use eframe::egui::{self, Color32};

/// An 8 pt meter. `frac` is 0..=1. (The old height argument is ignored: bars are one size.)
pub fn meter(ui: &mut egui::Ui, frac: f32, color: Color32, _height: f32) {
    widgets::bar(ui, frac, color);
}

/// Meter with a "NN%" label at the right end.
pub fn meter_with_label(ui: &mut egui::Ui, frac: f32, color: Color32, label: &str) {
    ui.horizontal(|ui| {
        let label_w = 52.0;
        let bar_w = (ui.available_width() - label_w - theme::S2).max(40.0);
        ui.allocate_ui_with_layout(egui::vec2(bar_w, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            widgets::bar(ui, frac, color);
        });
        ui.label(egui::RichText::new(label).color(color));
    });
}

/// A row of equally wide stat tiles: (label, value, unit, colour).
pub fn tile_row(ui: &mut egui::Ui, tiles: &[(&str, String, &str, Color32)]) {
    widgets::tile_row(ui, tiles);
}

/// Horizontal comparison bars: (label, value text, fraction 0..=1, colour).
pub fn compare_bars(ui: &mut egui::Ui, rows: &[(&str, String, f32, Color32)]) {
    for (label, value, frac, color) in rows {
        ui.horizontal(|ui| {
            ui.label(theme::dim(*label));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(value).color(*color));
            });
        });
        widgets::bar(ui, *frac, *color);
        ui.add_space(theme::S1);
    }
}

/// A live history line graph for a 0..=`max` value, newest sample at the right edge.
pub fn history_chart(ui: &mut egui::Ui, values: &[f32], max: f32, slots: usize, unit: &str, color: Color32, height: f32) {
    widgets::LineGraph::new("", values, max, unit, color).slots(slots, if slots >= 120 { "2 min ago" } else { "1 min ago" }).height(height.min(theme::GRAPH_H)).show(ui);
}

/// A rounded square with an icon inside, tinted with `color`.
pub fn icon_chip(ui: &mut egui::Ui, icon: &str, color: Color32, size: f32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    ui.painter().rect_filled(r, theme::R_CONTROL, widgets::bg_for(color));
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, icon, theme::font(size * 0.5), color);
}

/// A card with a title and a key/value list. Empty values are skipped. (The icons are no longer shown.)
pub fn info_card(ui: &mut egui::Ui, _id: &str, _icon: &str, title: &str, rows: &[(&str, &str, String)]) {
    widgets::card_titled(ui, title, |ui| {
        let kv: Vec<(&str, String)> = rows.iter().map(|(_, k, v)| (*k, v.clone())).collect();
        widgets::kv_list(ui, &kv);
    });
}

/// A device card: icon, title, muted subtitle and optional details under it.
pub fn device_card(ui: &mut egui::Ui, icon: &str, color: Color32, title: &str, subtitle: &str, details: &[(&str, String)]) {
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            icon_chip(ui, icon, color, 40.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(theme::semibold(title, theme::T_BODY).color(theme::TEXT));
                if !subtitle.is_empty() {
                    ui.label(theme::muted(subtitle));
                }
            });
        });
        let shown: Vec<(&str, String)> = details.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| (*k, v.clone())).collect();
        if !shown.is_empty() {
            ui.add_space(theme::S2);
            widgets::kv_list(ui, &shown);
        }
    });
}

/// What a page shows before its tool has been run.
pub fn empty_state(ui: &mut egui::Ui, _icon: &str, title: &str, text: &str) {
    widgets::empty_state(ui, title, text, None);
}

/// Green, amber, red or grey for a health status.
pub fn health_color(h: kitbag_core::healthreport::Health) -> Color32 {
    use kitbag_core::healthreport::Health;
    match h {
        Health::Good => theme::OK,
        Health::Warning => theme::WARN,
        Health::Bad => theme::FIX,
        Health::Unknown => theme::MUTED,
    }
}

pub fn health_label(h: kitbag_core::healthreport::Health) -> &'static str {
    use kitbag_core::healthreport::Health;
    match h {
        Health::Good => "OK",
        Health::Warning => "Check",
        Health::Bad => "Fix",
        Health::Unknown => "Not checked",
    }
}

pub fn health_status(h: kitbag_core::healthreport::Health) -> widgets::Status {
    use kitbag_core::healthreport::Health;
    match h {
        Health::Good => widgets::Status::Ok,
        Health::Warning => widgets::Status::Check,
        Health::Bad => widgets::Status::Fix,
        Health::Unknown => widgets::Status::NotChecked,
    }
}

/// A solid status dot.
pub fn status_dot(ui: &mut egui::Ui, color: Color32, size: f32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), size * 0.3, color);
}

/// A status pill such as OK / Check / Fix (icon plus word).
pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    widgets::status_pill(ui, text, color);
}
