//! A sortable, filterable table with status chips. Click a column header to sort, click again
//! to reverse. Numbers sort as numbers (sizes, ports, PIDs), not as text.

use crate::theme;
use eframe::egui::{self, Color32};
use std::cmp::Ordering;

#[derive(Clone, Debug)]
pub enum SortKey {
    Num(f64),
    Str(String),
}

#[derive(Clone, Debug)]
pub struct Cell {
    pub text: String,
    pub key: SortKey,
    pub color: Option<Color32>,
    pub chip: bool,
    pub strong: bool,
    pub mono: bool,
}

impl Cell {
    pub fn text(s: impl Into<String>) -> Self {
        let text = s.into();
        Self { key: SortKey::Str(text.to_lowercase()), text, color: None, chip: false, strong: false, mono: false }
    }
    /// Shows `text`, sorts by `value`.
    pub fn num(value: f64, text: impl Into<String>) -> Self {
        Self { key: SortKey::Num(value), text: text.into(), color: None, chip: false, strong: false, mono: false }
    }
    /// A small coloured label. Sorts by its text.
    pub fn chip(s: impl Into<String>, color: Color32) -> Self {
        let mut c = Self::text(s);
        c.chip = true;
        c.color = Some(color);
        c
    }
    pub fn color(mut self, c: Color32) -> Self {
        self.color = Some(c);
        self
    }
    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
    /// Sort by something other than the visible text (for example a rank for status chips).
    pub fn sort_by(mut self, k: SortKey) -> Self {
        self.key = k;
        self
    }
}

#[derive(Clone)]
pub struct Col {
    pub title: std::borrow::Cow<'static, str>,
    /// Longer text is cut with "..." and shown in full on hover.
    pub max_chars: usize,
}

pub const fn col(title: &'static str) -> Col {
    Col { title: std::borrow::Cow::Borrowed(title), max_chars: 48 }
}
pub const fn col_w(title: &'static str, max_chars: usize) -> Col {
    Col { title: std::borrow::Cow::Borrowed(title), max_chars }
}
/// A column whose title is only known at run time.
pub fn col_owned(title: String, max_chars: usize) -> Col {
    Col { title: std::borrow::Cow::Owned(title), max_chars }
}

#[derive(Default, Clone)]
pub struct TableState {
    pub sort: Option<(usize, bool)>,
    pub filter: String,
}

pub fn cmp_keys(a: &SortKey, b: &SortKey) -> Ordering {
    match (a, b) {
        (SortKey::Num(x), SortKey::Num(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (SortKey::Str(x), SortKey::Str(y)) => x.cmp(y),
        (SortKey::Num(_), SortKey::Str(_)) => Ordering::Less,
        (SortKey::Str(_), SortKey::Num(_)) => Ordering::Greater,
    }
}

/// Apply the filter and sort to rows; returns the indices to show, in order.
pub fn arrange(rows: &[Vec<Cell>], st: &TableState) -> Vec<usize> {
    let f = st.filter.trim().to_lowercase();
    let mut idx: Vec<usize> = (0..rows.len())
        .filter(|&i| f.is_empty() || rows[i].iter().any(|c| c.text.to_lowercase().contains(&f)))
        .collect();
    if let Some((col, asc)) = st.sort {
        idx.sort_by(|&a, &b| {
            let (ka, kb) = (rows[a].get(col).map(|c| &c.key), rows[b].get(col).map(|c| &c.key));
            let o = match (ka, kb) {
                (Some(x), Some(y)) => cmp_keys(x, y),
                _ => Ordering::Equal,
            };
            if asc { o } else { o.reverse() }
        });
    }
    idx
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}...", s.chars().take(max.saturating_sub(3)).collect::<String>())
    }
}

