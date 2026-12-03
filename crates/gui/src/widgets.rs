//! Every reusable piece of the interface, in one place. Pages build from these; the look comes
//! from `theme`. Interactive widgets have default, hover, pressed, keyboard-focus (2 pt accent
//! outline) and disabled states, and tell screen readers their name and state.

use crate::theme::*;
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Key, Rect, Response, RichText, Sense, Stroke, Ui, Vec2, WidgetInfo, WidgetType};
use egui_phosphor::regular as ic;

// =====================================================================================
// Layout
// =====================================================================================

fn high_contrast(ui: &Ui) -> bool {
    ui.visuals().override_text_color.is_some()
}

/// A card: card fill, 12 pt corners, 20 pt padding, no border and no shadow.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let stroke = if high_contrast(ui) { Stroke::new(1.0_f32, Color32::WHITE) } else { Stroke::NONE };
    let r = egui::Frame::none()
        .fill(CARD)
        .stroke(stroke)
        .rounding(R_CARD)
        .inner_margin(CARD_PAD)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| add(ui)).inner
        })
        .inner;
    ui.add_space(GAP - ui.spacing().item_spacing.y);
    r
}

/// A card with a 16 pt semibold title.
pub fn card_titled<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card(ui, |ui| {
        ui.label(card_title(title));
        ui.add_space(S2);
        add(ui)
    })
}

/// Rows inside one card, divided by thin lines (instead of one card per item).
pub fn rows<T>(ui: &mut Ui, items: &[T], mut row: impl FnMut(&mut Ui, usize, &T)) {
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            ui.add_space(S1);
            divider(ui);
            ui.add_space(S1);
        }
        row(ui, i, it);
    }
}

/// A list row: status badge in a fixed slot, a semibold title, wrapped detail lines.
pub fn status_row(ui: &mut Ui, status: Option<Status>, title: &str, details: &[&str]) {
    ui.horizontal_top(|ui| {
        if let Some(st) = status {
            ui.add_space(0.0);
            ui.vertical(|ui| {
                ui.add_space(1.0);
                badge_slot(ui, st, 104.0);
            });
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(egui::Label::new(semibold(title, T_BODY).color(TEXT)).wrap());
            for d in details.iter().filter(|d| !d.is_empty()) {
                ui.add(egui::Label::new(dim(*d)).wrap());
            }
        });
    });
}

/// A heading inside a card or between cards.
pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(S1);
    ui.label(card_title(text));
    ui.add_space(S1);
}

/// How many grid columns fit: 3 when wide, then 2, then 1.
pub fn columns_for(width: f32) -> usize {
    (((width + GAP) / (COL_MIN_W + GAP)).floor() as usize).clamp(1, 3)
}

/// A responsive grid of `count` items: 3 columns when wide, then 2, then 1. Nothing is clipped.
pub fn grid(ui: &mut Ui, count: usize, mut item: impl FnMut(&mut Ui, usize)) {
    grid_max(ui, count, 3, &mut item);
}

/// Like `grid`, but never more than `max_cols` columns.
pub fn grid_max(ui: &mut Ui, count: usize, max_cols: usize, item: &mut dyn FnMut(&mut Ui, usize)) {
    let cols = columns_for(ui.available_width()).min(max_cols.max(1)).min(count.max(1));
    let mut i = 0;
    while i < count {
        let n = cols.min(count - i);
        if cols == 1 {
            item(ui, i);
        } else {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                ui.columns(cols, |c| {
                    for (j, col) in c.iter_mut().enumerate().take(n) {
                        item(col, i + j);
                    }
                });
            });
        }
        i += n;
    }
}

/// Two related blocks side by side when there is room, stacked when there is not.
pub fn pair(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    if ui.available_width() >= COL_MIN_W * 2.0 + GAP {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.columns(2, |c| {
                left(&mut c[0]);
                right(&mut c[1]);
            });
        });
    } else {
        left(ui);
        right(ui);
    }
}

/// Centre the page content up to `MAX_W` wide. `avail` is the width of the page area (measured
/// outside the scroll area, so content that is too wide can never make the page grow).
pub fn centered(ui: &mut Ui, avail: f32, add: impl FnOnce(&mut Ui)) {
    let w = avail.min(MAX_W);
    let side = ((avail - w) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.x = S2;
            add(ui);
        });
    });
}

/// A row of text that is only as tall as its text (not a 44 pt control row).
pub fn text_row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 18.0;
        ui.horizontal(add).inner
    })
    .inner
}

/// A thin divider line.
pub fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, BORDER));
}

fn focus_ring(ui: &Ui, resp: &Response, rect: Rect, rounding: f32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), rounding + 2.0, Stroke::new(FOCUS_W, ACCENT));
    }
}

// =====================================================================================
// Buttons, badges, favourite
// =====================================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Accent fill. One per view: the main thing to do.
    Primary,
    /// Raised fill with a border.
    Secondary,
    /// Link-coloured text, no fill.
    Ghost,
    /// Red: deletes or changes something that cannot be undone.
    Danger,
    /// Amber: used on warning banners ("Restart as admin").
    Warn,
}

fn button_colors(kind: Kind, enabled: bool, hovered: bool, pressed: bool) -> (Color32, Stroke, Color32) {
    if !enabled {
        let fill = if kind == Kind::Ghost { Color32::TRANSPARENT } else { DISABLED_FILL };
        return (fill, Stroke::NONE, DISABLED_TEXT);
    }
    let pick = |base: Color32, hover: Color32| if pressed { base.gamma_multiply(0.85) } else if hovered { hover } else { base };
    match kind {
        Kind::Primary => (pick(ACCENT, ACCENT_HOVER), Stroke::NONE, ON_ACCENT),
        Kind::Danger => (pick(DANGER, DANGER_HOVER), Stroke::NONE, ON_DANGER),
        Kind::Warn => (pick(WARN, WARN_HOVER), Stroke::NONE, ON_WARN),
        Kind::Secondary => (
            if pressed { BORDER } else if hovered { RAISED_HOVER } else { RAISED },
            Stroke::new(1.0_f32, if hovered { BORDER_STRONG } else { BORDER }),
            TEXT,
        ),
        Kind::Ghost => (if pressed { SELECTED } else if hovered { SELECTED.gamma_multiply(0.6) } else { Color32::TRANSPARENT }, Stroke::NONE, LINK),
    }
}

/// A button: 44 pt high, 18 pt side padding, semibold. `icon` may be empty.
pub fn button(ui: &mut Ui, kind: Kind, icon: &str, label: &str) -> Response {
    button_sized(ui, kind, icon, label, CONTROL_H)
}

/// A 32 pt button for actions inside table rows and tight toolbars.
pub fn button_compact(ui: &mut Ui, kind: Kind, icon: &str, label: &str) -> Response {
    button_sized(ui, kind, icon, label, COMPACT_H)
}

pub fn button_sized(ui: &mut Ui, kind: Kind, icon: &str, label: &str, height: f32) -> Response {
    let enabled = ui.is_enabled();
    let text = match (icon.is_empty(), label.is_empty()) {
        (true, _) => label.to_string(),
        (false, true) => icon.to_string(),
        (false, false) => format!("{icon}  {label}"),
    };
    let galley = ui.painter().layout_no_wrap(text, font_semibold(T_BODY), Color32::PLACEHOLDER);
    let pad = if height < CONTROL_H { S3 } else { BUTTON_PAD_X };
    let w = if label.is_empty() { height } else { galley.size().x + pad * 2.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, height), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    if ui.is_rect_visible(rect) {
        let (fill, stroke, tc) = button_colors(kind, enabled, resp.hovered(), resp.is_pointer_button_down_on());
        ui.painter().rect(rect, R_CONTROL, fill, stroke);
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, tc);
        focus_ring(ui, &resp, rect, R_CONTROL);
    }
    if enabled {
        resp.clone().on_hover_cursor(CursorIcon::PointingHand);
    }
    resp
}

