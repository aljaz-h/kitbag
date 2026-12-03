use crate::{theme, App, Msg};
use eframe::egui::{self, RichText};
use eframe::egui::collapsing_header::CollapsingState;
use kitbag_core::disk::{self, DirNode, FileFilter};
use kitbag_core::platform;
use kitbag_core::system::human_bytes;
use std::path::Path;

fn mono(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).monospace()
}

fn open_button(ui: &mut egui::Ui, path: &str) {
    if crate::widgets::small_btn(ui, egui_phosphor::regular::FOLDER_OPEN, "Open").clicked() {
        platform::open_in_explorer(Path::new(path));
    }
}

fn empty_note(ui: &mut egui::Ui, text: &str) {
    crate::widgets::card(ui, |ui| {
        ui.label(theme::muted(text));
    });
}

impl App {
    // ------------------------------------------------------------ volumes & health
    pub(crate) fn ui_disk_volumes(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if crate::widgets::btn(ui, egui_phosphor::regular::ARROWS_CLOCKWISE, "Refresh").clicked() {
            self.volumes = disk::volumes();
        }
        for v in self.volumes.clone() {
            crate::widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&v.mount).family(crate::theme::semibold_family()));
                    ui.label(theme::muted(format!("{}  {}{}", v.fs, v.kind, if v.removable { "  removable" } else { "" })));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(format!("{} free of {}", human_bytes(v.free_bytes), human_bytes(v.total_bytes)));
                    });
                });
                let used = 1.0 - v.percent_free / 100.0;
                crate::charts::meter_with_label(ui, used, theme::level_color(v.level), &format!("{:.0}%", used * 100.0));
                match v.level {
                    disk::Level::Ok => {}
                    disk::Level::Warn => {
                        ui.label(theme::warn_text(format!("Low space: {:.0}% free. Try the Space analyzer or Cleanup assistant.", v.percent_free)));
                    }
                    disk::Level::Critical => {
                        ui.label(theme::bad_text(format!("Critically low: {:.0}% free. Windows may become unstable.", v.percent_free)));
                    }
                }
            });
        }

        crate::widgets::section(ui, "Physical drive health");
        if self.run_button(ui, "Check drive health") {
            self.start_health(ctx);
        }
        match &self.health {
            Some(Ok(list)) if list.is_empty() => empty_note(ui, "No physical drives reported."),
            Some(Ok(list)) => {
                for d in list {
                    crate::widgets::card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&d.name).family(crate::theme::semibold_family()));
                            ui.label(theme::muted(format!("{} {}  {}", d.media, d.bus, human_bytes(d.size_bytes))));
                            let healthy = d.health.eq_ignore_ascii_case("healthy");
                            let t = format!("{} ({})", d.health, d.status);
                            ui.label(if healthy { theme::ok_text(t) } else { theme::bad_text(t) });
                        });
                        let o = |v: Option<i64>, unit: &str| v.map(|n| format!("{n}{unit}")).unwrap_or_else(|| "n/a".into());
                        ui.label(theme::muted(format!(
                            "Temp {}   Wear {}   Power-on {}   Read errors {}   Write errors {}",
                            o(d.temp_c, " C"),
                            o(d.wear_pct, "%"),
                            o(d.power_on_hours, " h"),
                            o(d.read_errors, ""),
                            o(d.write_errors, "")
                        )));
                        for w in &d.warnings {
                            ui.label(theme::warn_text(format!("! {w}")));
                        }
                    });
                }
                ui.label(theme::muted("Some values show n/a without administrator rights or on certain USB enclosures."));
            }
            Some(Err(e)) => empty_note(ui, e),
            None => {}
        }
    }

    // ------------------------------------------------------------ space analyzer
    pub(crate) fn ui_disk_space(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::muted("Levels shown"));
                ui.add(egui::DragValue::new(&mut self.tree_depth).range(1..=6));
                if self.run_button(ui, "Scan") {
                    self.start_tree(ctx);
                }
            });
            ui.label(theme::muted("Deeper levels are hidden but still counted. Folders Windows won't let you open are skipped. Large drives can take a minute."));
        });