/// Draw the table: full width, 44 pt rows, muted header, thin dividers, sortable columns,
/// numbers right-aligned, long text cut with the full value on hover. Right-click a row to copy it.
/// `show_filter` adds a filter box above it.
pub fn data_table(ui: &mut egui::Ui, id: &str, st: &mut TableState, cols: &[Col], rows: &[Vec<Cell>], show_filter: bool) {
    use crate::widgets::{self, Tip};
    use theme::{font, font_mono, font_semibold, S3, T_BODY, T_LABEL, T_MONO};
    const MAX_ROWS: usize = 1500;
    if show_filter {
        ui.horizontal(|ui| {
            widgets::input_w(ui, &mut st.filter, &format!("{}  Filter rows", egui_phosphor::regular::FUNNEL), "Filter the table", 280.0);
            if !st.filter.is_empty() && widgets::icon_button(ui, egui_phosphor::regular::X, "Clear filter").clicked() {
                st.filter.clear();
            }
        });
    }
    let order = arrange(rows, st);
    let painter = ui.painter().clone();
    let measure = |t: &str, f: egui::FontId| painter.layout_no_wrap(t.to_string(), f, Color32::WHITE).size().x;
    let mut widths: Vec<f32> = cols.iter().map(|c| measure(&c.title, font_semibold(T_LABEL)) + 18.0).collect();
    let mut numeric = vec![true; cols.len()];
    for &ri in order.iter().take(300) {
        for (ci, cell) in rows[ri].iter().enumerate().take(cols.len()) {
            let shown = shorten(&cell.text, cols[ci].max_chars);
            let w = if cell.chip {
                let (icon, word) = widgets::status_words(&shown, cell.color.unwrap_or(theme::MUTED));
                widgets::pill_width(&painter, icon, &word)
            } else if cell.mono {
                measure(&shown, font_mono(T_MONO))
            } else {
                measure(&shown, font(T_BODY))
            };
            widths[ci] = widths[ci].max(w);
            if !matches!(cell.key, SortKey::Num(_)) || cell.chip {
                numeric[ci] = false;
            }
        }
    }
    if rows.is_empty() {
        numeric.iter_mut().for_each(|n| *n = false);
    }
    for w in widths.iter_mut() {
        *w += 2.0 * S3;
    }
    let avail = ui.available_width();
    let total: f32 = widths.iter().sum();
    if total < avail && total > 0.0 {
        // Full width: share the spare room among the text columns.
        let text_total: f32 = widths.iter().zip(&numeric).filter(|(_, n)| !**n).map(|(w, _)| *w).sum();
        let extra = avail - total;
        for (w, n) in widths.iter_mut().zip(&numeric) {
            if text_total > 0.0 {
                if !*n {
                    *w += extra * (*w / text_total);
                }
            } else {
                *w += extra / cols.len() as f32;
            }
        }
    }
    let total: f32 = widths.iter().sum::<f32>().max(avail.min(200.0));
    let base_id = ui.make_persistent_id(id);
    egui::ScrollArea::horizontal().id_salt(("scroll", id)).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        // Header
        let (hr, _) = ui.allocate_exact_size(egui::vec2(total, 36.0), egui::Sense::hover());
        let mut x = hr.left();
        for (i, c) in cols.iter().enumerate() {
            let cr = egui::Rect::from_min_size(egui::pos2(x, hr.top()), egui::vec2(widths[i], hr.height()));
            x += widths[i];
            let resp = ui.interact(cr, base_id.with(("h", i)), egui::Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Sort by {}", c.title)));
            let active = matches!(st.sort, Some((sc, _)) if sc == i);
            let arrow = match st.sort {
                Some((sc, true)) if sc == i => egui_phosphor::regular::CARET_UP,
                Some((sc, false)) if sc == i => egui_phosphor::regular::CARET_DOWN,
                _ => "",
            };
            let color = if active { theme::LINK } else if resp.hovered() { theme::TEXT } else { theme::MUTED };
            let text = format!("{}{}{}", c.title, if arrow.is_empty() { "" } else { " " }, arrow);
            let (pos, align) = if numeric[i] { (cr.right_center() - egui::vec2(S3, 0.0), egui::Align2::RIGHT_CENTER) } else { (cr.left_center() + egui::vec2(S3, 0.0), egui::Align2::LEFT_CENTER) };
            ui.painter_at(cr).text(pos, align, text, font_semibold(T_LABEL), color);
            if resp.has_focus() {
                ui.painter().rect_stroke(cr.shrink(1.0), 4.0, egui::Stroke::new(theme::FOCUS_W, theme::ACCENT));
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                st.sort = match st.sort {
                    Some((sc, true)) if sc == i => Some((i, false)),
                    Some((sc, false)) if sc == i => None,
                    _ => Some((i, true)),
                };
            }
        }
        ui.painter().hline(hr.x_range(), hr.bottom(), egui::Stroke::new(1.0_f32, theme::BORDER));
        for &ri in order.iter().take(MAX_ROWS) {
            // Clickable for the right-click menu, but not a Tab stop (tables can have hundreds of rows).
            let (rr, resp) = ui.allocate_exact_size(egui::vec2(total, theme::CONTROL_H), egui::Sense { click: true, drag: false, focusable: false });
            if !ui.is_rect_visible(rr) {
                continue;
            }
            let row = &rows[ri];
            if resp.hovered() {
                ui.painter().rect_filled(rr, 0.0, theme::RAISED.gamma_multiply(0.6));
            }
            let mut x = rr.left();
            for (ci, cell) in row.iter().enumerate().take(cols.len()) {
                let cr = egui::Rect::from_min_size(egui::pos2(x, rr.top()), egui::vec2(widths[ci], rr.height()));
                x += widths[ci];
                let shown = shorten(&cell.text, cols[ci].max_chars);
                let p = ui.painter_at(cr.shrink2(egui::vec2(2.0, 0.0)));
                if cell.chip {
                    let fg = cell.color.unwrap_or(theme::MUTED);
                    let (icon, word) = widgets::status_words(&shown, fg);
                    widgets::paint_pill(&p, cr.left_center() + egui::vec2(S3, 0.0), icon, &word, fg, widgets::bg_for(fg));
                } else {
                    let f = if cell.mono { font_mono(T_MONO) } else if cell.strong { font_semibold(T_BODY) } else { font(T_BODY) };
                    let color = cell.color.unwrap_or(theme::TEXT);
                    let (pos, align) = if numeric[ci] { (cr.right_center() - egui::vec2(S3, 0.0), egui::Align2::RIGHT_CENTER) } else { (cr.left_center() + egui::vec2(S3, 0.0), egui::Align2::LEFT_CENTER) };
                    p.text(pos, align, &shown, f, color);
                }
                if shown != cell.text && resp.hover_pos().is_some_and(|h| cr.contains(h)) {
                    ui.interact(cr, base_id.with(("c", ri, ci)), egui::Sense::hover()).tip(cell.text.clone());
                }
            }
            ui.painter().hline(rr.x_range(), rr.bottom(), egui::Stroke::new(1.0_f32, theme::BORDER));
            let line = row.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join("\t");
            resp.context_menu(|ui| {
                if widgets::menu_item(ui, "Copy row", "", false).clicked() {
                    ui.ctx().copy_text(line.clone());
                }
                if let Some(first) = row.first() {
                    if widgets::menu_item(ui, &format!("Copy \"{}\"", widgets::truncate(&first.text, 28)), "", false).clicked() {
                        ui.ctx().copy_text(first.text.clone());
                    }
                }
            });
        }
    });
    ui.add_space(theme::S2);
    if order.len() > MAX_ROWS {
        ui.label(theme::muted(format!("Showing the first {MAX_ROWS} of {} rows. Use the filter to narrow it down.", order.len())));
    } else if show_filter && order.len() != rows.len() {
        ui.label(theme::muted(format!("{} of {} rows match.", order.len(), rows.len())));
    }
}

