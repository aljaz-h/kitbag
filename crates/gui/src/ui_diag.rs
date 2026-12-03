//! Troubleshooting pages: the generic report renderer for `kitbag_core::diag` tools, plus
//! snapshots, the customer summary, notes, offline help, the toolbox and vetted scripts.

use crate::pages::Page;
use crate::{theme, App, Msg};
use eframe::egui::{self, RichText};
use egui_phosphor::regular as ic;
use kitbag_core::diag::{self, Severity, ToolReport};
use kitbag_core::{audit, help, scriptrunner, snapshot, store, summary, timefmt, toolbox};

/// What the user asked for while looking at a report.
#[derive(Default)]
pub struct Nav {
    pub guide: Option<&'static str>,
    pub page: Option<&'static str>,
}


/// The tool a standalone page runs.
pub fn page_tool(page: Page) -> Option<&'static str> {
    Some(match page {
        Page::DiagSlow => "slow",
        Page::DiagCrashes => "crashes",
        Page::DiagReliability => "reliability",
        Page::DiagUpdate => "winupdate",
        Page::NetSpeed => "speed",
        Page::DiagStress => "stress",
        Page::DiagMemory => "memdiag",
        Page::DiagSoft => "softissues",
        Page::DiagProcs => "procsig",
        _ => return None,
    })
}

/// Tools shown as an extra panel under an existing page.
pub fn embedded_tool(page: Page) -> Option<&'static str> {
    Some(match page {
        Page::SysDevices => "drivers",
        Page::NetDoctor => "connect",
        Page::SysPrinters => "printports",
        Page::NetWifi => "wifimon",
        Page::DiskSmart | Page::SysBattery => "trends",
        _ => return None,
    })
}

fn sev_badge(ui: &mut egui::Ui, s: Severity, width: f32) {
    use crate::widgets::{self as w, Status};
    match s {
        Severity::Bad => {
            w::badge_slot(ui, Status::Fix, width);
        }
        Severity::Warn => {
            w::badge_slot(ui, Status::Check, width);
        }
        Severity::Unknown => {
            w::badge_slot(ui, Status::NotChecked, width);
        }
        Severity::Ok => {
            w::badge_slot(ui, Status::Ok, width);
        }
        Severity::Info => {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::hover());
            w::paint_pill(ui.painter(), rect.left_center(), ic::INFO, "Info", theme::LINK, theme::SELECTED);
        }
    }
}

