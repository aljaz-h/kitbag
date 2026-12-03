//! Kitbag's look, defined once: colours, text sizes, spacing, corner radii and fonts.
//! Pages and widgets use these names; no page hardcodes a colour, size or radius.

use eframe::egui::{self, Color32, FontFamily, FontId, RichText, Stroke};
use kitbag_core::disk::Level;

// ---- colours ----
pub const PAGE: Color32 = Color32::from_rgb(0x0F, 0x11, 0x15); // window background, text inputs
pub const SIDEBAR: Color32 = Color32::from_rgb(0x14, 0x17, 0x1D);
pub const CARD: Color32 = Color32::from_rgb(0x18, 0x1C, 0x23);
pub const RAISED: Color32 = Color32::from_rgb(0x22, 0x27, 0x33); // secondary buttons, menus, tiles
pub const RAISED_HOVER: Color32 = Color32::from_rgb(0x2A, 0x30, 0x3E);
pub const BORDER: Color32 = Color32::from_rgb(0x2B, 0x31, 0x3D); // dividers, input borders, bar tracks
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x3A, 0x41, 0x50); // popups, dialogs
pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xEA, 0xF0);
pub const MUTED: Color32 = Color32::from_rgb(0x9A, 0xA3, 0xB5); // labels, helper text
pub const ACCENT: Color32 = Color32::from_rgb(0x4C, 0xC2, 0xFF);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x6F, 0xCF, 0xFF);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x06, 0x20, 0x2E);
pub const LINK: Color32 = Color32::from_rgb(0x7F, 0xD3, 0xFF); // ghost buttons, selected text
pub const SELECTED: Color32 = Color32::from_rgb(0x16, 0x30, 0x3F); // selected rows and tabs
pub const OK: Color32 = Color32::from_rgb(0x5F, 0xD3, 0x9A);
pub const OK_BG: Color32 = Color32::from_rgb(0x15, 0x30, 0x2A);
pub const WARN: Color32 = Color32::from_rgb(0xF5, 0xBD, 0x4F);
pub const WARN_BG: Color32 = Color32::from_rgb(0x33, 0x2A, 0x17);
pub const FIX: Color32 = Color32::from_rgb(0xFF, 0x8F, 0x8F);
pub const FIX_BG: Color32 = Color32::from_rgb(0x35, 0x1C, 0x20);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x7A);
pub const DANGER_HOVER: Color32 = Color32::from_rgb(0xFF, 0x95, 0x95);
pub const ON_DANGER: Color32 = Color32::from_rgb(0x2A, 0x0B, 0x0E);
pub const ON_WARN: Color32 = Color32::from_rgb(0x2B, 0x1F, 0x04);
pub const WARN_HOVER: Color32 = Color32::from_rgb(0xF8, 0xCB, 0x70);
pub const DISABLED_FILL: Color32 = Color32::from_rgb(0x1C, 0x20, 0x28);
pub const DISABLED_TEXT: Color32 = Color32::from_rgb(0x64, 0x6C, 0x7C);
pub const WARN_BANNER: Color32 = Color32::from_rgb(0x27, 0x21, 0x15);
pub const WARN_BANNER_BORDER: Color32 = Color32::from_rgb(0x55, 0x45, 0x1F);
pub const FIX_BANNER: Color32 = Color32::from_rgb(0x2A, 0x17, 0x1A);
pub const FIX_BANNER_BORDER: Color32 = Color32::from_rgb(0x5C, 0x2B, 0x30);
pub const MEMORY: Color32 = Color32::from_rgb(0xB6, 0x9C, 0xFF); // memory graph line
pub const OUTPUT: Color32 = Color32::from_rgb(0x0B, 0x0D, 0x10); // command output box
pub const TOOLTIP: Color32 = Color32::from_rgb(0xE8, 0xEA, 0xF0); // tooltips: light fill, dark text
pub const ON_TOOLTIP: Color32 = Color32::from_rgb(0x0F, 0x11, 0x15);
pub const NEUTRAL: Color32 = MUTED; // "not checked"
pub const NEUTRAL_BG: Color32 = Color32::from_rgb(0x23, 0x28, 0x32);