pub fn primary(ui: &mut Ui, icon: &str, label: &str) -> Response {
    button(ui, Kind::Primary, icon, label)
}
pub fn ghost(ui: &mut Ui, icon: &str, label: &str) -> Response {
    button(ui, Kind::Ghost, icon, label)
}
pub fn danger(ui: &mut Ui, icon: &str, label: &str) -> Response {
    button(ui, Kind::Danger, icon, label)
}
/// The ordinary button (secondary look).
pub fn btn(ui: &mut Ui, icon: &str, label: &str) -> Response {
    button(ui, Kind::Secondary, icon, label)
}
/// A compact secondary button for rows and lists.
pub fn small_btn(ui: &mut Ui, icon: &str, label: &str) -> Response {
    button_compact(ui, Kind::Secondary, icon, label)
}

/// An icon-only button with a name that screen readers announce and a tooltip for everyone else.
pub fn icon_button(ui: &mut Ui, glyph: &str, name: &str) -> Response {
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(COMPACT_H), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(rect, R_CONTROL, RAISED);
        }
        let c = if !enabled { DISABLED_TEXT } else if resp.hovered() { TEXT } else { MUTED };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, font(T_ICON), c);
        focus_ring(ui, &resp, rect, R_CONTROL);
    }
    resp.tip(name)
}

fn star_points(center: egui::Pos2, outer: f32) -> Vec<egui::Pos2> {
    let inner = outer * 0.45;
    (0..10)
        .map(|k| {
            let r = if k % 2 == 0 { outer } else { inner };
            let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
            center + egui::vec2(a.cos() * r, a.sin() * r)
        })
        .collect()
}

/// The 44 pt favourite button: outlined star, filled when on.
pub fn fav_button(ui: &mut Ui, on: bool) -> Response {
    let name = if on { "Remove from favourites" } else { "Add to favourites" };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(CONTROL_H), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), on, "Favourite"));
    if ui.is_rect_visible(rect) {
        let (fill, stroke, _) = button_colors(Kind::Secondary, true, resp.hovered(), resp.is_pointer_button_down_on());
        ui.painter().rect(rect, R_CONTROL, fill, stroke);
        let pts = star_points(rect.center() + egui::vec2(0.0, 1.0), 8.5);
        if on {
            // Fill the star as a fan of triangles from the centre (it is not convex).
            let mut mesh = egui::epaint::Mesh::default();
            let c = rect.center() + egui::vec2(0.0, 1.0);
            mesh.colored_vertex(c, WARN);
            for p in &pts {
                mesh.colored_vertex(*p, WARN);
            }
            for k in 0..10u32 {
                mesh.add_triangle(0, 1 + k, 1 + (k + 1) % 10);
            }
            ui.painter().add(egui::Shape::mesh(mesh));
        } else {
            ui.painter().add(egui::Shape::closed_line(pts, Stroke::new(1.5_f32, if resp.hovered() { WARN } else { MUTED })));
        }
        focus_ring(ui, &resp, rect, R_CONTROL);
    }
    resp.tip(name)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Ok,
    Check,
    Fix,
    Missing,
    NotChecked,
}

impl Status {
    pub fn style(self) -> (&'static str, &'static str, Color32, Color32) {
        match self {
            Status::Ok => (ic::CHECK, "OK", OK, OK_BG),
            Status::Check => (ic::EXCLAMATION_MARK, "Check", WARN, WARN_BG),
            Status::Fix => (ic::X, "Fix", FIX, FIX_BG),
            Status::Missing => (ic::EXCLAMATION_MARK, "Missing", WARN, WARN_BG),
            Status::NotChecked => (ic::MINUS, "Not checked", NEUTRAL, NEUTRAL_BG),
        }
    }
}

/// A rounded status label: icon plus word, so colour is never the only signal.
pub fn badge(ui: &mut Ui, s: Status) -> Response {
    let (icon, word, fg, bg) = s.style();
    pill(ui, icon, word, fg, bg)
}

/// A badge in a fixed-width slot, so the text after a column of badges lines up.
pub fn badge_slot(ui: &mut Ui, s: Status, width: f32) -> Response {
    let (icon, word, fg, bg) = s.style();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 22.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_pill(ui.painter(), rect.left_center(), icon, word, fg, bg);
    }
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, word));
    resp
}

/// A wrapping row of pills (rows are pill height, not control height).
pub fn pill_row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 22.0;
        ui.spacing_mut().item_spacing = egui::vec2(S2, S2);
        ui.horizontal_wrapped(add);
    });
}

/// A fully rounded label with an optional icon.
pub fn pill(ui: &mut Ui, icon: &str, text: &str, fg: Color32, bg: Color32) -> Response {
    let w = pill_width(ui.painter(), icon, text);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 22.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_pill(ui.painter(), rect.left_center(), icon, text, fg, bg);
    }
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
    resp
}

fn pill_text(icon: &str, text: &str) -> String {
    if icon.is_empty() {
        text.to_string()
    } else {
        format!("{icon} {text}")
    }
}

pub fn pill_width(p: &egui::Painter, icon: &str, text: &str) -> f32 {
    p.layout_no_wrap(pill_text(icon, text), font_semibold(T_LABEL), TEXT).size().x + 2.0 * S2 + 2.0
}

/// Paint a pill with its left edge centred on `left_center`. Returns its width.
pub fn paint_pill(p: &egui::Painter, left_center: egui::Pos2, icon: &str, text: &str, fg: Color32, bg: Color32) -> f32 {
    let galley = p.layout_no_wrap(pill_text(icon, text), font_semibold(T_LABEL), fg);
    let rect = Rect::from_min_size(left_center - egui::vec2(0.0, 11.0), egui::vec2(galley.size().x + 2.0 * S2 + 2.0, 22.0));
    p.rect_filled(rect, R_PILL, bg);
    p.galley(rect.center() - galley.size() / 2.0, galley, fg);
    rect.width()
}

/// Word and icon for a status pill from its colour and text ("CHECK" becomes "Check").
pub fn status_words(text: &str, fg: Color32) -> (&'static str, String) {
    (icon_for(fg), sentence_case(text))
}

/// The tinted background that goes with a status colour.
pub fn bg_for(fg: Color32) -> Color32 {
    match fg {
        c if c == OK => OK_BG,
        c if c == WARN => WARN_BG,
        c if c == FIX || c == DANGER => FIX_BG,
        c if c == ACCENT || c == LINK => SELECTED,
        _ => NEUTRAL_BG,
    }
}
fn icon_for(fg: Color32) -> &'static str {
    match fg {
        c if c == OK => ic::CHECK,
        c if c == WARN => ic::EXCLAMATION_MARK,
        c if c == FIX || c == DANGER => ic::X,
        c if c == ACCENT || c == LINK => "",
        _ => ic::MINUS,
    }
}

// =====================================================================================
// Inputs
// =====================================================================================

/// A 12 pt muted label above a field.
pub fn field_label(ui: &mut Ui, text: &str) {
    ui.label(muted(text));
}

const INPUT_MARGIN: Vec2 = Vec2::new(S3, 13.0);