if self.tree.is_none() && !self.busy {
            crate::charts::empty_state(ui, egui_phosphor::regular::CHART_PIE, "No scan yet", "Scan a folder or drive to see which folders use the space.");
        }
        if let Some(t) = &self.tree {
            crate::widgets::card(ui, |ui| {
                ui.label(theme::muted(format!("{} files, {} counted", t.files, human_bytes(t.size))));
                if self.tree_skipped > 0 {
                    ui.label(theme::warn_text(format!(
                        "{} folders could not be read (no access) and are not counted. Run as administrator to include them.",
                        self.tree_skipped
                    )));
                }
                ui.add_space(4.0);
                tree_ui(ui, t, t.size, true);
            });
        }
    }

    // ------------------------------------------------------------ large & old files
    pub(crate) fn ui_disk_large(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(theme::muted("Bigger than"));
                ui.add(egui::DragValue::new(&mut self.large_min_mb).range(0..=100_000).suffix(" MB"));
                ui.label(theme::muted("Not modified for"));
                ui.add(egui::DragValue::new(&mut self.large_days).range(0..=10_000).suffix(" days"));
                ui.label(theme::muted("Extension"));
                crate::widgets::named(ui.add(egui::TextEdit::singleline(&mut self.large_ext).desired_width(60.0).hint_text("iso")), "File extension");
                ui.label(theme::muted("Show"));
                ui.add(egui::DragValue::new(&mut self.large_top).range(5..=500));
            });
            ui.horizontal(|ui| {
                if self.run_button(ui, "Search") {
                    let filter = FileFilter {
                        min_size: self.large_min_mb * 1_048_576,
                        older_than_days: (self.large_days > 0).then_some(self.large_days),
                        extension: (!self.large_ext.trim().is_empty()).then(|| self.large_ext.clone()),
                    };
                    let (path, top) = (self.target_path(), self.large_top);
                    self.spawn(ctx, "Searching files", move |p| Msg::Large(disk::find_files(&path, &filter, top, p)));
                }
                if ui.button("Preset: biggest files").clicked() {
                    self.large_min_mb = 100;
                    self.large_days = 0;
                    self.large_ext.clear();
                }
                if ui.button("Preset: old & big").clicked() {
                    self.large_min_mb = 10;
                    self.large_days = 365;
                    self.large_ext.clear();
                }
            });
        });
        match &self.large {
            Some(v) if v.is_empty() => empty_note(ui, "No files matched. Lower the size or age filters."),
            Some(v) => {
                crate::widgets::card(ui, |ui| {
                    egui::Grid::new("large").striped(true).num_columns(4).spacing([18.0, 5.0]).show(ui, |ui| {
                        for f in v {
                            ui.label(mono(human_bytes(f.size)));
                            ui.label(theme::muted(f.age_days.map(|d| format!("{d} d old")).unwrap_or_else(|| "?".into())));
                            ui.label(&f.path);
                            open_button(ui, &f.path);
                            ui.end_row();
                        }
                    });
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::FILE, "No search yet", "Find the biggest files, or only the ones nobody has opened in a long time."),
        }
    }

    // ------------------------------------------------------------ duplicates
    pub(crate) fn ui_disk_dupes(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::muted("Ignore files smaller than"));
                ui.add(egui::DragValue::new(&mut self.dup_min_mb).range(0..=10_000).suffix(" MB"));
                if self.run_button(ui, "Find duplicates") {
                    let (path, min) = (self.target_path(), self.dup_min_mb * 1_048_576);
                    self.spawn(ctx, "Looking for duplicates", move |p| Msg::Dupes(disk::find_duplicates(&path, min, p)));
                }
            });
            ui.label(theme::muted("Compares size, then the start of each file, then the whole file. Nothing is deleted."));
        });
        match &self.dupes {
            Some(g) if g.is_empty() => empty_note(ui, "No duplicates found."),
            Some(g) => {
                let wasted: u64 = g.iter().map(|x| x.wasted).sum();
                ui.label(RichText::new(format!("{} groups - {} could be reclaimed", g.len(), human_bytes(wasted))).family(crate::theme::semibold_family()));
                for (i, grp) in g.iter().take(300).enumerate() {
                    crate::widgets::card(ui, |ui| {
                        egui::CollapsingHeader::new(format!(
                            "{} copies x {}   ({} wasted)",
                            grp.paths.len(),
                            human_bytes(grp.size),
                            human_bytes(grp.wasted)
                        ))
                        .id_salt(("dup", i))
                        .show(ui, |ui| {
                            for p in &grp.paths {
                                ui.horizontal(|ui| {
                                    open_button(ui, p);
                                    ui.label(p);
                                });
                            }
                        });
                    });
                }
                if g.len() > 300 {
                    ui.label(theme::muted(format!("Showing the 300 biggest of {} groups.", g.len())));
                }
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::COPY, "No search yet", "Find identical files that waste space. Nothing is deleted; you decide."),
        }
    }

    // ------------------------------------------------------------ cleanup
    pub(crate) fn ui_disk_cleanup(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.cleanup_targets.is_empty() {
            empty_note(ui, "No known cleanup locations were found on this system.");
            return;
        }
        let read_only = self.read_only_notice(ui);
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                if self.run_button(ui, "Measure sizes") {
                    self.start_measure_cleanup(ctx);
                }
                let any = self.cleanup_sel.iter().any(|s| *s);
                if ui
                    .add_enabled(!self.busy && any && !read_only, egui::Button::new(RichText::new("Clean selected...").color(theme::WARN)))
                    .clicked()
                {
                    self.cleanup_confirm = true;
                }
            });
            ui.label(theme::muted("Measuring deletes nothing. Cleaning asks you to confirm first."));
        });
        for i in 0..self.cleanup_targets.len() {
            let t = self.cleanup_targets[i].clone();
            crate::widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.cleanup_sel[i], RichText::new(t.name).family(crate::theme::semibold_family()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match self.cleanup_stats[i] {
                        Some(s) => {
                            ui.label(mono(format!("{}  ({} files)", human_bytes(s.bytes), s.files)));
                        }
                        None => {
                            ui.label(theme::muted("not measured"));
                        }
                    });
                });
                ui.label(theme::muted(t.description));
                for p in &t.paths {
                    ui.label(theme::muted(p.display().to_string()));
                }
            });
        }
        if let Some(r) = self.cleanup_result {
            crate::widgets::card(ui, |ui| {
                ui.label(theme::ok_text(format!(
                    "Removed {} files and freed {}.",
                    r.files,
                    human_bytes(r.bytes)
                )));
                if r.errors > 0 {
                    ui.label(theme::muted(format!("{} files were skipped (in use or no permission).", r.errors)));
                }
            });
        }
    }

    // ------------------------------------------------------------ empty folders
    pub(crate) fn ui_disk_smart(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use kitbag_core::smart::Verdict;
        crate::widgets::card(ui, |ui| {
            if self.run_button(ui, "Read SMART data") {
                self.spawn(ctx, "Reading SMART data", |_| Msg::Smart(kitbag_core::smart::read_all()));
            }
            ui.label(theme::muted(
                "Needs smartctl (smartmontools): place smartctl.exe next to kitbag.exe, or install smartmontools. Run kitbag as administrator.",
            ));
        });
        match &self.smart {
            Some(Err(e)) => {
                crate::widgets::card(ui, |ui| {
                    ui.label(theme::warn_text(e));
                });
            }
            Some(Ok(disks)) => {
                for d in disks {
                    crate::widgets::card(ui, |ui| {
                        let (txt, col) = match d.verdict {
                            Verdict::Good => ("GOOD", theme::OK),
                            Verdict::Warning => ("WARNING", theme::WARN),
                            Verdict::Failing => ("FAILING", theme::FIX),
                            Verdict::Unknown => ("UNKNOWN", theme::MUTED),
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(txt).family(crate::theme::semibold_family()).color(col));
                            ui.label(RichText::new(&d.model).family(crate::theme::semibold_family()));
                            ui.label(theme::muted(&d.device));
                            if let Some(c) = d.capacity_bytes {
                                ui.label(theme::muted(human_bytes(c)));
                            }
                        });
                        let mut facts: Vec<String> = Vec::new();
                        if let Some(t) = d.temperature_c {
                            facts.push(format!("{t} C"));
                        }
                        if let Some(h) = d.power_on_hours {
                            facts.push(format!("{} days powered on", h / 24));
                        }
                        if let Some(w) = d.percentage_used {
                            facts.push(format!("{w}% worn"));
                        }
                        if let Some(r) = d.reallocated_sectors {
                            facts.push(format!("{r} remapped"));
                        }
                        if !facts.is_empty() {
                            ui.label(theme::muted(facts.join("  |  ")));
                        }
                        for n in &d.notes {
                            ui.label(n);
                        }
                    });
                }
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::HEARTBEAT, "Not read yet", "Read deep drive health: remapped sectors, wear, temperature and age."),
        }
    }

    pub(crate) fn ui_disk_similar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::muted("Strictness"));
                ui.add(egui::Slider::new(&mut self.similar_dist, 0..=12).text("0 = same look, 12 = loosely similar"));
            });
            if self.run_button(ui, "Find similar pictures") {
                let path = self.target_path();
                let d = self.similar_dist;
                self.spawn(ctx, "Comparing pictures", move |p| {
                    Msg::Similar(kitbag_core::media::find_similar_images(&path, d, p))
                });
            }
            ui.label(theme::muted("Reads JPG, PNG, GIF, BMP and WebP. Nothing is deleted; you decide what to keep."));
        });
