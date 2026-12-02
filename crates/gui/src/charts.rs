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

/// A live history line chart for a 0..=`max` value, newest sample at the right edge.
/// `slots` is the window length (samples); `unit` is shown on the top axis label.
pub fn history_chart(ui: &mut egui::Ui, values: &[f32], max: f32, slots: usize, unit: &str, color: Color32, height: f32) {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, CHART_BG);
    let plot = Rect::from_min_max(rect.min + egui::vec2(46.0, 12.0), rect.max - egui::vec2(14.0, 24.0));
    let grid = Color32::from_rgb(0x24, 0x27, 0x2b);
    let shown: Vec<f32> = values.iter().rev().take(slots).rev().copied().collect();
    let offset = slots - shown.len();
    let x_at = |slot: usize| plot.left() + plot.width() * slot as f32 / (slots - 1) as f32;
    let y_at = |v: f32| plot.bottom() - plot.height() * (v.min(max) / max);

    for k in 0..=4 {
        let v = max * k as f32 / 4.0;
        let y = y_at(v);
        painter.line_segment([egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)], egui::Stroke::new(1.0_f32, if k == 0 { theme::PANEL_HI } else { grid }));
        let text = if k == 4 { format!("{v:.0}{unit}") } else { format!("{v:.0}") };
        painter.text(egui::pos2(plot.left() - 8.0, y), egui::Align2::RIGHT_CENTER, text, egui::FontId::proportional(10.0), theme::MUTED);
    }
    for (ago, label) in [(slots - 1, "1 min ago"), (slots * 2 / 3, ""), (slots / 3, ""), (0, "now")] {
        let x = x_at(slots - 1 - ago);
        if !label.is_empty() {
            let align = if ago == 0 { egui::Align2::RIGHT_TOP } else { egui::Align2::LEFT_TOP };
            painter.text(egui::pos2(x, plot.bottom() + 8.0), align, label, egui::FontId::proportional(10.0), theme::MUTED);
        } else {
            painter.line_segment([egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())], egui::Stroke::new(1.0_f32, grid));
        }
    }

    let mut mesh = egui::epaint::Mesh::default();
    let top = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 70);
    let bottom = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    let pts: Vec<egui::Pos2> = shown.iter().enumerate().map(|(i, v)| egui::pos2(x_at(offset + i), y_at(*v))).collect();
    for w in pts.windows(2) {
        let (q, p) = (w[0], w[1]);
        let base = mesh.vertices.len() as u32;
        for (pos, c) in [(q, top), (p, top), (egui::pos2(p.x, plot.bottom()), bottom), (egui::pos2(q.x, plot.bottom()), bottom)] {
            mesh.vertices.push(egui::epaint::Vertex { pos, uv: egui::epaint::WHITE_UV, color: c });
        }
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    painter.add(egui::Shape::mesh(mesh));
    for w in pts.windows(2) {
        painter.line_segment([w[0], w[1]], egui::Stroke::new(2.0_f32, color));
    }
    if let (Some(p), Some(v)) = (pts.last(), shown.last()) {
        painter.circle_filled(*p, 8.0, color.gamma_multiply(0.22));
        painter.circle_filled(*p, 4.0, color);
        painter.circle_stroke(*p, 4.0, egui::Stroke::new(1.5_f32, CHART_BG));
        let _ = v;
    }

    if let Some(pos) = resp.hover_pos().filter(|p| plot.expand2(egui::vec2(6.0, 0.0)).contains(*p)) {
        let slot = (((pos.x - plot.left()) / plot.width()) * (slots - 1) as f32).round().clamp(0.0, (slots - 1) as f32) as usize;
        if slot >= offset {
            let v = shown[slot - offset];
            let x = x_at(slot);
            painter.line_segment([egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())], egui::Stroke::new(1.0_f32, theme::MUTED.gamma_multiply(0.6)));
            painter.circle_filled(egui::pos2(x, y_at(v)), 4.5, color);
            let ago = slots - 1 - slot;
            let when = if ago == 0 { "now".to_string() } else { format!("{ago} s ago") };
            let galley = painter.layout_no_wrap(format!("{v:.0}{unit}   {when}"), egui::FontId::proportional(12.0), theme::TEXT);
            let size = galley.size() + egui::vec2(16.0, 10.0);
            let mut left = x + 12.0;
            if left + size.x > rect.right() - 4.0 {
                left = x - 12.0 - size.x;
            }
            let tip = Rect::from_min_size(egui::pos2(left, plot.top() + 6.0), size);
            painter.rect_filled(tip, 5.0, theme::PANEL);
            painter.rect_stroke(tip, 5.0, egui::Stroke::new(1.0_f32, theme::BORDER));
            painter.galley(tip.min + egui::vec2(8.0, 5.0), galley, theme::TEXT);
        }
    }
}