/// The visible box of a text field (egui reports the text area inside the padding).
pub fn field_rect(r: &Response) -> Rect {
    r.rect.expand2(INPUT_MARGIN)
}

fn text_edit(value: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(value).margin(egui::Margin::symmetric(INPUT_MARGIN.x, INPUT_MARGIN.y)).font(font(T_BODY)).min_size(egui::vec2(0.0, CONTROL_H))
}

/// A 44 pt text box filling the available width. `name` is what screen readers announce.
pub fn input(ui: &mut Ui, value: &mut String, hint: &str, name: &str) -> Response {
    input_w(ui, value, hint, name, ui.available_width())
}

pub fn input_w(ui: &mut Ui, value: &mut String, hint: &str, name: &str, width: f32) -> Response {
    let r = ui.add(text_edit(value).hint_text(hint).desired_width(width - 2.0 * S3));
    named(r, name)
}

/// A search box with a magnifier.
pub fn search(ui: &mut Ui, value: &mut String, hint: &str, name: &str) -> Response {
    let r = ui.add(
        text_edit(value)
            .hint_text(format!("{}  {hint}", ic::MAGNIFYING_GLASS))
            .desired_width(ui.available_width() - 2.0 * S3),
    );
    named(r, name)
}

/// Monospace text box (paths, commands).
pub fn input_mono(ui: &mut Ui, value: &mut String, hint: &str, name: &str, width: f32) -> Response {
    let r = ui.add(text_edit(value).font(font_mono(T_MONO)).hint_text(hint).desired_width(width - 2.0 * S3));
    named(r, name)
}

/// Marks a field as invalid: red border and a short red message under it.
pub fn field_error(ui: &mut Ui, field: &Response, message: &str) {
    ui.painter().rect_stroke(field_rect(field), R_CONTROL, Stroke::new(1.5_f32, DANGER));
    ui.label(RichText::new(message).color(DANGER).size(T_LABEL));
}

/// Several lines of notes.
pub fn notes(ui: &mut Ui, value: &mut String, hint: &str, rows: usize, name: &str) -> Response {
    let r = ui.add(
        egui::TextEdit::multiline(value)
            .margin(egui::Margin::same(S3))
            .font(font(T_BODY))
            .hint_text(hint)
            .desired_rows(rows)
            .desired_width(ui.available_width() - 2.0 * S3),
    );
    named(r, name)
}

/// A whole-number box. Keeps only digits; returns the number when there is one.
pub fn number_input(ui: &mut Ui, value: &mut String, name: &str, width: f32) -> Option<i64> {
    let r = input_w(ui, value, "0", name, width);
    if r.changed() {
        value.retain(|c| c.is_ascii_digit());
    }
    value.parse().ok()
}

/// A whole-number field followed by its unit, kept within `lo..=hi`. Works with any unsigned
/// integer through `u64`.
pub fn number_u64(ui: &mut Ui, value: &mut u64, lo: u64, hi: u64, unit: &str, name: &str, width: f32) -> Response {
    let id = ui.id().with(("number", name));
    let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| value.to_string());
    let r = ui
        .horizontal(|ui| {
            let r = input_w(ui, &mut text, &lo.to_string(), name, width);
            if !unit.is_empty() {
                ui.label(dim(unit));
            }
            r
        })
        .inner;
    if r.changed() {
        text.retain(|c| c.is_ascii_digit());
        if let Ok(n) = text.parse::<u64>() {
            *value = n.clamp(lo, hi);
        }
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        // Show the stored value (clamped) when the field is not being edited.
        ui.data_mut(|d| d.remove::<String>(id));
    }
    r
}

/// `number_u64` for `usize` and `u32` values.
pub fn number_usize(ui: &mut Ui, value: &mut usize, lo: usize, hi: usize, unit: &str, name: &str, width: f32) -> Response {
    let mut v = *value as u64;
    let r = number_u64(ui, &mut v, lo as u64, hi as u64, unit, name, width);
    *value = v as usize;
    r
}

/// A date box (day/month/year) with a calendar mark. Returns an error message when the text is not a date.
pub fn date_input(ui: &mut Ui, value: &mut String, name: &str, width: f32) -> Result<(), &'static str> {
    let r = input_w(ui, value, "dd/mm/yyyy", name, width);
    ui.painter().text(field_rect(&r).right_center() - egui::vec2(S3, 0.0), Align2::RIGHT_CENTER, ic::CALENDAR_BLANK, font(T_ICON), MUTED);
    let parts: Vec<&str> = value.trim().split(['/', '.', '-']).collect();
    let ok = parts.len() == 3
        && parts[0].parse::<u32>().is_ok_and(|d| (1..=31).contains(&d))
        && parts[1].parse::<u32>().is_ok_and(|m| (1..=12).contains(&m))
        && parts[2].parse::<u32>().is_ok_and(|y| (1900..=2200).contains(&y));
    if value.trim().is_empty() || ok {
        Ok(())
    } else {
        Err("Use day/month/year, for example 26/11/2026.")
    }
}

/// A path box with a Browse button. Returns true when Browse was clicked.
pub fn path_input(ui: &mut Ui, value: &mut String, name: &str) -> bool {
    let mut browse = false;
    ui.horizontal(|ui| {
        let browse_w = ui.painter().layout_no_wrap("Browse".into(), font_semibold(T_BODY), TEXT).size().x + 2.0 * BUTTON_PAD_X;
        let w = ui.available_width() - browse_w - ui.spacing().item_spacing.x - 1.0;
        input_mono(ui, value, "C:\\", name, w);
        browse = btn(ui, "", "Browse").clicked();
    });
    browse
}

/// A drop-down. Rows in the open list are 44 pt; the selected one is highlighted.
/// `width` is the whole control's width.
pub fn dropdown(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str], width: f32) -> Response {
    let current = options.get(*selected).copied().unwrap_or("");
    let inner = (width - 2.0 * ui.spacing().button_padding.x - ui.spacing().icon_width - ui.spacing().icon_spacing).max(40.0);
    let ir = egui::ComboBox::from_id_salt(id).width(inner).selected_text(current).show_ui(ui, |ui| {
        ui.set_min_width(width);
        for (i, o) in options.iter().enumerate() {
            ui.selectable_value(selected, i, *o);
        }
    });
    ir.response.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, true, current));
    ir.response
}

/// An 18 pt checkbox on a 44 pt row. Unchecked boxes have a dark fill and a visible border.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), font(T_BODY), TEXT);
    let size = egui::vec2(18.0 + S3 + galley.size().x, CONTROL_H);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }
    let enabled = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *checked, label));
    if ui.is_rect_visible(rect) {
        let b = Rect::from_center_size(egui::pos2(rect.left() + 9.0, rect.center().y), Vec2::splat(18.0));
        let p = ui.painter();
        if *checked {
            p.rect_filled(b, 4.0, if enabled { ACCENT } else { DISABLED_TEXT });
            let pts = vec![b.left_center() + egui::vec2(4.0, 0.5), b.center() + egui::vec2(-1.5, 4.0), b.right_top() + egui::vec2(-4.0, 5.0)];
            p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, ON_ACCENT)));
        } else {
            p.rect(b, 4.0, PAGE, Stroke::new(1.5_f32, if resp.hovered() { MUTED } else { BORDER_STRONG }));
        }
        p.galley(egui::pos2(b.right() + S3, rect.center().y - galley.size().y / 2.0), galley, if enabled { TEXT } else { DISABLED_TEXT });
        focus_ring(ui, &resp, b, 4.0);
    }
    resp
}