if self.similar.is_none() && !self.busy {
            crate::charts::empty_state(ui, egui_phosphor::regular::IMAGES, "No search yet", "Find pictures that look the same, even if resized or re-saved. Nothing is changed.");
        }
        let Some(r) = &self.similar else { return };
        let mut note = format!("{} pictures checked, {} group(s) of look-alikes", r.images_checked, r.groups.len());
        if r.unreadable > 0 {
            note.push_str(&format!(", {} could not be opened (see Damaged & mislabeled)", r.unreadable));
        }
        if r.truncated {
            note.push_str(". Limit of 20,000 pictures reached; pick a smaller folder.");
        }
        ui.label(theme::muted(note));
        if r.groups.is_empty() {
            empty_note(ui, "No similar pictures found.");
        }
        for g in r.groups.iter().take(200) {
            crate::widgets::card(ui, |ui| {
                for (i, img) in g.images.iter().enumerate() {
                    ui.horizontal(|ui| {
                        open_button(ui, &img.path);
                        let tag = if i == 0 { "largest" } else { "" };
                        ui.label(format!("{}x{}  {}", img.width, img.height, human_bytes(img.size)));
                        ui.label(theme::muted(tag));
                        ui.label(&img.path);
                    });
                }
            });
        }
    }

    pub(crate) fn ui_disk_bad(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "Check files") {
            let path = self.target_path();
            self.spawn(ctx, "Checking files", move |p| Msg::Bad(kitbag_core::media::find_bad_files(&path, p)));
        }
        ui.label(theme::muted("Checks pictures, PDFs, Office files, zip/7z/rar archives and programs."));
        match &self.bad_files {
            Some(v) if v.is_empty() => empty_note(ui, "Nothing suspicious found."),
            Some(v) => {
                ui.label(theme::muted(format!("{} problem file(s)", v.len())));
                crate::widgets::card(ui, |ui| {
                    for f in v.iter().take(1000) {
                        ui.horizontal(|ui| {
                            open_button(ui, &f.path);
                            ui.label(theme::warn_text(&f.detail));
                            ui.label(&f.path);
                        });
                    }
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::FILE_X, "No scan yet", "Look for files whose contents do not match their name, and pictures that are damaged."),
        }
    }

    pub(crate) fn ui_disk_empty(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "Find empty folders") {
            let path = self.target_path();
            self.spawn(ctx, "Looking for empty folders", move |p| Msg::Empty(disk::find_empty_dirs(&path, p)));
        }
        match &self.empty_dirs {
            Some(v) if v.is_empty() => empty_note(ui, "No empty folders found."),
            Some(v) => {
                ui.label(theme::muted(format!("{} empty folders (only the top-most of each branch is listed)", v.len())));
                crate::widgets::card(ui, |ui| {
                    for d in v.iter().take(1000) {
                        ui.horizontal(|ui| {
                            open_button(ui, d);
                            ui.label(d);
                        });
                    }
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::FOLDER_DASHED, "No search yet", "Find folders that contain nothing at all."),
        }
    }

    // ------------------------------------------------------------ speed test
    pub(crate) fn ui_disk_speed(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::muted("Test file size"));
                ui.add(egui::DragValue::new(&mut self.speed_mb).range(16..=4096).suffix(" MB"));
                if self.run_button(ui, "Run speed test") {
                    let (dir, mb) = (self.target_path(), self.speed_mb);
                    self.spawn(ctx, "Testing drive speed", move |p| Msg::Speed(disk::speed_test(&dir, mb, p)));
                }
            });
            ui.label(theme::muted("Writes a temporary file in the target folder, then deletes it. Pick a folder on the drive you want to test."));
        });
        match &self.speed {
            Some(Ok(r)) => {
                crate::widgets::card(ui, |ui| {
                    let speed_col = |mb: f64| if mb >= 400.0 { theme::OK } else if mb >= 100.0 { theme::ACCENT } else { theme::WARN };
                    crate::charts::tile_row(ui, &[
                        ("WRITE", format!("{:.0}", r.write_mb_s), "MB/s", speed_col(r.write_mb_s)),
                        ("READ", format!("{:.0}", r.read_mb_s), "MB/s", speed_col(r.read_mb_s)),
                        ("RANDOM 4K", format!("{:.0}", r.rand_read_4k_iops), "IOPS", theme::TEXT),
                    ]);
                    ui.add_space(10.0);
                    let top = r.write_mb_s.max(r.read_mb_s).max(1.0);
                    crate::charts::compare_bars(ui, &[
                        ("Sequential write", format!("{:.0} MB/s", r.write_mb_s), (r.write_mb_s / top) as f32, speed_col(r.write_mb_s)),
                        ("Sequential read", format!("{:.0} MB/s", r.read_mb_s), (r.read_mb_s / top) as f32, speed_col(r.read_mb_s)),
                    ]);
                    ui.add_space(4.0);
                    ui.label(theme::muted(&r.note));
                });
            }
            Some(Err(e)) => empty_note(ui, e),
            None => crate::charts::empty_state(ui, egui_phosphor::regular::GAUGE, "No test yet", "Measure how fast this drive reads and writes. The test file is removed afterwards."),
        }
    }

    // ------------------------------------------------------------ read-error scan
    pub(crate) fn ui_disk_scan(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::muted("Flag blocks slower than"));
                ui.add(egui::DragValue::new(&mut self.scan_slow_ms).range(50..=10_000).suffix(" ms"));
                if self.run_button(ui, "Start scan") {
                    let (path, ms) = (self.target_path(), self.scan_slow_ms);
                    self.spawn(ctx, "Reading files", move |p| Msg::Scan(disk::read_scan(&path, ms, p)));
                }
            });
            ui.label(theme::muted("Read-only. Finds files that cannot be read or read very slowly, a common sign of a failing drive. It does not test raw sectors."));
        });
