//! "Ash" theme: dark neutral greys with one cool steel-blue accent.
//! Status colors are muted so they signal without shouting.

use eframe::egui::{self, Color32, RichText, Stroke};
use kitbag_core::disk::Level;

pub const BG: Color32 = Color32::from_rgb(0x1b, 0x1d, 0x20); // window background
pub const SIDEBAR: Color32 = Color32::from_rgb(0x16, 0x18, 0x1a);
pub const PANEL: Color32 = Color32::from_rgb(0x23, 0x26, 0x2a); // cards
pub const PANEL_HI: Color32 = Color32::from_rgb(0x2c, 0x30, 0x35); // hover / inputs
pub const BORDER: Color32 = Color32::from_rgb(0x3a, 0x3f, 0x45);
pub const TEXT: Color32 = Color32::from_rgb(0xe3, 0xe6, 0xea);
pub const MUTED: Color32 = Color32::from_rgb(0xa9, 0xb0, 0xb8); // secondary text, >= 6:1 on every surface
pub const ACCENT: Color32 = Color32::from_rgb(0x7f, 0xa6, 0xb8);
pub const OK: Color32 = Color32::from_rgb(0x7f, 0xb6, 0x85);
pub const WARN: Color32 = Color32::from_rgb(0xd9, 0xb3, 0x65);
pub const BAD: Color32 = Color32::from_rgb(0xd4, 0x76, 0x6b);

pub fn apply(ctx: &egui::Context, high_contrast: bool, reduce_motion: bool) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
    let mut v = egui::Visuals::dark();
    // Don't force one colour on all text (that would also colour placeholder hints);
    // set per-state text colours and a dedicated "weak" colour for hints instead.
    v.override_text_color = None;
    // egui greys hints and disabled text by blending text towards this colour; the default is
    // nearly the background, which made them hard to read. A mid grey keeps them readable.
    v.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(0x58, 0x5e, 0x65);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(0x14, 0x16, 0x18); // text inputs
    v.faint_bg_color = Color32::from_rgb(0x20, 0x23, 0x26); // striped rows
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = Color32::from_rgb(0x3b, 0x55, 0x63);
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);

    let r = egui::Rounding::same(5.0);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.rounding = r;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.inactive.bg_fill = PANEL_HI;
    v.widgets.inactive.weak_bg_fill = PANEL_HI;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x37, 0x3c, 0x42);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x37, 0x3c, 0x42);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.active.bg_fill = Color32::from_rgb(0x3b, 0x55, 0x63);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x3b, 0x55, 0x63);
    if high_contrast {
        // Pure white text, strong borders and a clear selection, for low vision.
        let white = Color32::WHITE;
        v.override_text_color = Some(white);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, white);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.fg_stroke = Stroke::new(1.5_f32, white);
            w.bg_stroke = Stroke::new(1.5_f32, white);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xb0, 0xb6, 0xbc));
        v.window_stroke = Stroke::new(1.5_f32, white);
        v.selection.bg_fill = Color32::from_rgb(0x1f, 0x5f, 0x8f);
        v.selection.stroke = Stroke::new(2.0_f32, white);
        v.hyperlink_color = Color32::from_rgb(0x9f, 0xd4, 0xf0);
    }
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        // One type scale for the whole app (points; they grow with the Windows scale setting and
        // the text-size slider). Small must stay readable: egui's default of 9 pt is not.
        use egui::{FontFamily::{Monospace, Proportional}, FontId, TextStyle};
        s.text_styles = [
            (TextStyle::Heading, FontId::new(22.0, Proportional)),
            (TextStyle::Body, FontId::new(15.0, Proportional)),
            (TextStyle::Button, FontId::new(15.0, Proportional)),
            (TextStyle::Small, FontId::new(13.0, Proportional)),
            (TextStyle::Monospace, FontId::new(14.0, Monospace)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 7.0);
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        if reduce_motion {
            s.animation_time = 0.0;
        }
    });
}

/// An icon-only button with a name that screen readers announce and a tooltip for everyone else.
pub fn icon_button(ui: &mut egui::Ui, glyph: &str, name: &str) -> egui::Response {
    let r = ui.add(egui::Button::new(RichText::new(glyph).size(18.0)).frame(false)).on_hover_text(name);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name));
    r
}

/// A button with an icon: the icon is decoration, so screen readers get only the words.
pub fn btn(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    let r = ui.button(format!("{icon}  {label}"));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    r
}

pub fn small_btn(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    let r = ui.small_button(format!("{icon}  {label}"));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    r
}

/// Give an input box a name for screen readers (hint text is not announced).
pub fn named(r: egui::Response, name: &str) -> egui::Response {
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, name));
    r
}

pub fn named_add(ui: &mut egui::Ui, name: &str, w: impl egui::Widget) -> egui::Response {
    named(ui.add(w), name)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(MUTED)
}

pub fn level_color(l: Level) -> Color32 {
    match l {
        Level::Ok => OK,
        Level::Warn => WARN,
        Level::Critical => BAD,
    }
}

/// A raised card that groups related content.
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::none()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(egui::Rounding::same(8.0))
        .inner_margin(egui::Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Left-aligned top-down layout so wrapped text is not stretched inside columns.
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| add(ui)).inner
        })
        .inner
}

/// Page title with a one-line explanation underneath.
/// Returns true when the pin star was clicked. `pinned` is `None` where pinning makes no sense (Home).
pub fn page_header(ui: &mut egui::Ui, crumb: &str, icon: &str, title: &str, blurb: &str, pinned: Option<bool>) -> bool {
    let mut clicked = false;
    ui.label(RichText::new(crumb.to_uppercase()).small().color(MUTED));
    ui.horizontal(|ui| {
        ui.label(RichText::new(icon).size(24.0).color(ACCENT));
        ui.label(RichText::new(title).size(22.0).strong());
        if let Some(p) = pinned {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (glyph, tip) = if p { (egui_phosphor::regular::STAR, "Unpin from the sidebar") } else { (egui_phosphor::regular::STAR, "Pin to the top of the sidebar") };
                let r = ui.add(egui::Button::new(RichText::new(glyph).size(20.0).color(if p { WARN } else { MUTED })).frame(false));
                r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, p, tip));
                if r.on_hover_text(tip).clicked() {
                    clicked = true;
                }
            });
        }
    });
    ui.label(muted(blurb));
    ui.add_space(6.0);
    clicked
}

pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text.to_uppercase()).small().strong().color(MUTED));
}

pub fn ok_text(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).color(OK)
}
pub fn warn_text(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).color(WARN)
}
pub fn bad_text(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).color(BAD)
}