/// A rounded square with an icon inside, tinted with `color`.
pub fn icon_chip(ui: &mut egui::Ui, icon: &str, color: Color32, size: f32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    ui.painter().rect_filled(r, size * 0.28, color.gamma_multiply(0.16));
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(size * 0.56), color);
}

/// A card with an icon + title header and rows of (icon, label, value). Empty values are skipped.
pub fn info_card(ui: &mut egui::Ui, id: &str, icon: &str, title: &str, rows: &[(&str, &str, String)]) {
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            icon_chip(ui, icon, theme::ACCENT, 32.0);
            ui.label(egui::RichText::new(title).size(16.0).strong());
        });
        ui.add_space(8.0);
        egui::Grid::new(id).num_columns(3).spacing([10.0, 8.0]).show(ui, |ui| {
            for (ic, label, value) in rows {
                if value.trim().is_empty() {
                    continue;
                }
                ui.label(egui::RichText::new(*ic).size(16.0).color(theme::MUTED));
                ui.label(theme::muted(*label));
                ui.add(egui::Label::new(value.as_str()).wrap());
                ui.end_row();
            }
        });
    });
}

/// A device-style card: big icon, a title, a muted subtitle and optional detail chips under it.
pub fn device_card(ui: &mut egui::Ui, icon: &str, color: Color32, title: &str, subtitle: &str, details: &[(&str, String)]) {
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            icon_chip(ui, icon, color, 40.0);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(title).size(15.0).strong());
                if !subtitle.is_empty() {
                    ui.label(theme::muted(subtitle));
                }
            });
        });
        let shown: Vec<&(&str, String)> = details.iter().filter(|(_, v)| !v.trim().is_empty()).collect();
        if !shown.is_empty() {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                for (k, v) in shown {
                    ui.label(theme::muted(*k));
                    ui.label(v.as_str());
                }
            });
        }
    });
}

/// What a page shows before its tool has been run: an icon, a headline and a hint.
pub fn empty_state(ui: &mut egui::Ui, icon: &str, title: &str, text: &str) {
    ui.add_space(14.0);
    ui.vertical_centered(|ui| {
        icon_chip(ui, icon, theme::ACCENT, 56.0);
        ui.add_space(8.0);
        ui.label(egui::RichText::new(title).size(16.0).strong());
        ui.add_space(2.0);
        ui.label(theme::muted(text));
    });
    ui.add_space(14.0);
}

/// Green, amber, red or grey for a health status.
pub fn health_color(h: kitbag_core::healthreport::Health) -> Color32 {
    use kitbag_core::healthreport::Health;
    match h {
        Health::Good => theme::OK,
        Health::Warning => theme::WARN,
        Health::Bad => theme::BAD,
        Health::Unknown => theme::MUTED,
    }
}

pub fn health_label(h: kitbag_core::healthreport::Health) -> &'static str {
    use kitbag_core::healthreport::Health;
    match h {
        Health::Good => "OK",
        Health::Warning => "CHECK",
        Health::Bad => "FIX",
        Health::Unknown => "UNKNOWN",
    }
}

/// A solid status dot with a soft halo.
pub fn status_dot(ui: &mut egui::Ui, color: Color32, size: f32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), size * 0.5, color.gamma_multiply(0.25));
    ui.painter().circle_filled(r.center(), size * 0.28, color);
}

/// A small coloured label such as OK / CHECK / FIX.
pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(color.gamma_multiply(0.18))
        .rounding(egui::Rounding::same(4.0))
        .inner_margin(egui::Margin::symmetric(7.0, 1.0))
        .show(ui, |ui| ui.label(egui::RichText::new(text).small().strong().color(color)));
}