/// An 18 pt radio button on a 44 pt row. Returns the response; clicked() means "choose me".
pub fn radio(ui: &mut Ui, selected: bool, label: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), font(T_BODY), TEXT);
    let size = egui::vec2(18.0 + S3 + galley.size().x, CONTROL_H);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, enabled, selected, label));
    if ui.is_rect_visible(rect) {
        let c = egui::pos2(rect.left() + 9.0, rect.center().y);
        let p = ui.painter();
        if selected {
            p.circle(c, 9.0, PAGE, Stroke::new(2.0_f32, ACCENT));
            p.circle_filled(c, 4.5, ACCENT);
        } else {
            p.circle(c, 8.5, PAGE, Stroke::new(1.5_f32, if resp.hovered() { MUTED } else { BORDER_STRONG }));
        }
        p.galley(egui::pos2(c.x + 9.0 + S3, rect.center().y - galley.size().y / 2.0), galley, if enabled { TEXT } else { DISABLED_TEXT });
        if resp.has_focus() {
            p.circle_stroke(c, 12.0, Stroke::new(FOCUS_W, ACCENT));
        }
    }
    resp
}

/// Radio that writes `value` into `current` when chosen.
pub fn radio_value<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, value: T, label: &str) -> Response {
    let mut r = radio(ui, *current == value, label);
    if r.clicked() && *current != value {
        *current = value;
        r.mark_changed();
    }
    r
}

/// A 40 x 22 switch with its label.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), font(T_BODY), TEXT);
    let size = egui::vec2(40.0 + S3 + galley.size().x, CONTROL_H);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let enabled = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *on, label));
    if ui.is_rect_visible(rect) {
        let t = Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - 11.0), egui::vec2(40.0, 22.0));
        let how = ui.ctx().animate_bool(resp.id, *on);
        let p = ui.painter();
        let track = if !enabled { DISABLED_FILL } else if *on { ACCENT } else { BORDER_STRONG };
        p.rect_filled(t, 11.0, track);
        let x = egui::lerp(t.left() + 11.0..=t.right() - 11.0, how);
        p.circle_filled(egui::pos2(x, t.center().y), 8.0, TEXT);
        p.galley(egui::pos2(t.right() + S3, rect.center().y - galley.size().y / 2.0), galley, if enabled { TEXT } else { DISABLED_TEXT });
        focus_ring(ui, &resp, t, 11.0);
    }
    resp
}

/// A slider with its label and value on one line ("Password length: 20"), dark track, accent fill.
/// Arrow keys change it when focused.
pub fn slider(ui: &mut Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>, step: f64, suffix: &str) -> Response {
    let (lo, hi) = (*range.start(), *range.end());
    let shown = if step >= 1.0 { format!("{:.0}{suffix}", value) } else { format!("{:.1}{suffix}", value) };
    ui.label(RichText::new(format!("{label}: {shown}")).color(TEXT));
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::click_and_drag());
    let rail = Rect::from_min_max(egui::pos2(rect.left() + 9.0, rect.center().y - 3.0), egui::pos2(rect.right() - 9.0, rect.center().y + 3.0));
    let before = *value;
    if let Some(pos) = resp.interact_pointer_pos() {
        let t = ((pos.x - rail.left()) / rail.width()).clamp(0.0, 1.0) as f64;
        *value = lo + (hi - lo) * t;
    }
    if resp.has_focus() {
        let (l, r) = ui.input(|i| (i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowUp)));
        if l {
            *value -= step;
        }
        if r {
            *value += step;
        }
    }
    *value = ((*value / step).round() * step).clamp(lo, hi);
    if *value != before {
        resp.mark_changed();
    }
    let v = *value;
    resp.widget_info(|| WidgetInfo::slider(true, v, label));
    if ui.is_rect_visible(rect) {
        let t = if hi > lo { ((v - lo) / (hi - lo)) as f32 } else { 0.0 };
        let p = ui.painter();
        p.rect_filled(rail, 3.0, BORDER);
        let x = egui::lerp(rail.left()..=rail.right(), t);
        p.rect_filled(Rect::from_min_max(rail.min, egui::pos2(x, rail.max.y)), 3.0, ACCENT);
        p.circle(egui::pos2(x, rail.center().y), 9.0, TEXT, Stroke::new(2.0_f32, ACCENT));
        if resp.has_focus() {
            p.circle_stroke(egui::pos2(x, rail.center().y), 13.0, Stroke::new(FOCUS_W, ACCENT));
        }
    }
    resp
}

/// Give an input box a name for screen readers (hint text is not announced).
pub fn named(r: Response, name: &str) -> Response {
    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, name));
    r
}


// =====================================================================================
// Navigation
// =====================================================================================

/// A 44 pt sidebar row. Selected rows use the selected fill and link colour.
pub fn sidebar_row(ui: &mut Ui, selected: bool, icon: &str, label: &str, indent: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), CONTROL_H), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, label));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if selected { SELECTED } else if resp.hovered() { RAISED } else { Color32::TRANSPARENT };
        p.rect_filled(rect, R_CONTROL, bg);
        let (tc, icn) = if selected { (LINK, LINK) } else { (TEXT, MUTED) };
        let x = rect.left() + S3 + indent;
        if !icon.is_empty() {
            p.text(egui::pos2(x + 9.0, rect.center().y), Align2::CENTER_CENTER, icon, font(T_ICON), icn);
        }
        let tx = if icon.is_empty() { x } else { x + 18.0 + S3 };
        let galley = p.layout(label.to_string(), font(T_BODY), tc, rect.right() - tx - S2);
        let galley = if galley.rows.len() > 1 {
            p.layout_no_wrap(truncate(label, ((rect.right() - tx) / 7.5) as usize), font(T_BODY), tc)
        } else {
            galley
        };
        p.galley(egui::pos2(tx, rect.center().y - galley.size().y / 2.0), galley, tc);
        if resp.has_focus() {
            p.rect_stroke(rect.shrink(1.0), R_CONTROL, Stroke::new(FOCUS_W, ACCENT));
        }
    }
    resp
}

/// A sidebar group heading (a category): semibold, with an open/closed caret on the right.
pub fn sidebar_group(ui: &mut Ui, open: bool, icon: &str, label: &str, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), CONTROL_H), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::CollapsingHeader, true, open, label));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, R_CONTROL, RAISED);
        }
        let x = rect.left() + S3;
        p.text(egui::pos2(x + 9.0, rect.center().y), Align2::CENTER_CENTER, icon, font(T_ICON), color);
        p.text(egui::pos2(x + 18.0 + S3, rect.center().y), Align2::LEFT_CENTER, label, font_semibold(T_BODY), TEXT);
        p.text(egui::pos2(rect.right() - S3, rect.center().y), Align2::RIGHT_CENTER, if open { ic::CARET_DOWN } else { ic::CARET_RIGHT }, font(T_LABEL + 2.0), MUTED);
        if resp.has_focus() {
            p.rect_stroke(rect.shrink(1.0), R_CONTROL, Stroke::new(FOCUS_W, ACCENT));
        }
    }
    resp
}

/// Page header: breadcrumb, title, one-line description, favourite on the right.
/// `pinned` is `None` where favouriting makes no sense (Home). Returns true when the star was clicked.
pub fn page_header(ui: &mut Ui, crumb: &str, title: &str, blurb: &str, pinned: Option<bool>) -> bool {
    page_header_with(ui, crumb, title, blurb, pinned, |_| {})
}