/// `data_table` that keeps its sort and filter in egui's memory (for tables drawn where the
/// page's own state cannot be borrowed).
pub fn data_table_mem(ui: &mut egui::Ui, id: &str, cols: &[Col], rows: &[Vec<Cell>], show_filter: bool) {
    let key = egui::Id::new(("table-state", id));
    let mut st: TableState = ui.data_mut(|d| d.get_temp::<TableState>(key)).unwrap_or_default();
    data_table(ui, id, &mut st, cols, rows, show_filter);
    ui.data_mut(|d| d.insert_temp(key, st));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Vec<Cell>> {
        vec![
            vec![Cell::text("beta"), Cell::num(100.0, "100 MB")],
            vec![Cell::text("Alpha"), Cell::num(9.0, "9 MB")],
            vec![Cell::text("gamma"), Cell::num(2048.0, "2 GB")],
        ]
    }

    #[test]
    fn numbers_sort_as_numbers() {
        let st = TableState { sort: Some((1, true)), filter: String::new() };
        assert_eq!(arrange(&rows(), &st), vec![1, 0, 2]);
        let st = TableState { sort: Some((1, false)), filter: String::new() };
        assert_eq!(arrange(&rows(), &st), vec![2, 0, 1]);
    }

    #[test]
    fn text_sorts_case_insensitively() {
        let st = TableState { sort: Some((0, true)), filter: String::new() };
        assert_eq!(arrange(&rows(), &st), vec![1, 0, 2]);
    }

    #[test]
    fn filter_matches_any_cell() {
        let st = TableState { sort: None, filter: "gb".into() };
        assert_eq!(arrange(&rows(), &st), vec![2]);
        let st = TableState { sort: None, filter: "ALPHA".into() };
        assert_eq!(arrange(&rows(), &st), vec![1]);
    }

    #[test]
    fn unsorted_keeps_original_order() {
        assert_eq!(arrange(&rows(), &TableState::default()), vec![0, 1, 2]);
    }

    #[test]
    fn long_text_is_shortened() {
        assert_eq!(shorten("abcdef", 6), "abcdef");
        assert_eq!(shorten("abcdefgh", 6), "abc...");
    }
}