// ---- text sizes (points; they grow with Windows scaling and the Text size setting) ----
pub const T_TITLE: f32 = 22.0; // page title, semibold
pub const T_CARD: f32 = 16.0; // card title, semibold
pub const T_BODY: f32 = 14.0; // body text and controls
pub const T_LABEL: f32 = 12.0; // labels, helper text
pub const T_MONO: f32 = 13.0; // paths, commands, output
pub const T_STAT: f32 = 28.0; // big numbers, semibold
pub const T_ICON: f32 = 18.0;

// ---- spacing (multiples of 4) ----
pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S5: f32 = 20.0;
pub const S6: f32 = 24.0;
pub const PAGE_PAD: f32 = 32.0;
pub const CARD_PAD: f32 = 20.0;
pub const GAP: f32 = 16.0; // between cards
pub const CONTROL_H: f32 = 44.0; // buttons, inputs, rows
pub const COMPACT_H: f32 = 32.0; // buttons inside table rows and tight toolbars
pub const BUTTON_PAD_X: f32 = 18.0;
pub const SIDEBAR_W: f32 = 220.0;
pub const MAX_W: f32 = 1160.0; // page content is centred up to this width
pub const COL_MIN_W: f32 = 320.0; // a grid column is never narrower than this
pub const FOCUS_W: f32 = 2.0; // keyboard-focus outline
pub const BAR_H: f32 = 8.0; // progress bars
pub const GRAPH_H: f32 = 100.0;

// ---- corners ----
pub const R_CARD: f32 = 12.0;
pub const R_CONTROL: f32 = 8.0;
pub const R_ROW: f32 = 10.0; // issue rows and popups
pub const R_PILL: f32 = 999.0; // badges and chips

pub fn semibold_family() -> FontFamily {
    FontFamily::Name("semibold".into())
}
pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, semibold_family())
}
pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Inter for the interface, JetBrains Mono for paths and output (both SIL OFL 1.1, embedded).
fn fonts() -> egui::FontDefinitions {
    use std::sync::Arc;
    let mut f = egui::FontDefinitions::default();
    let add = |f: &mut egui::FontDefinitions, name: &str, bytes: &'static [u8]| {
        f.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    };
    add(&mut f, "inter", include_bytes!("../assets/fonts/Inter-Regular.ttf"));
    add(&mut f, "inter-semibold", include_bytes!("../assets/fonts/Inter-SemiBold.ttf"));
    add(&mut f, "jetbrains-mono", include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"));
    f.font_data.insert("phosphor".into(), Arc::new(egui_phosphor::Variant::Regular.font_data()));
    // egui's own fonts stay as fallbacks for symbols and other scripts.
    let fallbacks: Vec<String> = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mono_fallbacks: Vec<String> = f.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    // The embedded fonts are subset without the Private Use Area, so Phosphor's icons (which live there) win.
    let mut prop = vec!["inter".to_string(), "phosphor".to_string()];
    prop.extend(fallbacks.iter().cloned());
    let mut semi = vec!["inter-semibold".to_string(), "phosphor".to_string()];
    semi.extend(fallbacks.iter().cloned());
    let mut mono = vec!["jetbrains-mono".to_string(), "phosphor".to_string()];
    mono.extend(mono_fallbacks);
    f.families.insert(FontFamily::Proportional, prop);
    f.families.insert(semibold_family(), semi);
    f.families.insert(FontFamily::Monospace, mono);
    f
}