if self.scan.is_none() && !self.busy {
            crate::charts::empty_state(ui, egui_phosphor::regular::SCAN, "No scan yet", "Read every file and report ones that fail or read very slowly, a common sign of a failing drive.");
        }
        if let Some(r) = &self.scan {
            crate::widgets::card(ui, |ui| {
                ui.label(format!("Read {} files ({}){}", r.files, human_bytes(r.bytes), if r.cancelled { " - cancelled" } else { "" }));
                if r.errors.is_empty() && r.slow.is_empty() {
                    ui.label(theme::ok_text("No read problems found."));
                }
                for e in &r.errors {
                    ui.label(theme::bad_text(format!("ERROR  {}  @{}: {}", e.path, e.offset, e.detail)));
                }
                for s in &r.slow {
                    ui.label(theme::warn_text(format!("SLOW   {}  @{}: {}", s.path, s.offset, s.detail)));
                }
            });
        }
    }

    // ------------------------------------------------------------ long paths
    pub(crate) fn ui_disk_longpaths(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::muted("Longer than"));
                ui.add(egui::DragValue::new(&mut self.long_limit).range(50..=32_000).suffix(" characters"));
                if self.run_button(ui, "Find long paths") {
                    let (path, limit) = (self.target_path(), self.long_limit);
                    self.spawn(ctx, "Checking path lengths", move |p| Msg::LongPaths(disk::find_long_paths(&path, limit, p)));
                }
            });
        });
        match &self.long_paths {
            Some(v) if v.is_empty() => empty_note(ui, "No paths over the limit."),
            Some(v) => {
                ui.label(theme::muted(format!("{} paths over the limit", v.len())));
                crate::widgets::card(ui, |ui| {
                    for (n, p) in v.iter().take(500) {
                        ui.horizontal(|ui| {
                            ui.label(mono(format!("{n:>4}")));
                            ui.label(p);
                        });
                    }
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::RULER, "No search yet", "Find paths longer than Windows' 260-character limit."),
        }
    }

    // ------------------------------------------------------------ permissions
    pub(crate) fn ui_disk_perms(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "Show permissions") {
            let path = self.target_path();
            self.spawn(ctx, "Reading permissions", move |_| Msg::Perms(platform::permissions(&path)));
        }
        match &self.perms {
            Some(Ok(t)) => {
                crate::widgets::card(ui, |ui| {
                    ui.label(mono(t.trim()));
                });
            }
            Some(Err(e)) => empty_note(ui, e),
            None => crate::charts::empty_state(ui, egui_phosphor::regular::LOCK, "Nothing shown yet", "Enter a file or folder in the path bar to see exactly who can access it."),
        }
    }
}

