//! A sortable, filterable table with status chips. Click a column header to sort, click again
//! to reverse. Numbers sort as numbers (sizes, ports, PIDs), not as text.

use crate::theme;
use eframe::egui::{self, Color32, RichText};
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

#[derive(Clone, Copy)]
pub struct Col {
    pub title: &'static str,
    /// Longer text is cut with "..." and shown in full on hover.
    pub max_chars: usize,
}

pub const fn col(title: &'static str) -> Col {
    Col { title, max_chars: 48 }
}
pub const fn col_w(title: &'static str, max_chars: usize) -> Col {
    Col { title, max_chars }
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

/// Draw the table. `show_filter` adds a filter box above it.
pub fn data_table(ui: &mut egui::Ui, id: &str, st: &mut TableState, cols: &[Col], rows: &[Vec<Cell>], show_filter: bool) {
    const MAX_ROWS: usize = 1500;
    if show_filter {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(egui_phosphor::regular::FUNNEL).color(theme::MUTED));
            crate::theme::named(ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text("Filter...").desired_width(220.0)), "Filter the table");
            if !st.filter.is_empty() && crate::theme::icon_button(ui, egui_phosphor::regular::X, "Clear filter").clicked() {
                st.filter.clear();
            }
        });
        ui.add_space(4.0);
    }
    let order = arrange(rows, st);
    egui::ScrollArea::horizontal().id_salt(("scroll", id)).auto_shrink([false, true]).show(ui, |ui| {
    egui::Grid::new(id).striped(true).num_columns(cols.len()).spacing([18.0, 6.0]).show(ui, |ui| {
        for (i, c) in cols.iter().enumerate() {
            let arrow = match st.sort {
                Some((sc, true)) if sc == i => format!(" {}", egui_phosphor::regular::CARET_UP),
                Some((sc, false)) if sc == i => format!(" {}", egui_phosphor::regular::CARET_DOWN),
                _ => String::new(),
            };
            let active = matches!(st.sort, Some((sc, _)) if sc == i);
            let text = RichText::new(format!("{}{}", c.title, arrow)).strong().color(if active { theme::ACCENT } else { theme::MUTED });
            let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Sort by {}", c.title)));
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                st.sort = match st.sort {
                    Some((sc, true)) if sc == i => Some((i, false)),
                    Some((sc, false)) if sc == i => None,
                    _ => Some((i, true)),
                };
            }
        }
        ui.end_row();
        for &ri in order.iter().take(MAX_ROWS) {
            for (ci, cell) in rows[ri].iter().enumerate() {
                let max = cols.get(ci).map(|c| c.max_chars).unwrap_or(48);
                let shown = shorten(&cell.text, max);
                let resp = if cell.chip {
                    let color = cell.color.unwrap_or(theme::MUTED);
                    egui::Frame::none()
                        .fill(color.gamma_multiply(0.18))
                        .rounding(egui::Rounding::same(4.0))
                        .inner_margin(egui::Margin::symmetric(7.0, 1.0))
                        .show(ui, |ui| ui.label(RichText::new(&shown).small().strong().color(color)))
                        .response
                } else {
                    let mut t = RichText::new(&shown);
                    if let Some(c) = cell.color {
                        t = t.color(c);
                    }
                    if cell.strong {
                        t = t.strong();
                    }
                    if cell.mono {
                        t = t.monospace();
                    }
                    ui.label(t)
                };
                if shown != cell.text {
                    resp.on_hover_text(&cell.text);
                }
            }
            ui.end_row();
        }
    });
    });
    if order.len() > MAX_ROWS {
        ui.label(theme::muted(format!("Showing the first {MAX_ROWS} of {} rows. Use the filter to narrow it down.", order.len())));
    } else if show_filter && order.len() != rows.len() {
        ui.label(theme::muted(format!("{} of {} rows match.", order.len(), rows.len())));
    }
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