/// Draw one report: summary, findings, tables, graphs and notes.
pub fn render_report(ui: &mut egui::Ui, r: &ToolReport, id: &str) -> Nav {
    use crate::widgets as w;
    let mut nav = Nav::default();
    if !r.summary.is_empty() {
        let worst = r.worst();
        match worst {
            Severity::Bad => {
                w::issue_banner(ui, w::Severity::Fix, &r.summary, "", None);
            }
            Severity::Warn => {
                w::issue_banner(ui, w::Severity::Check, &r.summary, "", None);
            }
            _ => w::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    sev_badge(ui, worst, 104.0);
                    ui.label(theme::semibold(&r.summary, theme::T_BODY).color(theme::TEXT));
                });
            }),
        }
    }
    if !r.findings.is_empty() {
        w::card_titled(ui, "Findings", |ui| {
            w::rows(ui, &r.findings, |ui, _, f| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.add_space(1.0);
                        sev_badge(ui, f.severity, 104.0);
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(egui::Label::new(theme::semibold(&f.title, theme::T_BODY).color(theme::TEXT)).wrap());
                        if !f.detail.is_empty() {
                            ui.add(egui::Label::new(RichText::new(&f.detail).color(theme::TEXT)).wrap());
                        }
                        if let Some(a) = &f.advice {
                            ui.add(egui::Label::new(theme::dim(format!("{}  {a}", ic::LIGHTBULB))).wrap());
                        }
                        if f.guide.is_some() || f.page.is_some() {
                            ui.horizontal_wrapped(|ui| {
                                if let Some(g) = f.guide {
                                    let title = help::find(g).map(|g| g.title).unwrap_or("guide");
                                    if w::button_compact(ui, w::Kind::Ghost, ic::BOOK_OPEN, &format!("Guide: {title}")).clicked() {
                                        nav.guide = Some(g);
                                    }
                                }
                                if let Some(p) = f.page {
                                    if let Some(page) = Page::from_id(p) {
                                        if w::button_compact(ui, w::Kind::Ghost, ic::ARROW_SQUARE_OUT, &format!("Open {}", page.title())).clicked() {
                                            nav.page = Some(p);
                                        }
                                    }
                                }
                            });
                        }
                    });
                });
            });
        });
    }
    for (ti, t) in r.tables.iter().enumerate() {
        let cols: Vec<crate::table::Col> = t.columns.iter().map(|c| crate::table::col_owned(c.clone(), 60)).collect();
        let rows: Vec<Vec<crate::table::Cell>> = t
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| {
                        // Numbers (with an optional unit) sort as numbers and sit on the right.
                        let lead: String = cell.trim().chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
                        match lead.parse::<f64>() {
                            Ok(n) if !lead.is_empty() && cell.trim().len() - lead.len() <= 4 => crate::table::Cell::num(n, cell.clone()),
                            _ => crate::table::Cell::text(cell.clone()),
                        }
                    })
                    .collect()
            })
            .collect();
        w::card_titled(ui, &t.title, |ui| {
            crate::table::data_table_mem(ui, &format!("{id}-table-{ti}"), &cols, &rows, rows.len() > 15);
        });
    }
    for s in &r.series {
        if s.values.is_empty() {
            continue;
        }
        w::card_titled(ui, &s.name, |ui| {
            let max = if s.max > 0.0 { s.max } else { s.values.iter().cloned().fold(1.0_f32, f32::max) * 1.1 };
            w::LineGraph::new("", &s.values, max, &s.unit, theme::ACCENT).slots(s.values.len().max(2), "start").show(ui);
        });
    }
    if !r.notes.is_empty() {
        w::card(ui, |ui| {
            for n in &r.notes {
                ui.add(egui::Label::new(theme::muted(n)).wrap());
            }
        });
    }
    nav
}

impl App {
    fn apply_nav(&mut self, nav: Nav) {
        if let Some(g) = nav.guide {
            self.help_sel = Some(g);
            self.go(Page::Help);
        } else if let Some(p) = nav.page.and_then(Page::from_id) {
            self.go(p);
        }
    }

    pub(crate) fn start_tool(&mut self, ctx: &egui::Context, id: &'static str) {
        let title = diag::find(id).map(|t| t.title).unwrap_or("Tool");
        self.tool_reports.remove(id);
        self.spawn(ctx, title, move |p| Msg::Tool(id, diag::run(id, p)));
    }