pub fn apply(ctx: &egui::Context, high_contrast: bool, reduce_motion: bool) {
    ctx.set_fonts(fonts());
    let mut v = egui::Visuals::dark();
    v.override_text_color = None;
    v.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(0x5A, 0x62, 0x72); // hint text blends towards this
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER); // separators
    v.widgets.noninteractive.bg_fill = CARD;
    v.panel_fill = PAGE;
    v.window_fill = RAISED; // dialogs, menus and drop-down lists
    v.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    v.window_rounding = egui::Rounding::same(R_ROW);
    v.menu_rounding = egui::Rounding::same(R_ROW);
    v.window_shadow = egui::epaint::Shadow { offset: egui::vec2(0.0, 8.0), blur: 24.0, spread: 0.0, color: Color32::from_black_alpha(110) };
    v.popup_shadow = egui::epaint::Shadow { offset: egui::vec2(0.0, 6.0), blur: 16.0, spread: 0.0, color: Color32::from_black_alpha(90) };
    v.extreme_bg_color = PAGE; // text inputs
    v.faint_bg_color = Color32::from_rgb(0x1C, 0x20, 0x28); // striped rows
    v.code_bg_color = OUTPUT;
    v.hyperlink_color = LINK;
    v.selection.bg_fill = SELECTED;
    v.selection.stroke = Stroke::new(FOCUS_W, ACCENT); // focused text boxes, selected text
    v.text_cursor.stroke = Stroke::new(2.0_f32, ACCENT);

    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.rounding = egui::Rounding::same(R_CONTROL);
        w.expansion = 0.0;
    }
    // Secondary look for egui's own buttons, drop-downs and boxes: raised fill with a border.
    v.widgets.inactive.bg_fill = RAISED;
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.hovered.bg_fill = RAISED_HOVER;
    v.widgets.hovered.weak_bg_fill = RAISED_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    // egui shows keyboard focus with the "active" look: a 2 pt accent outline.
    v.widgets.active.bg_fill = RAISED_HOVER;
    v.widgets.active.weak_bg_fill = RAISED_HOVER;
    v.widgets.active.bg_stroke = Stroke::new(FOCUS_W, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.open.bg_fill = RAISED;
    v.widgets.open.weak_bg_fill = RAISED;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.striped = false;

    if high_contrast {
        // Pure white text, strong borders and a clear selection, for low vision.
        let white = Color32::WHITE;
        v.override_text_color = Some(white);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, white);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.open] {
            w.fg_stroke = Stroke::new(1.5_f32, white);
            w.bg_stroke = Stroke::new(1.5_f32, white);
        }
        v.widgets.active.fg_stroke = Stroke::new(1.5_f32, white);
        v.widgets.active.bg_stroke = Stroke::new(3.0_f32, Color32::from_rgb(0xFF, 0xD8, 0x4D));
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xB0, 0xB6, 0xBC));
        v.window_stroke = Stroke::new(1.5_f32, white);
        v.selection.bg_fill = Color32::from_rgb(0x1f, 0x5f, 0x8f);
        v.selection.stroke = Stroke::new(2.0_f32, white);
        v.hyperlink_color = Color32::from_rgb(0x9f, 0xd4, 0xf0);
    }
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        use egui::TextStyle;
        s.text_styles = [
            (TextStyle::Heading, font_semibold(T_TITLE)),
            (TextStyle::Body, font(T_BODY)),
            (TextStyle::Button, font_semibold(T_BODY)),
            (TextStyle::Small, font(T_LABEL)),
            (TextStyle::Monospace, font_mono(T_MONO)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(S2, S2);
        s.spacing.button_padding = egui::vec2(BUTTON_PAD_X, S2);
        s.spacing.interact_size = egui::vec2(40.0, CONTROL_H);
        s.spacing.icon_width = 18.0;
        s.spacing.icon_width_inner = 10.0;
        s.spacing.icon_spacing = S3;
        s.spacing.combo_height = 320.0;
        s.spacing.slider_rail_height = 6.0;
        s.spacing.menu_margin = egui::Margin::same(S1);
        s.spacing.window_margin = egui::Margin::same(S6);
        s.spacing.indent = S5;
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        s.spacing.tooltip_width = 420.0;
        s.interaction.tooltip_delay = 0.35;
        if reduce_motion {
            s.animation_time = 0.0;
        }
    });
}

// ---- text helpers ----

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(MUTED).size(T_LABEL)
}
/// Muted at body size, for secondary text inside rows.
pub fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(MUTED)
}
pub fn semibold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text.into()).family(semibold_family()).size(size)
}
pub fn card_title(text: impl Into<String>) -> RichText {
    semibold(text, T_CARD).color(TEXT)
}
pub fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).family(FontFamily::Monospace).size(T_MONO)
}
pub fn ok_text(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).color(OK)
}
pub fn warn_text(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).color(WARN)
}
pub fn bad_text(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).color(FIX)
}

pub fn level_color(l: Level) -> Color32 {
    match l {
        Level::Ok => OK,
        Level::Warn => WARN,
        Level::Critical => FIX,
    }
}

/// Usage bar colour: accent below 80 %, amber from 80 %, red from 95 %.
pub fn usage_color(frac: f32) -> Color32 {
    if frac >= 0.95 {
        DANGER
    } else if frac >= 0.80 {
        WARN
    } else {
        ACCENT
    }
}