/// Page header with a main action drawn at the right (left of the favourite star).
pub fn page_header_with(ui: &mut Ui, crumb: &str, title: &str, blurb: &str, pinned: Option<bool>, action: impl FnOnce(&mut Ui)) -> bool {
    let mut clicked = false;
    let avail = ui.available_width();
    ui.horizontal_top(|ui| {
        // Right side first measured by a fixed allowance so long titles wrap instead of pushing it off.
        let right_w = if pinned.is_some() { 280.0_f32.min(avail * 0.45) } else { 0.0 };
        let left_w = (avail - right_w).max(160.0);
        ui.allocate_ui_with_layout(egui::vec2(left_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = S1;
            if !crumb.is_empty() {
                ui.label(muted(crumb));
            }
            ui.add(egui::Label::new(semibold(title, T_TITLE).color(TEXT)).wrap());
            if !blurb.is_empty() {
                ui.add(egui::Label::new(dim(blurb)).wrap());
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            ui.add_space(0.0);
            ui.vertical(|ui| {
                ui.add_space(if crumb.is_empty() { 0.0 } else { S3 });
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(p) = pinned {
                            if fav_button(ui, p).clicked() {
                                clicked = true;
                            }
                        }
                        action(ui);
                    });
                });
            });
        });
    });
    ui.add_space(S6 - ui.spacing().item_spacing.y);
    clicked
}

/// Tabs. Returns true when the selection changed.
pub fn tabs(ui: &mut Ui, selected: &mut usize, labels: &[&str]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = S1;
        for (i, l) in labels.iter().enumerate() {
            if toggle_box(ui, *selected == i, l, R_CONTROL, 40.0, WidgetType::SelectableLabel).clicked() && *selected != i {
                *selected = i;
                changed = true;
            }
        }
    });
    changed
}

/// A filter chip (fully round). clicked() toggles it.
pub fn filter_chip(ui: &mut Ui, selected: bool, label: &str) -> Response {
    toggle_box(ui, selected, label, R_PILL, 36.0, WidgetType::Checkbox)
}

fn toggle_box(ui: &mut Ui, selected: bool, label: &str, rounding: f32, h: f32, kind: WidgetType) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_semibold(T_BODY), TEXT);
    let size = egui::vec2(galley.size().x + 2.0 * S4, h);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::selected(kind, true, selected, label));
    if ui.is_rect_visible(rect) {
        let (fill, stroke, tc) = if selected {
            (SELECTED, Stroke::new(1.0_f32, ACCENT), LINK)
        } else if resp.hovered() {
            (RAISED_HOVER, Stroke::new(1.0_f32, BORDER_STRONG), TEXT)
        } else {
            (RAISED, Stroke::new(1.0_f32, BORDER), TEXT)
        };
        ui.painter().rect(rect, rounding.min(h / 2.0), fill, stroke);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, tc);
        focus_ring(ui, &resp, rect, rounding.min(h / 2.0));
    }
    resp
}

/// Previous / "Page 1 of 5" / Next. `page` is 0-based. Returns true when it changed.
pub fn pagination(ui: &mut Ui, page: &mut usize, pages: usize) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        if ui.add_enabled_ui(*page > 0, |ui| btn(ui, "", "Previous")).inner.clicked() {
            *page -= 1;
            changed = true;
        }
        ui.label(dim(format!("Page {} of {}", *page + 1, pages.max(1))));
        if ui.add_enabled_ui(*page + 1 < pages, |ui| btn(ui, "", "Next")).inner.clicked() {
            *page += 1;
            changed = true;
        }
    });
    changed
}

// =====================================================================================
// Data
// =====================================================================================

/// An 8 pt bar: track in the border colour, fill in `color`.
pub fn bar(ui: &mut Ui, frac: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), BAR_H), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, BAR_H / 2.0, BORDER);
        let f = frac.clamp(0.0, 1.0);
        if f > 0.0 {
            let w = (rect.width() * f).max(BAR_H);
            p.rect_filled(Rect::from_min_size(rect.min, egui::vec2(w, BAR_H)), BAR_H / 2.0, color);
        }
    }
    resp
}

/// A usage bar: label left, value right, then the bar. Accent below 80 %, amber from 80 %, red from 95 %.
pub fn usage(ui: &mut Ui, label: &str, frac: f32, value: &str) {
    text_row(ui, |ui| {
        ui.label(RichText::new(label).color(TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(dim(value));
        });
    });
    let r = bar(ui, frac, usage_color(frac));
    r.widget_info(|| WidgetInfo::labeled(WidgetType::ProgressIndicator, true, format!("{label}: {value}")));
    ui.add_space(S1);
}

/// A 100 pt line graph: 3 faint grid lines, 14 % area fill, current value top right,
/// time labels below. Shows "Collecting data" until there are enough samples.
pub struct LineGraph<'a> {
    pub title: &'a str,
    pub values: &'a [f32],
    pub max: f32,
    pub slots: usize,
    pub unit: &'a str,
    pub color: Color32,
    pub start_label: &'a str,
    pub height: f32,
}

impl<'a> LineGraph<'a> {
    pub fn new(title: &'a str, values: &'a [f32], max: f32, unit: &'a str, color: Color32) -> Self {
        Self { title, values, max, slots: 60, unit, color, start_label: "1 min ago", height: GRAPH_H }
    }
    pub fn slots(mut self, n: usize, start_label: &'a str) -> Self {
        self.slots = n.max(2);
        self.start_label = start_label;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let fmt = |v: f32| if self.max <= 1.0 { format!("{v:.2}{}", self.unit) } else { format!("{v:.0}{}", self.unit) };
        text_row(ui, |ui| {
            if !self.title.is_empty() {
                ui.label(muted(self.title));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(v) = self.values.last() {
                    ui.label(semibold(fmt(*v), 20.0).color(TEXT));
                }
            });
        });
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), self.height), Sense::hover());
        let painter = ui.painter_at(rect.expand(2.0));
        let grid = BORDER.gamma_multiply(0.7);
        for k in 1..=3 {
            let y = rect.top() + rect.height() * k as f32 / 4.0;
            painter.hline(rect.x_range(), y, Stroke::new(1.0_f32, grid));
        }
        let slots = self.slots.max(2);
        let shown: Vec<f32> = self.values.iter().rev().take(slots).rev().copied().collect();
        if shown.len() < 3 {
            painter.text(rect.center(), Align2::CENTER_CENTER, "Collecting data...", font(T_LABEL), MUTED);
        } else {
            let max = self.max.max(f32::EPSILON);
            let offset = slots - shown.len();
            let x_at = |slot: usize| rect.left() + rect.width() * slot as f32 / (slots - 1) as f32;
            let y_at = |v: f32| rect.bottom() - rect.height() * (v.clamp(0.0, max) / max);
            let pts: Vec<egui::Pos2> = shown.iter().enumerate().map(|(i, v)| egui::pos2(x_at(offset + i), y_at(*v))).collect();
            let fill = Color32::from_rgba_unmultiplied(self.color.r(), self.color.g(), self.color.b(), 36); // 14 %
            let mut mesh = egui::epaint::Mesh::default();
            for w in pts.windows(2) {
                let base = mesh.vertices.len() as u32;
                for pos in [w[0], w[1], egui::pos2(w[1].x, rect.bottom()), egui::pos2(w[0].x, rect.bottom())] {
                    mesh.colored_vertex(pos, fill);
                }
                mesh.add_triangle(base, base + 1, base + 2);
                mesh.add_triangle(base, base + 2, base + 3);
            }
            painter.add(egui::Shape::mesh(mesh));
            painter.add(egui::Shape::line(pts.clone(), Stroke::new(2.0_f32, self.color)));
            if let Some(pos) = resp.hover_pos() {
                let slot = (((pos.x - rect.left()) / rect.width()) * (slots - 1) as f32).round().clamp(0.0, (slots - 1) as f32) as usize;
                if slot >= offset {
                    let v = shown[slot - offset];
                    let x = x_at(slot);
                    painter.vline(x, rect.y_range(), Stroke::new(1.0_f32, MUTED.gamma_multiply(0.5)));
                    painter.circle_filled(egui::pos2(x, y_at(v)), 4.0, self.color);
                    let ago = slots - 1 - slot;
                    let when = if ago == 0 { "now".to_string() } else { format!("{ago} s ago") };
                    hover_note(&painter, rect, x, &format!("{}   {when}", fmt(v)));
                }
            }
        }
        text_row(ui, |ui| {
            ui.label(muted(self.start_label));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(muted("now")));
        });
        let summary = format!("{}: {}", self.title, self.values.last().map(|v| fmt(*v)).unwrap_or_else(|| "collecting data".into()));
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &summary));
        resp
    }
}

