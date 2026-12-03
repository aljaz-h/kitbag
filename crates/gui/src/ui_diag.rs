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

pub fn severity_color(s: Severity) -> egui::Color32 {
    match s {
        Severity::Bad => theme::FIX,
        Severity::Warn => theme::WARN,
        Severity::Unknown => theme::MUTED,
        Severity::Info => theme::ACCENT,
        Severity::Ok => theme::OK,
    }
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

/// Draw one report: summary, findings, tables, graphs and notes.
pub fn render_report(ui: &mut egui::Ui, r: &ToolReport, id: &str) -> Nav {
    let mut nav = Nav::default();
    if !r.summary.is_empty() {
        crate::widgets::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let worst = r.worst();
                crate::charts::chip(ui, worst.label(), severity_color(worst));
                ui.label(RichText::new(&r.summary).family(crate::theme::semibold_family()));
            });
        });
    }
    for (i, f) in r.findings.iter().enumerate() {
        crate::widgets::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                crate::charts::chip(ui, f.severity.label(), severity_color(f.severity));
                ui.label(RichText::new(&f.title).family(crate::theme::semibold_family()));
            });
            if !f.detail.is_empty() {
                ui.label(&f.detail);
            }
            if let Some(a) = &f.advice {
                ui.label(theme::muted(format!("{}  {a}", ic::LIGHTBULB)));
            }
            if f.guide.is_some() || f.page.is_some() {
                ui.horizontal(|ui| {
                    if let Some(g) = f.guide {
                        let title = help::find(g).map(|g| g.title).unwrap_or("guide");
                        if crate::widgets::small_btn(ui, ic::BOOK_OPEN, &format!("Guide: {title}"))
                            .clicked()
                        {
                            nav.guide = Some(g);
                        }
                    }
                    if let Some(p) = f.page {
                        if let Some(page) = Page::from_id(p) {
                            if crate::widgets::small_btn(ui, ic::ARROW_SQUARE_OUT, &format!("Open {}", page.title()))
                                .clicked()
                            {
                                nav.page = Some(p);
                            }
                        }
                    }
                });
            }
            let _ = i;
        });
    }
    for (ti, t) in r.tables.iter().enumerate() {
        crate::widgets::section(ui, &t.title);
        crate::widgets::card(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt(format!("{id}-tscroll-{ti}"))
                .show(ui, |ui| {
                    egui::Grid::new(format!("{id}-table-{ti}"))
                        .striped(true)
                        .num_columns(t.columns.len().max(1))
                        .show(ui, |ui| {
                            for c in &t.columns {
                                ui.label(RichText::new(c).family(crate::theme::semibold_family()));
                            }
                            ui.end_row();
                            for row in &t.rows {
                                for cell in row {
                                    ui.label(cell);
                                }
                                ui.end_row();
                            }
                        });
                });
        });
    }
    for s in &r.series {
        if s.values.is_empty() {
            continue;
        }
        crate::widgets::section(ui, &s.name);
        crate::widgets::card(ui, |ui| {
            let max = if s.max > 0.0 {
                s.max
            } else {
                s.values.iter().cloned().fold(1.0_f32, f32::max) * 1.1
            };
            crate::charts::history_chart(
                ui,
                &s.values,
                max,
                s.values.len().max(2),
                &s.unit,
                theme::ACCENT,
                140.0,
            );
        });
    }
    if !r.notes.is_empty() {
        crate::widgets::card(ui, |ui| {
            for n in &r.notes {
                ui.label(theme::muted(n));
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

    /// Run button, hints and the result of one tool.
    pub(crate) fn tool_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, id: &'static str) {
        let Some(tool) = diag::find(id) else {
            ui.label(theme::bad_text(format!("Unknown tool: {id}")));
            return;
        };
        crate::widgets::card(ui, |ui| {
            ui.label(RichText::new(tool.title).family(crate::theme::semibold_family()));
            ui.label(theme::muted(tool.blurb));
            ui.horizontal_wrapped(|ui| {
                if self.run_button(ui, &format!("Run: {}", tool.title)) {
                    self.start_tool(ctx, id);
                }
                if tool.network {
                    ui.label(theme::muted(format!("{}  uses the internet", ic::GLOBE)));
                }
                if tool.slow {
                    ui.label(theme::muted(format!(
                        "{}  takes a while, can be cancelled",
                        ic::TIMER
                    )));
                }
                if tool.admin && !self.is_admin && cfg!(windows) {
                    ui.label(theme::warn_text(format!(
                        "{}  fuller answers as administrator",
                        ic::SHIELD_STAR
                    )));
                    self.admin_button(ui, ctx);
                }
            });
            if self.busy && self.job_name == tool.title {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(theme::muted("Working..."));
                });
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
        let page = self.page;
        if let Some(id) = page_tool(page) {
            if page == Page::DiagMemory {
                let read_only = self.read_only_notice(ui);
                crate::widgets::card(ui, |ui| {
                    ui.label(theme::muted("Windows Memory Diagnostic restarts the PC to test memory; it asks you before it does. Results appear here after the restart."));
                    if ui
                        .add_enabled(
                            !read_only,
                            egui::Button::new(format!(
                                "{}  Open Windows Memory Diagnostic",
                                ic::MEMORY
                            )),
                        )
                        .clicked()
                    {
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
            self.tool_panel(ui, ctx, id);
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
            ui.add_space(10.0);
            crate::widgets::section(ui, "Deeper checks");
            self.tool_panel(ui, ctx, id);
        }
    }

    // ------------------------------------------------------------ snapshots

    fn ui_snapshots(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.label(theme::muted("Save the state of this PC, change something, save again, then compare: it lists what was added, removed or changed. Snapshots are kept on this stick under this PC's name."));
            ui.horizontal(|ui| {
                ui.label("Label:");
                crate::widgets::named_add(ui, "Snapshot label",
                    egui::TextEdit::singleline(&mut self.snap_label)
                        .hint_text("before, after, ...")
                        .desired_width(200.0),
                );
                if ui
                    .add_enabled(
                        !self.busy,
                        egui::Button::new(
                            RichText::new(format!("{}  Take snapshot", ic::CAMERA)).family(crate::theme::semibold_family()),
                        ),
                    )
                    .clicked()
                {
                    let label = if self.snap_label.trim().is_empty() {
                        "snapshot".to_string()
                    } else {
                        self.snap_label.trim().to_string()
                    };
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
            crate::charts::empty_state(
                ui,
                ic::CAMERA,
                "No snapshots yet",
                "Take one now, make your change, and take a second.",
            );
            return;
        }
        crate::widgets::section(ui, "Compare");
        crate::widgets::card(ui, |ui| {
            let names: Vec<String> = self
                .snap_list
                .iter()
                .map(|(l, t, _)| format!("{l}  ({t})"))
                .collect();
            let pick = |ui: &mut egui::Ui, id: &str, sel: &mut usize| {
                egui::ComboBox::from_id_salt(id)
                    .width(320.0)
                    .selected_text(names.get(*sel).cloned().unwrap_or_default())
                    .show_ui(ui, |ui| {
                        for (i, n) in names.iter().enumerate() {
                            ui.selectable_value(sel, i, n);
                        }
                    })
                    .response
                    .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, if id == "snap-a" { "Earlier snapshot" } else { "Later snapshot" }));
            };
            ui.horizontal(|ui| {
                ui.label("Earlier:");
                pick(ui, "snap-a", &mut self.snap_a);
            });
            ui.horizontal(|ui| {
                ui.label("Later:  ");
                pick(ui, "snap-b", &mut self.snap_b);
            });
            if crate::widgets::btn(ui, ic::GIT_DIFF, "Compare").clicked() {
                let a = self.snap_list.get(self.snap_a).map(|x| x.2.clone());
                let b = self.snap_list.get(self.snap_b).map(|x| x.2.clone());
                self.snap_diff = Some(match (a, b) {
                    (Some(a), Some(b)) => snapshot::load(&a).and_then(|a| {
                        snapshot::load(&b).map(|b| {
                            // Always compare older -> newer, whatever order they were picked in.
                            if a.unix <= b.unix {
                                snapshot::diff(&a, &b)
                            } else {
                                snapshot::diff(&b, &a)
                            }
                            .to_report()
                        })
                    }),
                    _ => Err("Pick two snapshots.".into()),
                });
            }
            if crate::widgets::small_btn(ui, ic::FOLDER_OPEN, "Show snapshot folder")
                .clicked()
            {
                kitbag_core::platform::open_in_explorer(&store::snapshot_dir_in(
                    &store::machine_dir(),
                ));
            }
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
        let (running, report) = self.health_snapshot();
        crate::widgets::card(ui, |ui| {
            ui.label(theme::muted("A plain-language summary for the person whose PC this is: what was checked, what was found, what was done (from the audit log, last 12 hours) and your notes. Save or copy it from the bar at the bottom."));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !running,
                        egui::Button::new(format!(
                            "{}  Check again and rebuild",
                            ic::ARROWS_CLOCKWISE
                        )),
                    )
                    .clicked()
                {
                    self.summary_text.clear();
                    self.start_health_check(ctx);
                }
                if crate::widgets::btn(ui, ic::ARROW_CLOCKWISE, "Rebuild")
                    .clicked()
                {
                    self.summary_text.clear();
                }
                ui.checkbox(&mut self.summary_technical, "Include technical details");
            });
        });
        if running {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(theme::muted("Checking this PC..."));
            });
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
            let notes: Vec<store::Note> = store::notes()
                .into_iter()
                .filter(|n| n.unix + window >= now)
                .collect();
            let technical = if self.summary_technical {
                report.to_text()
            } else {
                String::new()
            };
            self.summary_text = summary::build(&report, &actions, &notes, &technical);
        }
        crate::widgets::card(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(480.0)
                .show(ui, |ui| {
                    ui.monospace(&self.summary_text);
                });
        });
    }

    // ------------------------------------------------------------ notes

    fn ui_notes(&mut self, ui: &mut egui::Ui) {
        crate::widgets::card(ui, |ui| {
            ui.label(theme::muted(format!("Notes are saved on this stick for this PC ({}). They show up in the customer summary and next time you plug in here.", store::hostname())));
            crate::widgets::named_add(ui, "Note text",
                egui::TextEdit::multiline(&mut self.note_input)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text("What you found, what you changed, what to watch..."),
            );
            if ui
                .add_enabled(
                    !self.note_input.trim().is_empty(),
                    egui::Button::new(format!("{}  Add note", ic::NOTE_PENCIL)),
                )
                .clicked()
            {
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
            crate::charts::empty_state(
                ui,
                ic::NOTE_PENCIL,
                "No notes for this PC yet",
                "Add one above.",
            );
        }
        for n in notes.iter().rev() {
            crate::widgets::card(ui, |ui| {
                ui.label(theme::muted(n.time.clone()));
                ui.label(&n.text);
            });
        }
    }

    // ------------------------------------------------------------ help

    fn ui_help(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(ic::MAGNIFYING_GLASS);
                crate::widgets::named_add(ui, "Describe the problem",
                    egui::TextEdit::singleline(&mut self.help_query)
                        .hint_text("Describe the problem: slow, blue screen, printer, wifi...")
                        .desired_width(f32::INFINITY),
                );
            });
        });
        let guides: Vec<&'static help::Guide> = if self.help_query.trim().is_empty() {
            help::GUIDES.iter().collect()
        } else {
            help::search(&self.help_query)
        };
        if guides.is_empty() {
            crate::charts::empty_state(
                ui,
                ic::BOOK_OPEN,
                "No guide matches",
                "Try one or two simple words.",
            );
        }
        crate::widgets::section(ui, "Guides");
        ui.horizontal_wrapped(|ui| {
            for g in &guides {
                if ui
                    .selectable_label(self.help_sel == Some(g.id), g.title)
                    .clicked()
                {
                    self.help_sel = Some(g.id);
                }
            }
        });
        let Some(g) = self.help_sel.and_then(help::find) else {
            return;
        };
        let mut goto: Option<Page> = None;
        crate::widgets::card(ui, |ui| {
            ui.label(RichText::new(g.title).size(18.0).family(crate::theme::semibold_family()));
            ui.label(g.summary);
            ui.add_space(4.0);
            for (i, s) in g.steps.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    ui.label(
                        RichText::new(format!("{}.", i + 1))
                            .family(crate::theme::semibold_family())
                            .color(theme::ACCENT),
                    );
                    ui.label(*s);
                });
            }
            if !g.pages.is_empty() {
                crate::widgets::section(ui, "Tools that help");
                ui.horizontal_wrapped(|ui| {
                    for p in g.pages {
                        if let Some(page) = Page::from_id(p) {
                            if crate::widgets::btn(ui, ic::ARROW_SQUARE_OUT, page.title())
                                .clicked()
                            {
                                goto = Some(page);
                            }
                        }
                    }
                });
            }
            crate::widgets::section(ui, "When to stop and escalate");
            ui.label(theme::muted(g.escalate));
        });
        if let Some(p) = goto {
            self.go(p);
        }
    }

    // ------------------------------------------------------------ toolbox

    fn ui_toolbox(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.label(theme::muted("Kitbag does not include other vendors' tools (their licences do not allow it). Download the ones you want from the maker's own site and copy them into the tools folder next to Kitbag; they are found automatically, and can be started from here."));
            match toolbox::tools_folder() {
                Some(dir) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Tools folder:");
                        ui.monospace(dir.display().to_string());
                        if dir.exists()
                            && crate::widgets::small_btn(ui, ic::FOLDER_OPEN, "Open")
                                .clicked()
                        {
                            kitbag_core::platform::open_in_explorer(&dir);
                        }
                        if !dir.exists() {
                            ui.label(theme::muted("(does not exist yet: create it)"));
                        }
                    });
                }
                None => {
                    ui.label(theme::muted(
                        "Could not work out where Kitbag is running from.",
                    ));
                }
            }
            if let Some(m) = &self.page_note {
                ui.label(theme::muted(m.clone()));
            }
        });
        let read_only = self.read_only_notice(ui);
        if self.toolbox_found.is_none() {
            self.toolbox_found = Some(toolbox::COMPANIONS.iter().map(toolbox::find).collect());
        }
        if crate::widgets::small_btn(ui, ic::ARROW_CLOCKWISE, "Look again").clicked() {
            self.toolbox_found = None;
        }
        let found_all = self.toolbox_found.clone().unwrap_or_default();
        for (ci, c) in toolbox::COMPANIONS.iter().enumerate() {
            let found = found_all.get(ci).cloned().flatten();
            crate::widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(c.name).family(crate::theme::semibold_family()));
                    match &found {
                        Some(_) => crate::charts::chip(ui, "FOUND", theme::OK),
                        None => crate::charts::chip(ui, "NOT FOUND", theme::MUTED),
                    }
                });
                ui.label(theme::muted(c.purpose));
                if let Some(p) = &found {
                    ui.monospace(p.display().to_string());
                }
                ui.horizontal(|ui| {
                    if c.launchable
                        && found.is_some()
                        && ui
                            .add_enabled(
                                !read_only,
                                egui::Button::new(format!("{}  Start", ic::PLAY)),
                            )
                            .clicked()
                    {
                        self.page_note = Some(match toolbox::launch(c.id) {
                            Ok(p) => format!("Started {}", p.display()),
                            Err(e) => e,
                        });
                    }
                    if crate::widgets::btn(ui, ic::GLOBE, "Official download page")
                        .clicked()
                    {
                        ctx.open_url(egui::OpenUrl::new_tab(c.url));
                    }
                    if let Some(p) = c.used_by.and_then(Page::from_id) {
                        if ui.small_button(format!("Used by: {}", p.title())).clicked() {
                            self.go(p);
                        }
                    }
                });
            });
        }
    }

    // ------------------------------------------------------------ vetted scripts (shown on the fix page)

    pub(crate) fn ui_scripts_section(&mut self, ui: &mut egui::Ui, read_only: bool) {
        crate::widgets::section(ui, "Your own scripts");
        if self.scripts.is_none() {
            self.scripts = Some(scriptrunner::list());
        }
        let (list, err) = self.scripts.clone().unwrap_or_default();
        crate::widgets::card(ui, |ui| {
            ui.label(theme::muted("PowerShell scripts listed in fixes.json inside a folder named fixes (next to Kitbag, or under the ProgramData Kitbag folder when installed). A script runs only if its SHA-256 matches the one in the list, which catches accidental edits and corrupted copies. It is not code signing: whoever can edit the list can approve any script, so keep the folder write-protected. Every run is written to the audit log."));
            if let Some(e) = &err {
                ui.label(theme::warn_text(e.clone()));
            }
            if list.is_empty() && err.is_none() {
                ui.label(theme::muted("No scripts listed. See docs/IT-ADMIN.md for the format; `kb fix hash <file>` prints the hash to put in the list."));
            }
            if crate::widgets::small_btn(ui, ic::ARROW_CLOCKWISE, "Reload list")
                .clicked()
            {
                self.scripts = None;
            }
        });
        for s in list {
            crate::widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&s.name).family(crate::theme::semibold_family()));
                    if s.admin {
                        ui.label(theme::muted("admin"));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                !self.busy && !read_only,
                                egui::Button::new(format!("{}  Run...", ic::PLAY)),
                            )
                            .clicked()
                        {
                            self.script_confirm = Some(s.id.clone());
                        }
                    });
                });
                if !s.description.is_empty() {
                    ui.label(theme::muted(&s.description));
                }
                ui.label(theme::muted(format!(
                    "{}  {}",
                    s.file,
                    &s.sha256[..s.sha256.len().min(12)]
                )));
            });
        }
    }

    pub(crate) fn script_confirm_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.script_confirm.clone() else {
            return;
        };
        let Some(s) = self
            .scripts
            .as_ref()
            .and_then(|(l, _)| l.iter().find(|s| s.id == id).cloned())
        else {
            self.script_confirm = None;
            return;
        };
        let (mut run, mut close) = (false, false);
        egui::Window::new("Run this script?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(RichText::new(&s.name).family(crate::theme::semibold_family()));
                ui.label(&s.description);
                ui.label(theme::muted(format!(
                    "File: {}\nSHA-256: {}",
                    s.file, s.sha256
                )));
                if s.admin && !self.is_admin {
                    ui.label(theme::warn_text(
                        "Not running as administrator: this will probably fail.",
                    ));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Run script").family(crate::theme::semibold_family())).clicked() {
                        run = true;
                    }
                    if crate::widgets::btn(ui, ic::X, "Cancel").clicked() {
                        close = true;
                    }
                });
            });
        if run {
            self.script_confirm = None;
            self.repair_result = None;
            self.spawn(ctx, "Running script", move |_| {
                Msg::Repaired(scriptrunner::run(&id))
            });
        }
        if close {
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