    /// Run button, hints and the result of one tool. `embedded` panels sit under another page,
    /// so their button is secondary (one primary button per view).
    pub(crate) fn tool_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, id: &'static str, embedded: bool) {
        use crate::widgets as w;
        let Some(tool) = diag::find(id) else {
            crate::ui_win::error_card(ui, &format!("Unknown tool: {id}"));
            return;
        };
        w::card(ui, |ui| {
            if embedded {
                ui.label(theme::card_title(tool.title));
                ui.add(egui::Label::new(theme::dim(tool.blurb)).wrap());
            }
            ui.horizontal_wrapped(|ui| {
                let label = if embedded { format!("Run: {}", tool.title) } else { "Run".to_string() };
                let clicked = if embedded { self.run_button_secondary(ui, &label) } else { self.run_button(ui, &format!("Run: {}", tool.title)) };
                if clicked {
                    self.start_tool(ctx, id);
                }
                w::pill_row(ui, |ui| {
                    if tool.network {
                        w::pill(ui, ic::GLOBE, "Uses the internet", theme::MUTED, theme::NEUTRAL_BG);
                    }
                    if tool.slow {
                        w::pill(ui, ic::TIMER, "Takes a while, can be cancelled", theme::MUTED, theme::NEUTRAL_BG);
                    }
                    if tool.admin && !self.is_admin && cfg!(windows) {
                        w::pill(ui, ic::SHIELD_STAR, "Fuller answers as administrator", theme::WARN, theme::WARN_BG);
                    }
                });
            });
            if self.busy && self.job_name == tool.title {
                w::loading(ui, "Working...");
                w::skeleton(ui, 3);
            }
        });
        let nav = match self.tool_reports.get(id) {
            Some(Err(e)) => {
                crate::ui_win::error_card(ui, e);
                Nav::default()
            }
            Some(Ok(r)) => render_report(ui, r, id),
            None => Nav::default(),
        };
        self.apply_nav(nav);
    }

    /// Called for every page: tool pages and the extra panels under older pages.
    pub(crate) fn diag_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> bool {
        use crate::widgets as w;
        let page = self.page;
        if let Some(id) = page_tool(page) {
            if page == Page::DiagMemory {
                let read_only = self.read_only_notice(ui);
                w::card(ui, |ui| {
                    ui.add(egui::Label::new(theme::dim("Windows Memory Diagnostic restarts the PC to test memory; it asks you before it does. Results appear here after the restart.")).wrap());
                    if ui.add_enabled_ui(!read_only, |ui| w::btn(ui, ic::MEMORY, "Open Windows Memory Diagnostic")).inner.clicked() {
                        self.page_note = Some(match kitbag_core::memdiag::launch() {
                            Ok(()) => "Opened Windows Memory Diagnostic.".to_string(),
                            Err(e) => e,
                        });
                    }
                    if let Some(n) = &self.page_note {
                        ui.label(theme::muted(n.clone()));
                    }
                });
            }
            self.tool_panel(ui, ctx, id, false);
            return true;
        }
        match page {
            Page::Snapshots => self.ui_snapshots(ui, ctx),
            Page::CustomerSummary => self.ui_summary(ui, ctx),
            Page::Notes => self.ui_notes(ui),
            Page::Help => self.ui_help(ui, ctx),
            Page::Toolbox => self.ui_toolbox(ui, ctx),
            _ => return false,
        }
        true
    }

    /// Extra panel under an existing page.
    pub(crate) fn diag_embedded(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if let Some(id) = embedded_tool(self.page) {
            self.tool_panel(ui, ctx, id, true);
        }
    }

    // ------------------------------------------------------------ snapshots

    fn ui_snapshots(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::widgets as w;
        w::card(ui, |ui| {
            ui.add(egui::Label::new(theme::dim("Save the state of this PC, change something, save again, then compare: it lists what was added, removed or changed. Snapshots are kept on this stick under this PC's name.")).wrap());
            w::field_label(ui, "Label");
            ui.horizontal(|ui| {
                w::input_w(ui, &mut self.snap_label, "before, after, ...", "Snapshot label", 260.0);
                if ui.add_enabled_ui(!self.busy, |ui| w::primary(ui, ic::CAMERA, "Take snapshot")).inner.clicked() {
                    let label = if self.snap_label.trim().is_empty() { "snapshot".to_string() } else { self.snap_label.trim().to_string() };
                    self.spawn(ctx, "Taking snapshot", move |_| {
                        let s = snapshot::take(&label);
                        Msg::Snap(snapshot::save(&s).map(|p| (s, p)))
                    });
                }
            });
            if let Some(m) = &self.snap_msg {
                ui.label(theme::muted(m.clone()));
            }
        });
        if !self.snap_loaded {
            self.snap_list = snapshot::list();
            self.snap_loaded = true;
        }
        if self.snap_list.is_empty() {
            crate::charts::empty_state(ui, ic::CAMERA, "No snapshots yet", "Take one now, make your change, and take a second.");
            return;
        }
        w::card_titled(ui, "Compare", |ui| {
            let names: Vec<String> = self.snap_list.iter().map(|(l, t, _)| format!("{l}  ({t})")).collect();
            let opts: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
            w::pair(
                ui,
                |ui| {
                    w::field_label(ui, "Earlier");
                    w::dropdown(ui, "snap-a", &mut self.snap_a, &opts, ui.available_width());
                },
                |ui| {
                    w::field_label(ui, "Later");
                    w::dropdown(ui, "snap-b", &mut self.snap_b, &opts, ui.available_width());
                },
            );
            ui.horizontal(|ui| {
                if w::btn(ui, ic::GIT_DIFF, "Compare").clicked() {
                    let a = self.snap_list.get(self.snap_a).map(|x| x.2.clone());
                    let b = self.snap_list.get(self.snap_b).map(|x| x.2.clone());
                    self.snap_diff = Some(match (a, b) {
                        (Some(a), Some(b)) => snapshot::load(&a).and_then(|a| {
                            snapshot::load(&b).map(|b| {
                                // Always compare older -> newer, whatever order they were picked in.
                                if a.unix <= b.unix { snapshot::diff(&a, &b) } else { snapshot::diff(&b, &a) }.to_report()
                            })
                        }),
                        _ => Err("Pick two snapshots.".into()),
                    });
                }
                if w::ghost(ui, ic::FOLDER_OPEN, "Show snapshot folder").clicked() {
                    kitbag_core::platform::open_in_explorer(&store::snapshot_dir_in(&store::machine_dir()));
                }
            });
        });
        match &self.snap_diff {
            Some(Err(e)) => crate::ui_win::error_card(ui, e),
            Some(Ok(r)) => {
                let r = r.clone();
                render_report(ui, &r, "snapdiff");
            }
            None => {}
        }
    }

    // ------------------------------------------------------------ customer summary

    fn ui_summary(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::widgets as w;
        let (running, report) = self.health_snapshot();
        let mut tech_changed = false;
        w::card(ui, |ui| {
            ui.add(egui::Label::new(theme::dim("A plain-language summary for the person whose PC this is: what was checked, what was found, what was done (from the audit log, last 12 hours) and your notes. Save or copy it from the bar at the bottom.")).wrap());
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled_ui(!running, |ui| w::primary(ui, ic::ARROWS_CLOCKWISE, "Check again and rebuild")).inner.clicked() {
                    self.summary_text.clear();
                    self.start_health_check(ctx);
                }
                if w::btn(ui, ic::ARROW_CLOCKWISE, "Rebuild").clicked() {
                    self.summary_text.clear();
                }
                tech_changed = w::checkbox(ui, &mut self.summary_technical, "Include technical details").changed();
            });
            if running {
                w::loading(ui, "Checking this PC...");
            }
        });
        if tech_changed {
            self.summary_text.clear();
        }
        let Some(report) = report else {
            if !running {
                self.start_health_check(ctx);
            }
            return;
        };
        if self.summary_text.is_empty() {
            let now = timefmt::now_unix();
            let window = 12 * 3600;
            let entries = audit::read_recent(&audit::audit_file(), 500);
            let actions = summary::relevant_actions(&entries, now, window, &audit::machine_name());
            let notes: Vec<store::Note> = store::notes().into_iter().filter(|n| n.unix + window >= now).collect();
            let technical = if self.summary_technical { report.to_text() } else { String::new() };
            self.summary_text = summary::build(&report, &actions, &notes, &technical);
        }
        w::card_titled(ui, "Summary", |ui| {
            egui::Frame::none().fill(theme::OUTPUT).stroke(egui::Stroke::new(1.0_f32, theme::BORDER)).rounding(theme::R_CONTROL).inner_margin(theme::S4).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&self.summary_text).color(theme::TEXT)).selectable(true).wrap());
                });
            });
        });
    }

    // ------------------------------------------------------------ notes

    fn ui_notes(&mut self, ui: &mut egui::Ui) {
        use crate::widgets as w;
        w::card(ui, |ui| {
            w::field_label(ui, &format!("Notes for this PC ({})", store::hostname()));
            w::notes(ui, &mut self.note_input, "What you found, what you changed, what to watch...", 3, "Note text");
            ui.label(theme::muted("Notes are saved on this stick for this PC. They show up in the customer summary and next time you plug in here."));
            if ui.add_enabled_ui(!self.note_input.trim().is_empty(), |ui| w::primary(ui, ic::NOTE_PENCIL, "Add note")).inner.clicked() {
                self.note_msg = Some(match store::add_note(self.note_input.trim()) {
                    Ok(_) => {
                        self.note_input.clear();
                        self.notes_cache = None;
                        self.summary_text.clear();
                        "Saved.".to_string()
                    }
                    Err(e) => e,
                });
            }
            if let Some(m) = &self.note_msg {
                ui.label(theme::muted(m.clone()));
            }
        });
        if self.notes_cache.is_none() {
            self.notes_cache = Some(store::notes());
        }
        let notes = self.notes_cache.clone().unwrap_or_default();
        if notes.is_empty() {
            crate::charts::empty_state(ui, ic::NOTE_PENCIL, "No notes for this PC yet", "Add one above.");
            return;
        }
        let rev: Vec<&store::Note> = notes.iter().rev().collect();
        w::card_titled(ui, "Earlier notes", |ui| {
            w::rows(ui, &rev, |ui, _, n| {
                ui.label(theme::muted(n.time.clone()));
                ui.add(egui::Label::new(RichText::new(&n.text).color(theme::TEXT)).wrap().selectable(true));
            });
        });
    }

    // ------------------------------------------------------------ help

    fn ui_help(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
        use crate::widgets as w;
        w::card(ui, |ui| {
            w::search(ui, &mut self.help_query, "Describe the problem: slow, blue screen, printer, wifi...", "Describe the problem");
        });
        let guides: Vec<&'static help::Guide> = if self.help_query.trim().is_empty() { help::GUIDES.iter().collect() } else { help::search(&self.help_query) };
        if guides.is_empty() {
            crate::charts::empty_state(ui, ic::BOOK_OPEN, "No guide matches", "Try one or two simple words.");
        }
        if !guides.is_empty() {
            w::card_titled(ui, "Guides", |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(theme::S2, theme::S2);
                    for g in &guides {
                        if w::filter_chip(ui, self.help_sel == Some(g.id), g.title).clicked() {
                            self.help_sel = Some(g.id);
                        }
                    }
                });
            });
        }
        let Some(g) = self.help_sel.and_then(help::find) else {
            return;
        };
        let mut goto: Option<Page> = None;
        w::card(ui, |ui| {
            ui.label(theme::semibold(g.title, theme::T_CARD + 2.0).color(theme::TEXT));
            ui.add(egui::Label::new(RichText::new(g.summary).color(theme::TEXT)).wrap());
            ui.add_space(theme::S2);
            for (i, s) in g.steps.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(26.0, 22.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 11.0, theme::SELECTED);
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, (i + 1).to_string(), theme::font_semibold(theme::T_LABEL), theme::LINK);
                    ui.add(egui::Label::new(RichText::new(*s).color(theme::TEXT)).wrap());
                });
                ui.add_space(theme::S1);
            }
            if !g.pages.is_empty() {
                w::section(ui, "Tools that help");
                ui.horizontal_wrapped(|ui| {
                    for p in g.pages {
                        if let Some(page) = Page::from_id(p) {
                            if w::btn(ui, ic::ARROW_SQUARE_OUT, page.title()).clicked() {
                                goto = Some(page);
                            }
                        }
                    }
                });
            }
            w::section(ui, "When to stop and escalate");
            ui.add(egui::Label::new(theme::dim(g.escalate)).wrap());
        });
        if let Some(p) = goto {
            self.go(p);
        }
    }

    // ------------------------------------------------------------ toolbox

    fn ui_toolbox(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::widgets as w;
        let mut look_again = false;
        w::card(ui, |ui| {
            ui.add(egui::Label::new(theme::dim("Kitbag does not include other vendors' tools (their licences do not allow it). Download the ones you want from the maker's own site and copy them into the tools folder next to Kitbag; they are found automatically, and can be started from here.")).wrap());
            match toolbox::tools_folder() {
                Some(dir) => {
                    w::field_label(ui, "Tools folder");
                    ui.horizontal_wrapped(|ui| {
                        ui.label(theme::mono(dir.display().to_string()).color(theme::TEXT));
                        if dir.exists() && w::button_compact(ui, w::Kind::Secondary, ic::FOLDER_OPEN, "Open").clicked() {
                            kitbag_core::platform::open_in_explorer(&dir);
                        }
                        if !dir.exists() {
                            ui.label(theme::muted("(does not exist yet: create it)"));
                        }
                    });
                }
                None => {
                    ui.label(theme::muted("Could not work out where Kitbag is running from."));
                }
            }
            if let Some(m) = &self.page_note {
                ui.label(theme::muted(m.clone()));
            }
            look_again = w::button_compact(ui, w::Kind::Ghost, ic::ARROW_CLOCKWISE, "Look again").clicked();
        });
        let read_only = self.read_only_notice(ui);
        if look_again {
            self.toolbox_found = None;
        }
        if self.toolbox_found.is_none() {
            self.toolbox_found = Some(toolbox::COMPANIONS.iter().map(toolbox::find).collect());
        }
        let found_all = self.toolbox_found.clone().unwrap_or_default();
        let mut goto: Option<Page> = None;
        w::card_titled(ui, "Companion tools", |ui| {
            for (ci, c) in toolbox::COMPANIONS.iter().enumerate() {
                if ci > 0 {
                    ui.add_space(theme::S1);
                    w::divider(ui);
                    ui.add_space(theme::S1);
                }
                let found = found_all.get(ci).cloned().flatten();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.add_space(1.0);
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(104.0, 22.0), egui::Sense::hover());
                        if found.is_some() {
                            w::paint_pill(ui.painter(), rect.left_center(), ic::CHECK, "Found", theme::OK, theme::OK_BG);
                        } else {
                            w::paint_pill(ui.painter(), rect.left_center(), ic::MINUS, "Not found", theme::MUTED, theme::NEUTRAL_BG);
                        }
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(theme::semibold(c.name, theme::T_BODY).color(theme::TEXT));
                        ui.add(egui::Label::new(theme::dim(c.purpose)).wrap());
                        match &found {
                            Some(p) => ui.label(theme::mono(p.display().to_string()).color(theme::MUTED)),
                            None => ui.label(theme::muted("Not found in the tools folder.")),
                        };
                        ui.horizontal_wrapped(|ui| {
                            if c.launchable && found.is_some() && ui.add_enabled_ui(!read_only, |ui| w::button_compact(ui, w::Kind::Secondary, ic::PLAY, "Start")).inner.clicked() {
                                self.page_note = Some(match toolbox::launch(c.id) {
                                    Ok(p) => format!("Started {}", p.display()),
                                    Err(e) => e,
                                });
                            }
                            if w::button_compact(ui, w::Kind::Ghost, ic::GLOBE, "Official download page").clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab(c.url));
                            }
                            if let Some(p) = c.used_by.and_then(Page::from_id) {
                                if w::button_compact(ui, w::Kind::Ghost, ic::ARROW_SQUARE_OUT, &format!("Used by: {}", p.title())).clicked() {
                                    goto = Some(p);
                                }
                            }
                        });
                    });
                });
            }
        });
        if let Some(p) = goto {
            self.go(p);
        }
    }

    // ------------------------------------------------------------ vetted scripts (shown on the fix page)

    pub(crate) fn ui_scripts_section(&mut self, ui: &mut egui::Ui, read_only: bool) {
        use crate::widgets as w;
        if self.scripts.is_none() {
            self.scripts = Some(scriptrunner::list());
        }
        let (list, err) = self.scripts.clone().unwrap_or_default();
        let mut reload = false;
        w::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::card_title("Your own scripts"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    reload = w::button_compact(ui, w::Kind::Ghost, ic::ARROW_CLOCKWISE, "Reload list").clicked();
                });
            });
            ui.add(egui::Label::new(theme::muted("PowerShell scripts listed in fixes.json inside a folder named fixes (next to Kitbag, or under the ProgramData Kitbag folder when installed). A script runs only if its SHA-256 matches the one in the list, which catches accidental edits and corrupted copies. It is not code signing: whoever can edit the list can approve any script, so keep the folder write-protected. Every run is written to the audit log.")).wrap());
            if let Some(e) = &err {
                ui.add(egui::Label::new(theme::warn_text(e.clone())).wrap());
            }
            if list.is_empty() && err.is_none() {
                ui.label(theme::dim("No scripts listed. See docs/IT-ADMIN.md for the format; `kb fix hash <file>` prints the hash to put in the list."));
            }
            for (k, s) in list.iter().enumerate() {
                if k > 0 {
                    w::divider(ui);
                }
                ui.horizontal(|ui| {
                    ui.set_min_height(theme::CONTROL_H + theme::S2);
                    ui.allocate_ui_with_layout(egui::vec2((ui.available_width() - 110.0).max(160.0), 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        w::pill_row(ui, |ui| {
                            ui.label(theme::semibold(&s.name, theme::T_BODY).color(theme::TEXT));
                            if s.admin {
                                w::pill(ui, "", "Admin", theme::MUTED, theme::NEUTRAL_BG);
                            }
                        });
                        if !s.description.is_empty() {
                            ui.add(egui::Label::new(theme::dim(&s.description)).wrap());
                        }
                        ui.label(theme::mono(format!("{}  {}", s.file, &s.sha256[..s.sha256.len().min(12)])).color(theme::MUTED));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled_ui(!self.busy && !read_only, |ui| w::btn(ui, ic::PLAY, "Run...")).inner.clicked() {
                            self.script_confirm = Some(s.id.clone());
                        }
                    });
                });
            }
        });
        if reload {
            self.scripts = None;
        }
    }

    pub(crate) fn script_confirm_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.script_confirm.clone() else {
            return;
        };
        let Some(s) = self.scripts.as_ref().and_then(|(l, _)| l.iter().find(|s| s.id == id).cloned()) else {
            self.script_confirm = None;
            return;
        };
        let admin_warn = s.admin && !self.is_admin;
        let answer = crate::widgets::confirm_dialog_with(
            ctx,
            "script-confirm",
            &format!("Run \"{}\"?", s.name),
            &s.description,
            "No backup is made; the script runs as written and is logged in the audit log.",
            "Run script",
            |ui| {
                ui.label(theme::mono(format!("{}\nSHA-256 {}", s.file, s.sha256)).color(theme::MUTED));
                if admin_warn {
                    ui.label(theme::warn_text("Not running as administrator: this will probably fail."));
                }
            },
        );
        if answer == crate::widgets::Confirm::Go {
            self.script_confirm = None;
            self.repair_result = None;
            self.spawn(ctx, "Running script", move |_| Msg::Repaired(scriptrunner::run(&id)));
        }
        if answer == crate::widgets::Confirm::Cancel {
            self.script_confirm = None;
        }
    }

    /// Text for the export bar on pages from this file.
    pub(crate) fn diag_export_text(&self) -> Option<Option<String>> {
        if let Some(id) = page_tool(self.page) {
            return Some(self.tool_reports.get(id).map(|r| match r {
                Ok(r) => r.to_text(),
                Err(e) => format!("Error: {e}"),
            }));
        }
        match self.page {
            Page::CustomerSummary => Some(if self.summary_text.is_empty() {
                None
            } else {
                Some(self.summary_text.clone())
            }),
            Page::Snapshots => Some(match &self.snap_diff {
                Some(Ok(r)) => Some(r.to_text()),
                _ => None,
            }),
            Page::Help | Page::Toolbox | Page::Notes => Some(None),
            _ => None,
        }
    }
}