/// A small value box drawn inside a chart near `x` (for hover values).
pub fn hover_note(painter: &egui::Painter, area: Rect, x: f32, text: &str) {
    let galley = painter.layout_no_wrap(text.to_string(), font(T_LABEL), ON_TOOLTIP);
    let size = galley.size() + egui::vec2(16.0, 10.0);
    let mut left = x + 10.0;
    if left + size.x > area.right() {
        left = x - 10.0 - size.x;
    }
    let r = Rect::from_min_size(egui::pos2(left, area.top() + 4.0), size);
    painter.rect_filled(r, 6.0, TOOLTIP);
    painter.galley(r.min + egui::vec2(8.0, 5.0), galley, ON_TOOLTIP);
}

/// A donut showing one fraction, with the value in the middle. Hover shows label and value.
pub fn donut(ui: &mut Ui, frac: f32, center: &str, label: &str, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let w = size * 0.13;
        let r = size / 2.0 - w / 2.0;
        p.circle_stroke(c, r, Stroke::new(w, BORDER));
        let f = frac.clamp(0.0, 1.0);
        let n = (64.0 * f).ceil().max(2.0) as usize;
        let pts: Vec<egui::Pos2> = (0..=n)
            .map(|k| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * f * k as f32 / n as f32;
                c + egui::vec2(a.cos() * r, a.sin() * r)
            })
            .collect();
        if f > 0.0 {
            p.add(egui::Shape::line(pts, Stroke::new(w, color)));
        }
        p.text(c, Align2::CENTER_CENTER, center, font_semibold(size * 0.17), TEXT);
    }
    let text = format!("{label}: {center}");
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &text));
    resp.tip(text)
}

/// A bar chart with labels under the bars and the value on hover.
pub fn bar_chart(ui: &mut Ui, bars: &[(String, f32)], unit: &str, color: Color32, height: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height + 20.0), Sense::hover());
    let plot = Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.bottom() - 20.0));
    let max = bars.iter().map(|b| b.1).fold(0.0_f32, f32::max).max(f32::EPSILON);
    let n = bars.len().max(1) as f32;
    let slot = plot.width() / n;
    let bw = (slot * 0.6).min(28.0);
    let painter = ui.painter_at(rect.expand(2.0));
    painter.hline(plot.x_range(), plot.bottom(), Stroke::new(1.0_f32, BORDER));
    let hover = resp.hover_pos();
    for (i, (label, v)) in bars.iter().enumerate() {
        let cx = plot.left() + slot * (i as f32 + 0.5);
        let h = plot.height() * (v / max);
        let r = Rect::from_min_max(egui::pos2(cx - bw / 2.0, plot.bottom() - h), egui::pos2(cx + bw / 2.0, plot.bottom()));
        let hot = hover.is_some_and(|p| (p.x - cx).abs() <= slot / 2.0);
        painter.rect_filled(r, 3.0, if hot { ACCENT_HOVER } else { color });
        painter.text(egui::pos2(cx, plot.bottom() + 4.0), Align2::CENTER_TOP, label, font(T_LABEL), MUTED);
        if hot {
            hover_note(&painter, plot, cx, &format!("{label}: {v:.0}{unit}"));
        }
    }
    resp
}

/// A stat tile: label, big coloured number, unit.
pub fn stat_tile(ui: &mut Ui, width: f32, label: &str, value: &str, unit: &str, color: Color32) {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(width, 76.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, R_ROW, RAISED);
    let label = sentence_case(label);
    p.text(r.min + egui::vec2(S4, S3), Align2::LEFT_TOP, &label, font(T_LABEL), MUTED);
    let big = p.text(r.min + egui::vec2(S4, 30.0), Align2::LEFT_TOP, value, font_semibold(T_STAT), color);
    p.text(egui::pos2(big.right() + 6.0, big.bottom() - 6.0), Align2::LEFT_BOTTOM, unit, font(T_LABEL), MUTED);
    let t = format!("{label}: {value} {unit}");
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &t));
}

/// "MEMORY IN USE" becomes "Memory in use"; other text is unchanged.
pub fn sentence_case(s: &str) -> String {
    if s.chars().any(|c| c.is_lowercase()) || s.len() <= 3 {
        return s.to_string();
    }
    let lower = s.to_lowercase();
    let mut c = lower.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// A row of equally wide stat tiles: (label, value, unit, colour). Two rows when narrow.
pub fn tile_row(ui: &mut Ui, tiles: &[(&str, String, &str, Color32)]) {
    let gap = S3;
    let total = ui.available_width();
    let per_row = if tiles.len() > 2 && (total - gap * (tiles.len() as f32 - 1.0)) / tiles.len() as f32 <= 130.0 { tiles.len().div_ceil(2) } else { tiles.len().max(1) };
    let w = ((total - gap * (per_row as f32 - 1.0)) / per_row as f32).max(60.0);
    for chunk in tiles.chunks(per_row) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (label, value, unit, color) in chunk {
                stat_tile(ui, w, label, value, unit, *color);
            }
        });
    }
}

/// Muted key on the left, value on the right, thin dividers between rows. Empty values are skipped.
pub fn kv_list(ui: &mut Ui, rows: &[(&str, String)]) {
    let rows: Vec<&(&str, String)> = rows.iter().filter(|(_, v)| !v.trim().is_empty()).collect();
    for (i, (k, v)) in rows.iter().enumerate() {
        if i > 0 {
            divider(ui);
        }
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            ui.label(dim(*k));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(v.as_str()).color(TEXT)).wrap().selectable(true));
            });
        });
    }
}

/// A row with a summary and an arrow that opens to show details underneath.
pub fn expandable<R>(ui: &mut Ui, id: impl std::hash::Hash, summary: &str, default_open: bool, details: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    expandable_rich(ui, id, default_open, |ui| ui.label(RichText::new(summary).color(TEXT)), summary, details)
}

