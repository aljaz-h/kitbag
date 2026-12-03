use crate::{theme, App, Msg};
use eframe::egui::{self, RichText};
use eframe::egui::collapsing_header::CollapsingState;
use kitbag_core::disk::{self, DirNode, FileFilter};
use kitbag_core::platform;
use kitbag_core::system::human_bytes;
use std::path::Path;

use crate::widgets::{self as w, Tip};

fn mono(t: impl Into<String>) -> RichText {
    theme::mono(t)
}

fn open_button(ui: &mut egui::Ui, path: &str) {
    if w::button_compact(ui, w::Kind::Secondary, egui_phosphor::regular::FOLDER_OPEN, "Open").tip("Open in Explorer").clicked() {
        platform::open_in_explorer(Path::new(path));
    }
}

fn empty_note(ui: &mut egui::Ui, text: &str) {
    w::card(ui, |ui| {
        ui.label(theme::dim(text));
    });
}

/// A file or folder row: optional value columns, the path (cut with the full path on hover), Open.
fn path_row(ui: &mut egui::Ui, lead: &[(String, egui::Color32)], path: &str) {
    ui.horizontal(|ui| {
        ui.set_min_height(theme::COMPACT_H + theme::S1);
        for (t, c) in lead {
            let (r, _) = ui.allocate_exact_size(egui::vec2(96.0, 20.0), egui::Sense::hover());
            ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, t, theme::font_mono(theme::T_MONO), *c);
        }
        let room = ((ui.available_width() - 90.0) / 7.6).max(12.0) as usize;
        let shown = w::truncate(path, room);
        let r = ui.add(egui::Label::new(RichText::new(&shown).color(theme::TEXT)).truncate());
        if shown != path {
            r.tip(path);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| open_button(ui, path));
    });
}