/// A proportional bar whose filled length is exactly `frac` of the track (egui's own progress
/// bar enforces a minimum width, which made small and large folders look alike).
fn size_bar(ui: &mut egui::Ui, frac: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 12.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, egui::Color32::from_rgb(0x14, 0x16, 0x18));
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { 2.0 } else { 0.0 });
    if w > 0.0 {
        p.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(w, rect.height())), 3.0, theme::ACCENT);
    }
}

/// Folder tree: size bar + percentage of the whole scan, expandable.
fn tree_ui(ui: &mut egui::Ui, node: &DirNode, total: u64, is_root: bool) {
    let frac = if total > 0 { node.size as f32 / total as f32 } else { 0.0 };
    let header = |ui: &mut egui::Ui| {
        size_bar(ui, frac);
        ui.label(mono(format!("{:>9} {:>5.1}%", human_bytes(node.size), frac * 100.0)));
        ui.label(&node.name);
        if crate::widgets::small_btn(ui, egui_phosphor::regular::FOLDER_OPEN, "Open").clicked() {
            platform::open_in_explorer(&node.path);
        }
    };
    if node.children.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(ui.spacing().indent);
            header(ui);
        });
    } else {
        let id = ui.make_persistent_id(("tree", &node.path));
        CollapsingState::load_with_default_open(ui.ctx(), id, is_root)
            .show_header(ui, header)
            .body(|ui| {
                for c in &node.children {
                    tree_ui(ui, c, total, false);
                }
            });
    }
}