/// Like `expandable`, with a custom summary line (badges, numbers...). `name` is for screen readers.
pub fn expandable_rich<R>(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    default_open: bool,
    summary: impl FnOnce(&mut Ui) -> Response,
    name: &str,
    details: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let id = ui.make_persistent_id(id);
    let mut open = ui.data_mut(|d| *d.get_temp_mut_or(id, default_open));
    let frame = egui::Frame::none().fill(RAISED).rounding(R_CONTROL).inner_margin(egui::Margin::symmetric(S3, 0.0));
    let ir = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_H);
            ui.set_max_width(ui.available_width() - 28.0);
            summary(ui);
        });
    });
    let caret_at = egui::pos2(ir.response.rect.right() - S3, ir.response.rect.center().y);
    ui.painter().text(caret_at, Align2::RIGHT_CENTER, if open { ic::CARET_UP } else { ic::CARET_DOWN }, font(T_BODY), MUTED);
    let resp = ui.interact(ir.response.rect, id.with("hdr"), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::CollapsingHeader, true, open, name));
    if resp.hovered() {
        ui.painter().rect_stroke(ir.response.rect, R_CONTROL, Stroke::new(1.0_f32, BORDER_STRONG));
    }
    focus_ring(ui, &resp, ir.response.rect, R_CONTROL);
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    if open {
        let r = egui::Frame::none().inner_margin(egui::Margin { left: S3, right: S3, top: S1, bottom: S2 }).show(ui, |ui| details(ui)).inner;
        Some(r)
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OutputAction {
    None,
    Copied,
    SaveText,
    SaveHtml,
}

/// Monospace command output: selectable, scrolls, with Copy, Save as text and Save as web page.
/// Copy is handled here; the two saves are returned for the page to do.
pub fn command_output(ui: &mut Ui, id: &str, text: &str, max_height: f32) -> OutputAction {
    let mut act = OutputAction::None;
    egui::Frame::none().fill(OUTPUT).stroke(Stroke::new(1.0_f32, BORDER)).rounding(R_CONTROL).inner_margin(S3).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::both().id_salt(id).max_height(max_height).auto_shrink([false, true]).show(ui, |ui| {
            ui.add(egui::Label::new(mono(text).color(TEXT)).selectable(true).extend());
        });
    });
    ui.horizontal(|ui| {
        if btn(ui, ic::COPY, "Copy").clicked() {
            ui.ctx().copy_text(text.to_string());
            act = OutputAction::Copied;
        }
        if btn(ui, ic::FLOPPY_DISK, "Save as text").clicked() {
            act = OutputAction::SaveText;
        }
        if btn(ui, ic::GLOBE, "Save as web page").clicked() {
            act = OutputAction::SaveHtml;
        }
    });
    act
}

// =====================================================================================
// Feedback
// =====================================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Severity {
    /// Amber: worth checking.
    Check,
    /// Red: needs fixing.
    Fix,
}

/// A tinted issue row: title, one-line explanation, action on the right. Returns true when the action was clicked.
pub fn issue_row(ui: &mut Ui, sev: Severity, title: &str, explanation: &str, action: Option<&str>) -> bool {
    issue_inner(ui, sev, title, explanation, action, false)
}

/// The large version of an issue row, for the single most important problem on a page.
pub fn issue_banner(ui: &mut Ui, sev: Severity, title: &str, explanation: &str, action: Option<&str>) -> bool {
    issue_inner(ui, sev, title, explanation, action, true)
}

fn issue_inner(ui: &mut Ui, sev: Severity, title: &str, explanation: &str, action: Option<&str>, large: bool) -> bool {
    let (fill, border, kind, icon, ic_color) = match sev {
        Severity::Fix => (FIX_BANNER, FIX_BANNER_BORDER, Kind::Danger, ic::X_CIRCLE, FIX),
        Severity::Check => (WARN_BANNER, WARN_BANNER_BORDER, Kind::Secondary, ic::WARNING, WARN),
    };
    let kind = if large && sev == Severity::Check { Kind::Warn } else { kind };
    let mut clicked = false;
    let margin = if large { egui::Margin::same(CARD_PAD) } else { egui::Margin::symmetric(S4, S3) };
    egui::Frame::none().fill(fill).stroke(Stroke::new(1.0_f32, border)).rounding(if large { R_CARD } else { R_ROW }).inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let action_w = action.map(|a| ui.painter().layout_no_wrap(a.to_string(), font_semibold(T_BODY), TEXT).size().x + 2.0 * BUTTON_PAD_X + S3).unwrap_or(0.0);
            ui.label(RichText::new(icon).size(if large { 28.0 } else { T_ICON }).color(ic_color));
            ui.add_space(if large { S1 } else { 0.0 });
            ui.allocate_ui_with_layout(egui::vec2((ui.available_width() - action_w).max(120.0), 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(egui::Label::new(semibold(title, if large { T_CARD + 2.0 } else { T_BODY }).color(TEXT)).wrap());
                if !explanation.is_empty() {
                    ui.add(egui::Label::new(dim(explanation)).wrap());
                }
            });
            if let Some(a) = action {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clicked = button(ui, kind, "", a).clicked();
                });
            }
        });
    });
    ui.add_space(if large { GAP - ui.spacing().item_spacing.y } else { 0.0 });
    clicked
}

/// The "needs administrator rights" banner. Returns true when "Restart as admin" was clicked.
pub fn admin_banner(ui: &mut Ui, text: &str) -> bool {
    let mut clicked = false;
    egui::Frame::none().fill(WARN_BANNER).stroke(Stroke::new(1.0_f32, WARN_BANNER_BORDER)).rounding(R_ROW).inner_margin(egui::Margin::symmetric(S4, S3)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(ic::SHIELD_WARNING).size(T_ICON).color(WARN));
            ui.allocate_ui_with_layout(egui::vec2((ui.available_width() - 190.0).max(120.0), 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add(egui::Label::new(RichText::new(text).color(TEXT)).wrap());
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                clicked = button(ui, Kind::Warn, "", "Restart as admin").clicked();
            });
        });
    });
    ui.add_space(GAP - ui.spacing().item_spacing.y);
    clicked
}

/// The answer from a confirm dialog.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Confirm {
    Waiting,
    Cancel,
    Go,
}

/// A confirm dialog: names the exact item, says whether a backup is made, Cancel plus a danger button.
/// Escape cancels. Call every frame while it should be shown.
pub fn confirm_dialog(ctx: &egui::Context, id: &str, title: &str, body: &str, backup: &str, danger_label: &str) -> Confirm {
    confirm_dialog_with(ctx, id, title, body, backup, danger_label, |_| {})
}

/// Confirm dialog with extra content (a list of items, a checkbox) between the text and the buttons.
pub fn confirm_dialog_with(ctx: &egui::Context, id: &str, title: &str, body: &str, backup: &str, danger_label: &str, extra: impl FnOnce(&mut Ui)) -> Confirm {
    let mut out = Confirm::Waiting;
    let frame = egui::Frame::none().fill(RAISED).stroke(Stroke::new(1.0_f32, BORDER_STRONG)).rounding(R_ROW).inner_margin(S6).shadow(ctx.style().visuals.window_shadow);
    let m = egui::Modal::new(Id::new(id)).frame(frame).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
        ui.set_width(460.0_f32.min(ctx.screen_rect().width() - 80.0));
        ui.label(card_title(title));
        ui.add_space(S1);
        if !body.is_empty() {
            ui.add(egui::Label::new(RichText::new(body).color(TEXT)).wrap());
        }
        if !backup.is_empty() {
            ui.add(egui::Label::new(dim(backup)).wrap());
        }
        extra(ui);
        ui.add_space(S3);
        ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let go = danger(ui, "", danger_label);
            let cancel = btn(ui, "", "Cancel");
            if !ui.ctx().memory(|m| m.focused().is_some()) {
                cancel.request_focus();
            }
            if go.clicked() {
                out = Confirm::Go;
            }
            if cancel.clicked() {
                out = Confirm::Cancel;
            }
        }));
    });
    if m.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
        out = Confirm::Cancel;
    }
    out
}

