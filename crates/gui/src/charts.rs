//! Shared chart pieces so every graph in Kitbag looks the same.

use crate::theme;
use eframe::egui::{self, Color32, Rect};

pub const CHART_BG: Color32 = Color32::from_rgb(0x14, 0x16, 0x18);

/// A rounded progress meter with a soft glow. `frac` is 0..=1.
pub fn meter(ui: &mut egui::Ui, frac: f32, color: Color32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
    let p = ui.painter();
    let r = height / 2.0;
    p.rect_filled(rect, r, CHART_BG);
    p.rect_stroke(rect, r, egui::Stroke::new(1.0_f32, theme::PANEL_HI));
    let frac = frac.clamp(0.0, 1.0);
    if frac > 0.0 {
        let w = (rect.width() * frac).max(height);
        let fill = Rect::from_min_size(rect.min, egui::vec2(w, height)).shrink(2.0);
        p.rect_filled(fill.expand(1.5), r, color.gamma_multiply(0.18));
        p.rect_filled(fill, r, color.gamma_multiply(0.85));
        // light top edge gives the bar a little depth
        let hi = Rect::from_min_size(fill.min + egui::vec2(r * 0.6, 1.0), egui::vec2((fill.width() - r * 1.2).max(0.0), (fill.height() * 0.35).max(1.0)));
        p.rect_filled(hi, 2.0, Color32::from_white_alpha(14));
    }
}

/// Meter with a "NN%" label at the right end.
pub fn meter_with_label(ui: &mut egui::Ui, frac: f32, color: Color32, label: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let label_w = 44.0;
        let bar_w = (ui.available_width() - label_w - 10.0).max(40.0);
        ui.allocate_ui(egui::vec2(bar_w, 14.0), |ui| meter(ui, frac, color, 14.0));
        ui.colored_label(color, label);
    });
}

/// A small card-in-a-card with a coloured edge, a caption and a big number.
pub fn stat_tile(ui: &mut egui::Ui, width: f32, label: &str, value: &str, unit: &str, color: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(width, 58.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 6.0, Color32::from_rgb(0x1b, 0x1d, 0x20));
    p.rect_stroke(r, 6.0, egui::Stroke::new(1.0_f32, theme::PANEL_HI));
    p.rect_filled(Rect::from_min_size(r.min + egui::vec2(0.0, 10.0), egui::vec2(3.0, r.height() - 20.0)), 1.5, color);
    p.text(r.min + egui::vec2(14.0, 9.0), egui::Align2::LEFT_TOP, label, egui::FontId::proportional(10.0), theme::MUTED);
    let big = p.text(r.min + egui::vec2(14.0, 24.0), egui::Align2::LEFT_TOP, value, egui::FontId::proportional(22.0), color);
    p.text(egui::pos2(big.right() + 4.0, big.bottom() - 3.0), egui::Align2::LEFT_BOTTOM, unit, egui::FontId::proportional(11.0), theme::MUTED);
}

/// A row of equally wide stat tiles: (label, value, unit, colour).
pub fn tile_row(ui: &mut egui::Ui, tiles: &[(&str, String, &str, Color32)]) {
    let gap = 8.0;
    let n = tiles.len().max(1) as f32;
    let w = ((ui.available_width() - gap * (n - 1.0)) / n).max(60.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (label, value, unit, color) in tiles {
            stat_tile(ui, w, label, value, unit, *color);
        }
    });
}

/// Horizontal comparison bars: (label, value text, fraction 0..=1, colour).
pub fn compare_bars(ui: &mut egui::Ui, rows: &[(&str, String, f32, Color32)]) {
    let label_w = 120.0;
    let value_w = 110.0;
    for (label, value, frac, color) in rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let (lr, _) = ui.allocate_exact_size(egui::vec2(label_w, 18.0), egui::Sense::hover());
            ui.painter().text(lr.left_center(), egui::Align2::LEFT_CENTER, *label, egui::FontId::proportional(13.0), theme::MUTED);
            let bar_w = (ui.available_width() - value_w - 10.0).max(40.0);
            ui.allocate_ui(egui::vec2(bar_w, 18.0), |ui| meter(ui, *frac, *color, 16.0));
            let (vr, _) = ui.allocate_exact_size(egui::vec2(value_w, 18.0), egui::Sense::hover());
            ui.painter().text(vr.right_center(), egui::Align2::RIGHT_CENTER, value, egui::FontId::proportional(14.0), *color);
        });
        ui.add_space(2.0);
    }
}