impl App {
    // ------------------------------------------------------------ volumes & health
    pub(crate) fn ui_disk_volumes(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut refresh = false;
        w::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::card_title("Volumes"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    refresh = w::button_compact(ui, w::Kind::Secondary, egui_phosphor::regular::ARROWS_CLOCKWISE, "Refresh").clicked();
                });
            });
            for v in &self.volumes {
                let used = (1.0 - v.percent_free / 100.0).clamp(0.0, 1.0);
                let kind = format!("{}  ·  {}{}", v.fs, v.kind, if v.removable { "  ·  removable" } else { "" });
                w::usage(ui, &format!("{}   ", v.mount), used, &format!("{:.0}% used  ·  {} free of {}", used * 100.0, human_bytes(v.free_bytes), human_bytes(v.total_bytes)));
                ui.label(theme::muted(kind));
                match v.level {
                    disk::Level::Ok => {}
                    disk::Level::Warn => {
                        ui.label(theme::warn_text(format!("Low space: {:.0}% free. Try the Space analyzer or Cleanup assistant.", v.percent_free)));
                    }
                    disk::Level::Critical => {
                        ui.label(theme::bad_text(format!("Critically low: {:.0}% free. Windows may become unstable.", v.percent_free)));
                    }
                }
                ui.add_space(theme::S2);
            }
        });
        if refresh {
            self.volumes = disk::volumes();
        }

        w::card(ui, |ui| {
            ui.label(theme::card_title("Physical drive health"));
            if self.run_button(ui, "Check drive health") {
                self.start_health(ctx);
            }
            match &self.health {
                Some(Ok(list)) if list.is_empty() => {
                    ui.label(theme::dim("No physical drives reported."));
                }
                Some(Ok(list)) => {
                    w::rows(ui, list, |ui, _, d| {
                        let healthy = d.health.eq_ignore_ascii_case("healthy");
                        let o = |v: Option<i64>, unit: &str| v.map(|n| format!("{n}{unit}")).unwrap_or_else(|| "n/a".into());
                        let facts = format!(
                            "{} {}  ·  {}  ·  temperature {}  ·  wear {}  ·  powered on {}  ·  read errors {}  ·  write errors {}",
                            d.media,
                            d.bus,
                            human_bytes(d.size_bytes),
                            o(d.temp_c, " °C"),
                            o(d.wear_pct, "%"),
                            o(d.power_on_hours, " h"),
                            o(d.read_errors, ""),
                            o(d.write_errors, "")
                        );
                        let warnings: Vec<&str> = d.warnings.iter().map(|x| x.as_str()).collect();
                        let mut lines = vec![facts.as_str(), ];
                        lines.extend(warnings);
                        w::status_row(ui, Some(if healthy { w::Status::Ok } else { w::Status::Fix }), &format!("{}  ({}, {})", d.name, d.health, d.status), &lines);
                    });
                    ui.label(theme::muted("Some values show n/a without administrator rights or on certain USB enclosures."));
                }
                Some(Err(e)) => {
                    ui.add(egui::Label::new(theme::warn_text(e)).wrap());
                }
                None => {}
            }
        });
    }

    // ------------------------------------------------------------ space analyzer
    pub(crate) fn ui_disk_space(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            w::field_label(ui, "Levels shown");
            ui.horizontal(|ui| {
                w::number_usize(ui, &mut self.tree_depth, 1, 6, "", "Levels shown", 80.0);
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
                ui.horizontal(|ui| {
                    ui.label(theme::card_title("Folders by size"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(theme::muted(format!("{} files, {} counted", t.files, human_bytes(t.size))));
                    });
                });
                if self.tree_skipped > 0 {
                    ui.label(theme::warn_text(format!(
                        "{} folders could not be read (no access) and are not counted. Run as administrator to include them.",
                        self.tree_skipped
                    )));
                }
                ui.add_space(theme::S1);
                tree_ui(ui, t, t.size, true);
            });
        }
    }

    // ------------------------------------------------------------ large & old files
    pub(crate) fn ui_disk_large(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    w::field_label(ui, "Bigger than");
                    w::number_u64(ui, &mut self.large_min_mb, 0, 100_000, "MB", "Bigger than (MB)", 110.0);
                });
                ui.vertical(|ui| {
                    w::field_label(ui, "Not modified for");
                    w::number_u64(ui, &mut self.large_days, 0, 10_000, "days", "Not modified for (days)", 110.0);
                });
                ui.vertical(|ui| {
                    w::field_label(ui, "Extension");
                    w::input_w(ui, &mut self.large_ext, "iso", "File extension", 110.0);
                });
                ui.vertical(|ui| {
                    w::field_label(ui, "Show");
                    w::number_usize(ui, &mut self.large_top, 5, 500, "files", "How many files to show", 90.0);
                });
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
                if w::btn(ui, "", "Preset: biggest files").clicked() {
                    self.large_min_mb = 100;
                    self.large_days = 0;
                    self.large_ext.clear();
                }
                if w::btn(ui, "", "Preset: old & big").clicked() {
                    self.large_min_mb = 10;
                    self.large_days = 365;
                    self.large_ext.clear();
                }
            });
        });
        match &self.large {
            Some(v) if v.is_empty() => empty_note(ui, "No files matched. Lower the size or age filters."),
            Some(v) => {
                w::card_titled(ui, &format!("{} files", v.len()), |ui| {
                    w::rows(ui, v, |ui, _, f| {
                        path_row(ui, &[(human_bytes(f.size), theme::TEXT), (f.age_days.map(|d| format!("{d} d old")).unwrap_or_else(|| "?".into()), theme::MUTED)], &f.path);
                    });
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::FILE, "No search yet", "Find the biggest files, or only the ones nobody has opened in a long time."),
        }
    }

    // ------------------------------------------------------------ duplicates
    pub(crate) fn ui_disk_dupes(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            w::field_label(ui, "Ignore files smaller than");
            ui.horizontal(|ui| {
                w::number_u64(ui, &mut self.dup_min_mb, 0, 10_000, "MB", "Ignore files smaller than (MB)", 110.0);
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
                w::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::card_title(format!("{} groups of identical files", g.len())));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(theme::semibold(format!("{} could be reclaimed", human_bytes(wasted)), theme::T_BODY).color(theme::WARN));
                        });
                    });
                    for (i, grp) in g.iter().take(300).enumerate() {
                        let first = grp.paths.first().map(|p| Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone())).unwrap_or_default();
                        w::expandable(ui, ("dup", i), &format!("{}  ·  {} copies × {}  ·  {} wasted", w::truncate(&first, 40), grp.paths.len(), human_bytes(grp.size), human_bytes(grp.wasted)), false, |ui| {
                            for p in &grp.paths {
                                path_row(ui, &[], p);
                            }
                        });
                        ui.add_space(theme::S1);
                    }
                });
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
        w::card(ui, |ui| {
            ui.horizontal(|ui| {
                if self.run_button(ui, "Measure sizes") {
                    self.start_measure_cleanup(ctx);
                }
                let any = self.cleanup_sel.iter().any(|s| *s);
                if ui.add_enabled_ui(!self.busy && any && !read_only, |ui| w::danger(ui, egui_phosphor::regular::TRASH, "Clean selected...")).inner.clicked() {
                    self.cleanup_confirm = true;
                }
            });
            ui.label(theme::muted("Measuring deletes nothing. Cleaning asks you to confirm first."));
        });
        let total: u64 = self.cleanup_stats.iter().flatten().map(|s| s.bytes).sum();
        w::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::card_title("Locations"));
                if total > 0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(theme::muted(format!("{} in total", human_bytes(total))));
                    });
                }
            });
            for i in 0..self.cleanup_targets.len() {
                let t = self.cleanup_targets[i].clone();
                if i > 0 {
                    w::divider(ui);
                }
                ui.horizontal(|ui| {
                    w::checkbox(ui, &mut self.cleanup_sel[i], t.name);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match self.cleanup_stats[i] {
                        Some(s) => {
                            ui.label(RichText::new(format!("{}  ·  {} files", human_bytes(s.bytes), s.files)).color(theme::TEXT));
                        }
                        None => {
                            ui.label(theme::muted("not measured"));
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.add_space(18.0 + theme::S3);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(egui::Label::new(theme::dim(t.description)).wrap());
                        for p in &t.paths {
                            ui.label(theme::mono(p.display().to_string()).color(theme::MUTED));
                        }
                    });
                });
                ui.add_space(theme::S1);
            }
        });
        if let Some(r) = self.cleanup_result {
            w::card_titled(ui, "Last cleanup", |ui| {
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
            Some(Err(e)) => crate::ui_win::error_card(ui, e),
            Some(Ok(disks)) => {
                w::card_titled(ui, "Drives", |ui| {
                    w::rows(ui, disks, |ui, _, d| {
                        let st = match d.verdict {
                            Verdict::Good => w::Status::Ok,
                            Verdict::Warning => w::Status::Check,
                            Verdict::Failing => w::Status::Fix,
                            Verdict::Unknown => w::Status::NotChecked,
                        };
                        let mut facts: Vec<String> = vec![d.device.clone()];
                        if let Some(c) = d.capacity_bytes {
                            facts.push(human_bytes(c));
                        }
                        if let Some(t) = d.temperature_c {
                            facts.push(format!("{t} °C"));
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
                        let facts = facts.join("  ·  ");
                        let mut lines: Vec<&str> = vec![facts.as_str()];
                        lines.extend(d.notes.iter().map(|n| n.as_str()));
                        w::status_row(ui, Some(st), &d.model, &lines);
                    });
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::HEARTBEAT, "Not read yet", "Read deep drive health: remapped sectors, wear, temperature and age."),
        }
    }

    pub(crate) fn ui_disk_similar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            let mut d = self.similar_dist as f64;
            ui.allocate_ui(egui::vec2(ui.available_width().min(480.0), 0.0), |ui| {
                w::slider(ui, "Strictness (0 = same look, 12 = loosely similar)", &mut d, 0.0..=12.0, 1.0, "");
            });
            self.similar_dist = d as u32;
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
        if !r.groups.is_empty() {
            w::card_titled(ui, "Look-alike groups", |ui| {
                for (k, g) in r.groups.iter().take(200).enumerate() {
                    if k > 0 {
                        ui.add_space(theme::S1);
                        w::divider(ui);
                    }
                    for (i, img) in g.images.iter().enumerate() {
                        let tag = if i == 0 { "largest".to_string() } else { String::new() };
                        path_row(ui, &[(format!("{}x{}", img.width, img.height), theme::TEXT), (human_bytes(img.size), theme::MUTED), (tag, theme::OK)], &img.path);
                    }
                }
            });
        }
    }

    pub(crate) fn ui_disk_bad(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        w::card(ui, |ui| {
            if self.run_button(ui, "Check files") {
                let path = self.target_path();
                self.spawn(ctx, "Checking files", move |p| Msg::Bad(kitbag_core::media::find_bad_files(&path, p)));
            }
            ui.label(theme::muted("Checks pictures, PDFs, Office files, zip/7z/rar archives and programs."));
        });
        match &self.bad_files {
            Some(v) if v.is_empty() => empty_note(ui, "Nothing suspicious found."),
            Some(v) => {
                let shown: Vec<_> = v.iter().take(1000).collect();
                w::card_titled(ui, &format!("{} problem file(s)", v.len()), |ui| {
                    w::rows(ui, &shown, |ui, _, f| {
                        ui.label(theme::warn_text(&f.detail));
                        path_row(ui, &[], &f.path);
                    });
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::FILE_X, "No scan yet", "Look for files whose contents do not match their name, and pictures that are damaged."),
        }
    }

    pub(crate) fn ui_disk_empty(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        w::card(ui, |ui| {
            if self.run_button(ui, "Find empty folders") {
                let path = self.target_path();
                self.spawn(ctx, "Looking for empty folders", move |p| Msg::Empty(disk::find_empty_dirs(&path, p)));
            }
            ui.label(theme::muted("Only the top-most empty folder of each branch is listed. Nothing is deleted."));
        });
        match &self.empty_dirs {
            Some(v) if v.is_empty() => empty_note(ui, "No empty folders found."),
            Some(v) => {
                let shown: Vec<_> = v.iter().take(1000).collect();
                w::card_titled(ui, &format!("{} empty folders", v.len()), |ui| {
                    w::rows(ui, &shown, |ui, _, d| path_row(ui, &[], d));
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::FOLDER_DASHED, "No search yet", "Find folders that contain nothing at all."),
        }
    }

    // ------------------------------------------------------------ speed test
    pub(crate) fn ui_disk_speed(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            w::field_label(ui, "Test file size");
            ui.horizontal(|ui| {
                w::number_u64(ui, &mut self.speed_mb, 16, 4096, "MB", "Test file size (MB)", 110.0);
                if self.run_button(ui, "Run speed test") {
                    let (dir, mb) = (self.target_path(), self.speed_mb);
                    self.spawn(ctx, "Testing drive speed", move |p| Msg::Speed(disk::speed_test(&dir, mb, p)));
                }
            });
            ui.label(theme::muted("Writes a temporary file in the target folder, then deletes it. Pick a folder on the drive you want to test."));
        });
        match &self.speed {
            Some(Ok(r)) => {
                w::card_titled(ui, "Results", |ui| {
                    let speed_col = |mb: f64| if mb >= 400.0 { theme::OK } else if mb >= 100.0 { theme::ACCENT } else { theme::WARN };
                    crate::charts::tile_row(ui, &[
                        ("WRITE", format!("{:.0}", r.write_mb_s), "MB/s", speed_col(r.write_mb_s)),
                        ("READ", format!("{:.0}", r.read_mb_s), "MB/s", speed_col(r.read_mb_s)),
                        ("RANDOM 4K", format!("{:.0}", r.rand_read_4k_iops), "IOPS", theme::TEXT),
                    ]);
                    ui.add_space(theme::S3);
                    let top = r.write_mb_s.max(r.read_mb_s).max(1.0);
                    crate::charts::compare_bars(ui, &[
                        ("Sequential write", format!("{:.0} MB/s", r.write_mb_s), (r.write_mb_s / top) as f32, speed_col(r.write_mb_s)),
                        ("Sequential read", format!("{:.0} MB/s", r.read_mb_s), (r.read_mb_s / top) as f32, speed_col(r.read_mb_s)),
                    ]);
                    ui.add_space(theme::S1);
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
            w::field_label(ui, "Flag blocks slower than");
            ui.horizontal(|ui| {
                w::number_u64(ui, &mut self.scan_slow_ms, 50, 10_000, "ms", "Flag blocks slower than (ms)", 110.0);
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
            w::card_titled(ui, "Results", |ui| {
                ui.label(theme::dim(format!("Read {} files ({}){}", r.files, human_bytes(r.bytes), if r.cancelled { " - cancelled" } else { "" })));
                if r.errors.is_empty() && r.slow.is_empty() {
                    ui.horizontal(|ui| {
                        w::badge(ui, w::Status::Ok);
                        ui.label("No read problems found.");
                    });
                }
                for e in &r.errors {
                    w::status_row(ui, Some(w::Status::Fix), &e.path, &[&format!("Could not read at byte {}: {}", e.offset, e.detail)]);
                }
                for s in &r.slow {
                    w::status_row(ui, Some(w::Status::Check), &s.path, &[&format!("Slow at byte {}: {}", s.offset, s.detail)]);
                }
            });
        }
    }

    // ------------------------------------------------------------ long paths
    pub(crate) fn ui_disk_longpaths(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            w::field_label(ui, "Longer than");
            ui.horizontal(|ui| {
                w::number_usize(ui, &mut self.long_limit, 50, 32_000, "characters", "Longer than (characters)", 110.0);
                if self.run_button(ui, "Find long paths") {
                    let (path, limit) = (self.target_path(), self.long_limit);
                    self.spawn(ctx, "Checking path lengths", move |p| Msg::LongPaths(disk::find_long_paths(&path, limit, p)));
                }
            });
        });
        match &self.long_paths {
            Some(v) if v.is_empty() => empty_note(ui, "No paths over the limit."),
            Some(v) => {
                let shown: Vec<_> = v.iter().take(500).collect();
                w::card_titled(ui, &format!("{} paths over the limit", v.len()), |ui| {
                    w::rows(ui, &shown, |ui, _, (n, p)| path_row(ui, &[(format!("{n} chars"), theme::WARN)], p));
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::RULER, "No search yet", "Find paths longer than Windows' 260-character limit."),
        }
    }

    // ------------------------------------------------------------ permissions
    pub(crate) fn ui_disk_perms(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        w::card(ui, |ui| {
            if self.run_button(ui, "Show permissions") {
                let path = self.target_path();
                self.spawn(ctx, "Reading permissions", move |_| Msg::Perms(platform::permissions(&path)));
            }
        });
        match self.perms.clone() {
            Some(Ok(t)) => {
                w::card_titled(ui, "Who can access it", |ui| {
                    let saved = match w::command_output(ui, "perms-out", t.trim(), 360.0) {
                        w::OutputAction::SaveText => Some(kitbag_core::export::save("Permissions", t.trim(), false)),
                        w::OutputAction::SaveHtml => Some(kitbag_core::export::save("Permissions", t.trim(), true)),
                        _ => None,
                    };
                    if let Some(r) = saved {
                        let until = ui.input(|i| i.time) + 4.0;
                        let (ok, text) = match r {
                            Ok(p) => (true, format!("Saved {}", p.display())),
                            Err(e) => (false, e),
                        };
                        self.toasts.push(w::Toast { ok, text, until });
                    }
                });
            }
            Some(Err(e)) => empty_note(ui, &e),
            None => crate::charts::empty_state(ui, egui_phosphor::regular::LOCK, "Nothing shown yet", "Enter a file or folder in the path bar to see exactly who can access it."),
        }
    }
}

/// A proportional bar whose filled length is exactly `frac` of the track (egui's own progress
/// bar enforces a minimum width, which made small and large folders look alike).
fn size_bar(ui: &mut egui::Ui, frac: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, theme::BAR_H), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::BAR_H / 2.0, theme::BORDER);
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { 2.0 } else { 0.0 });
    if w > 0.0 {
        p.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(w, rect.height())), theme::BAR_H / 2.0, theme::ACCENT);
    }
}

/// Folder tree: size bar + percentage of the whole scan, expandable.
fn tree_ui(ui: &mut egui::Ui, node: &DirNode, total: u64, is_root: bool) {
    let frac = if total > 0 { node.size as f32 / total as f32 } else { 0.0 };
    let header = |ui: &mut egui::Ui| {
        size_bar(ui, frac);
        ui.label(mono(format!("{:>9} {:>5.1}%", human_bytes(node.size), frac * 100.0)).color(theme::TEXT));
        ui.label(RichText::new(&node.name).color(theme::TEXT));
        if w::button_compact(ui, w::Kind::Ghost, egui_phosphor::regular::FOLDER_OPEN, "").tip(format!("Open {}", node.name)).clicked() {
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