/// A dialog with a title and any content. Returns true when it should close (Escape, or a
/// click outside it).
pub fn dialog(ctx: &egui::Context, id: &str, title: &str, width: f32, content: impl FnOnce(&mut Ui)) -> bool {
    let frame = egui::Frame::none().fill(RAISED).stroke(Stroke::new(1.0_f32, BORDER_STRONG)).rounding(R_ROW).inner_margin(S6).shadow(ctx.style().visuals.window_shadow);
    let m = egui::Modal::new(Id::new(id)).frame(frame).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
        ui.set_width(width.min(ctx.screen_rect().width() - 80.0));
        ui.label(card_title(title));
        ui.add_space(S1);
        content(ui);
    });
    m.should_close() || ctx.input(|i| i.key_pressed(Key::Escape))
}

/// One short message in the corner. See `show_toasts`.
#[derive(Clone, Debug)]
pub struct Toast {
    pub ok: bool,
    pub text: String,
    pub until: f64,
}

pub fn toast_row(ui: &mut Ui, ok: bool, text: &str) {
    egui::Frame::none().fill(RAISED).stroke(Stroke::new(1.0_f32, BORDER_STRONG)).rounding(R_ROW).inner_margin(egui::Margin::symmetric(S4, S3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let (icon, c) = if ok { (ic::CHECK, OK) } else { (ic::X, FIX) };
            ui.label(RichText::new(icon).size(T_ICON).color(c));
            ui.label(RichText::new(text).color(TEXT));
        });
    });
}

/// Draw the toasts that are still due, bottom right, above the status bar.
pub fn show_toasts(ctx: &egui::Context, toasts: &mut Vec<Toast>) {
    let now = ctx.input(|i| i.time);
    toasts.retain(|t| t.until > now);
    if toasts.is_empty() {
        return;
    }
    egui::Area::new(Id::new("toasts")).anchor(Align2::RIGHT_BOTTOM, egui::vec2(-S6, -56.0)).order(egui::Order::Foreground).interactable(false).show(ctx, |ui| {
        for t in toasts.iter() {
            toast_row(ui, t.ok, &t.text);
        }
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
}

/// Tooltips with a light fill and dark text.
pub trait Tip {
    fn tip(self, text: impl Into<String>) -> Response;
}

impl Tip for Response {
    fn tip(self, text: impl Into<String>) -> Response {
        let text = text.into();
        self.on_hover_ui(|ui| {
            let r = ui.max_rect().expand(ui.spacing().menu_margin.left);
            ui.painter().rect_filled(r, ui.visuals().menu_rounding, TOOLTIP);
            ui.add(egui::Label::new(RichText::new(text).color(ON_TOOLTIP).size(T_LABEL + 1.0)).wrap());
        })
    }
}

/// A 44 pt context-menu row with an optional shortcut on the right. Destructive rows are red.
pub fn menu_item(ui: &mut Ui, label: &str, shortcut: &str, destructive: bool) -> Response {
    let w = ui.available_width().max(220.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, CONTROL_H), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() || resp.has_focus() {
            p.rect_filled(rect, R_CONTROL, RAISED_HOVER);
        }
        p.text(rect.left_center() + egui::vec2(S3, 0.0), Align2::LEFT_CENTER, label, font(T_BODY), if destructive { DANGER } else { TEXT });
        if !shortcut.is_empty() {
            p.text(rect.right_center() - egui::vec2(S3, 0.0), Align2::RIGHT_CENTER, shortcut, font(T_LABEL), MUTED);
        }
    }
    if resp.clicked() {
        ui.close_menu();
    }
    resp
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Done,
    Running,
    Waiting,
    Failed,
}

/// A numbered list of fix steps with their state.
pub fn fix_steps(ui: &mut Ui, steps: &[(&str, Step)]) {
    for (i, (label, st)) in steps.iter().enumerate() {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
            let p = ui.painter();
            let c = r.center();
            let num = (i + 1).to_string();
            let (fill, glyph, gc, word) = match st {
                Step::Done => (OK_BG, ic::CHECK, OK, "Done"),
                Step::Running => (ACCENT, num.as_str(), ON_ACCENT, "Running"),
                Step::Waiting => (RAISED, num.as_str(), MUTED, "Waiting"),
                Step::Failed => (FIX_BG, ic::X, FIX, "Failed"),
            };
            p.circle_filled(c, 13.0, fill);
            p.text(c, Align2::CENTER_CENTER, glyph, font_semibold(T_LABEL + 1.0), gc);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(*label).color(TEXT));
                ui.label(muted(word).color(if *st == Step::Failed { FIX } else { MUTED }));
            });
        });
        ui.add_space(S1);
    }
}

/// A spinner with a message.
pub fn loading(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(18.0).color(ACCENT));
        ui.label(RichText::new(text).color(TEXT));
    });
}

/// Grey placeholder bars while content loads. They pulse unless motion is reduced.
pub fn skeleton(ui: &mut Ui, lines: usize) {
    let anim = ui.style().animation_time > 0.0;
    let t = ui.input(|i| i.time) as f32;
    let a = if anim { 0.75 + 0.25 * (t * 2.5).sin() } else { 1.0 };
    for k in 0..lines {
        let frac = [0.68, 0.52, 0.6, 0.45][k % 4];
        let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width() * frac, 12.0), Sense::hover());
        ui.painter().rect_filled(r, 6.0, RAISED.gamma_multiply(a));
        ui.add_space(S1);
    }
    if anim {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// What a tool shows before it has anything: dashed border, title, one sentence, optional button.
/// Returns true when the button was clicked.
pub fn empty_state(ui: &mut Ui, title: &str, text: &str, button_label: Option<&str>) -> bool {
    let mut clicked = false;
    let ir = egui::Frame::none().inner_margin(S6).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.label(semibold(title, T_BODY).color(TEXT));
            ui.add(egui::Label::new(dim(text)).wrap());
            if let Some(b) = button_label {
                ui.add_space(S2);
                clicked = primary(ui, "", b).clicked();
            }
        });
    });
    let r = ir.response.rect;
    let s = Stroke::new(1.0_f32, BORDER_STRONG);
    let rr = 10.0;
    let p = ui.painter();
    // Dashed straight edges; rounded corners drawn solid.
    for (a, b) in [
        (r.left_top() + egui::vec2(rr, 0.0), r.right_top() - egui::vec2(rr, 0.0)),
        (r.left_bottom() + egui::vec2(rr, 0.0), r.right_bottom() - egui::vec2(rr, 0.0)),
        (r.left_top() + egui::vec2(0.0, rr), r.left_bottom() - egui::vec2(0.0, rr)),
        (r.right_top() + egui::vec2(0.0, rr), r.right_bottom() - egui::vec2(0.0, rr)),
    ] {
        p.extend(egui::Shape::dashed_line(&[a, b], s, 5.0, 4.0));
    }
    for (c, a0) in [(r.left_top() + Vec2::splat(rr), 180.0_f32), (r.right_top() + egui::vec2(-rr, rr), 270.0), (r.right_bottom() - Vec2::splat(rr), 0.0), (r.left_bottom() + egui::vec2(rr, -rr), 90.0)] {
        let pts: Vec<egui::Pos2> = (0..=6).map(|k| {
            let a = (a0 + 15.0 * k as f32).to_radians();
            c + egui::vec2(a.cos() * rr, a.sin() * rr)
        }).collect();
        p.add(egui::Shape::line(pts, s));
    }
    clicked
}

// =====================================================================================
// Small helpers
// =====================================================================================

pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

