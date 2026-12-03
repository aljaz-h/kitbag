//! Settings and About pages.

use crate::pages::Page;
use crate::{theme, App};
use eframe::egui::{self, RichText};
use egui_phosphor::regular as ic;
use kitbag_core::{platform, settings};

const REPO: &str = "https://github.com/aljaz-h/kitbag";
const LICENSE_TEXT: &str = include_str!("../../../LICENSE");

/// Who gets thanked. Edit here; the About page and `kb --about` style text both read from it.
pub const CREDITS: &[(&str, &str)] = &[
    ("Kitbag", "written by aljaz-h, with the help of Claude (Anthropic)"),
    ("Rust", "the language Kitbag is written in (rust-lang.org)"),
    ("egui and eframe", "the interface toolkit, by Emil Ernerfeldt and contributors (MIT or Apache-2.0)"),
    ("Phosphor Icons", "the icons in the interface, by Helena Zhang and Tobias Fried (MIT)"),
    ("Inter", "the interface font, by Rasmus Andersson and the Inter Project Authors (SIL Open Font License 1.1; embedded without its private-use glyphs)"),
    ("JetBrains Mono", "the font for paths, commands and output, by the JetBrains Mono Project Authors (SIL Open Font License 1.1; embedded without its private-use glyphs)"),
    ("Crates", "sysinfo, ureq, serde, rustls and many more; every one is listed with its licence in THIRD-PARTY-LICENSES.html"),
    ("Microsoft Sysinternals", "Process Explorer, Autoruns, TCPView and friends. Not included; the Toolbox starts them if you add them"),
    ("smartmontools", "smartctl, included unmodified in the release zip and installer (tools folder) for deeper drive checks. GPL-2.0-or-later; licence text and source link are in the same folder"),
    ("Data services", "ipinfo.io (public IP), Cloudflare (speed test) and the Windows connectivity check. Each only when you click"),
];

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn commit() -> &'static str {
    option_env!("KITBAG_COMMIT").map(|c| &c[..c.len().min(7)]).unwrap_or("unknown")
}

/// Plain text for tickets: version, build, licence, folders.
pub fn about_text() -> String {
    let mode = if platform::installed() { "installed" } else { "portable" };
    let mut s = format!(
        "Kitbag {}\nBuild: {} ({} {})\nMode: {mode}\nLicence: GPL-3.0-or-later, no warranty\nSource: {REPO}\n",
        version(),
        commit(),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    if let Some(p) = settings::Settings::location() {
        s.push_str(&format!("Settings file: {}\n", p.display()));
    }
    s.push_str(&format!("Reports folder: {}\n", kitbag_core::export::reports_dir().display()));
    s
}

impl App {
    fn save_settings(&mut self) {
        let _ = self.settings.save();
    }

    // -------------------------------------------------------------- settings

    pub(crate) fn ui_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let pol = kitbag_core::policy::current();

        crate::widgets::section(ui, "Appearance and accessibility");
        crate::widgets::card(ui, |ui| {
            let mut zoom = ctx.zoom_factor();
            ui.horizontal(|ui| {
                ui.label("Text and interface size");
                let r = ui.add(egui::Slider::new(&mut zoom, settings::ZOOM_MIN..=settings::ZOOM_MAX).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).step_by(0.05));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Slider, true, "Text and interface size"));
                if r.changed() {
                    ctx.set_zoom_factor(zoom);
                    self.settings.zoom = zoom;
                    self.save_settings();
                }
                if ui.button("Reset").clicked() {
                    ctx.set_zoom_factor(1.0);
                    self.settings.zoom = 1.0;
                    self.save_settings();
                }
            });
            ui.label(theme::muted("Ctrl and + or - (Ctrl and mouse wheel) also change the size, and Ctrl+0 resets it."));
            ui.add_space(4.0);
            let mut hc = self.settings.high_contrast;
            if ui.checkbox(&mut hc, "High contrast (white text, strong borders)").changed() {
                self.settings.high_contrast = hc;
                theme::apply(ctx, hc, self.settings.reduce_motion);
                self.save_settings();
            }
            let mut rm = self.settings.reduce_motion;
            if ui.checkbox(&mut rm, "Reduce motion (no fading or sliding)").changed() {
                self.settings.reduce_motion = rm;
                theme::apply(ctx, self.settings.high_contrast, rm);
                self.save_settings();
            }
        });

        crate::widgets::section(ui, "Keyboard");
        crate::widgets::card(ui, |ui| {
            egui::Grid::new("keys").num_columns(2).show(ui, |ui| {
                for (k, what) in [
                    ("Tab, Shift+Tab", "move between buttons, boxes and list items"),
                    ("Enter or Space", "press the focused button or open the focused item"),
                    ("Ctrl+K", "jump to any tool by typing part of its name"),
                    ("Ctrl + / Ctrl -", "make everything larger or smaller"),
                    ("Esc", "close a window or the tool finder"),
                ] {
                    ui.label(RichText::new(k).family(crate::theme::semibold_family()));
                    ui.label(what);
                    ui.end_row();
                }
            });
            ui.label(theme::muted("Kitbag tells screen readers (such as Narrator and NVDA) what each control is. Findings always carry a word (Problem, Check, OK), never only a colour."));
        });

        crate::widgets::section(ui, "Start");
        crate::widgets::card(ui, |ui| {
            let current = self.settings.start_page.as_deref().and_then(Page::from_id);
            ui.horizontal(|ui| {
                ui.label("Open this page when Kitbag starts");
                egui::ComboBox::from_id_salt("start-page").width(260.0).selected_text(current.map(|p| p.title()).unwrap_or("Home")).show_ui(ui, |ui| {
                    if ui.selectable_label(current.is_none(), "Home").clicked() {
                        self.settings.start_page = None;
                        self.save_settings();
                    }
                    for p in Page::all() {
                        if p == Page::Home || p == Page::Settings || p == Page::About {
                            continue;
                        }
                        if ui.selectable_label(current == Some(p), p.title()).clicked() {
                            self.settings.start_page = Some(p.id());
                            self.save_settings();
                        }
                    }
                })
                .response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, "Open this page when Kitbag starts"));
            });
        });

        crate::widgets::section(ui, "Updates and network");
        crate::widgets::card(ui, |ui| {
            let proxy = kitbag_core::http::resolve_proxy();
            ui.label(format!("Proxy: {}  ({})", proxy.url.as_deref().map(kitbag_core::http::redact_proxy).unwrap_or_else(|| "none".into()), proxy.source));
            if pol.updates_disabled() || pol.network_lookups_disabled() {
                ui.label(theme::warn_text(format!("{}  Your organisation limits internet lookups or update checks.", ic::BUILDINGS)));
            }
            ui.label(theme::muted("Kitbag never contacts the internet on its own, except the once-a-day update check if you turn it on. The proxy and that switch are on the Diagnostics page."));
            if crate::widgets::btn(ui, ic::ARROW_SQUARE_OUT, "Open diagnostics and updates").clicked() {
                self.go(Page::Support);
            }
        });

        crate::widgets::section(ui, "Your data");
        crate::widgets::card(ui, |ui| {
            let loc = settings::Settings::location();
            ui.label(theme::muted(format!("Settings file: {}", loc.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(none)".into()))).monospace());
            ui.label(theme::muted(format!("Reports, notes and snapshots: {}", kitbag_core::export::reports_dir().display())).monospace());
            ui.horizontal_wrapped(|ui| {
                if crate::widgets::btn(ui, ic::FOLDER_OPEN, "Open reports folder").clicked() {
                    let d = kitbag_core::export::reports_dir();
                    let _ = std::fs::create_dir_all(&d);
                    platform::open_in_explorer(&d);
                }
                if crate::widgets::btn(ui, ic::BROOM, "Clear pinned and recent tools").clicked() {
                    self.settings.favourites.clear();
                    self.settings.recents.clear();
                    self.save_settings();
                }
                if crate::widgets::btn(ui, ic::ARROW_COUNTER_CLOCKWISE, "Reset all settings").clicked() {
                    let keep_proxy = self.settings.proxy.clone();
                    self.settings = settings::Settings::default();
                    self.settings.proxy = keep_proxy;
                    ctx.set_zoom_factor(1.0);
                    theme::apply(ctx, false, false);
                    self.save_settings();
                }
            });
            ui.label(theme::muted("Nothing here is sent anywhere. Delete the files to remove them."));
        });
    }

    // -------------------------------------------------------------- about

    fn about_logo(&mut self, ctx: &egui::Context) -> egui::TextureHandle {
        if let Some(t) = &self.about_tex {
            return t.clone();
        }
        let icon = crate::window_icon();
        let img = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
        let t = ctx.load_texture("kitbag-logo", img, egui::TextureOptions::LINEAR);
        self.about_tex = Some(t.clone());
        t
    }

    pub(crate) fn ui_about(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let logo = self.about_logo(ctx);
        crate::widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(egui::Image::new(&logo).fit_to_exact_size(egui::vec2(72.0, 72.0)));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Kitbag logo: a first-aid toolbox"));
                ui.vertical(|ui| {
                    ui.label(RichText::new("Kitbag").size(26.0).family(crate::theme::semibold_family()).color(theme::ACCENT));
                    ui.label("A portable IT troubleshooting toolkit for Windows.");
                    ui.label(theme::muted(format!("Version {}  (build {})  {}", version(), commit(), if platform::installed() { "installed" } else { "portable" })));
                });
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if crate::widgets::btn(ui, ic::COPY, "Copy version info").clicked() {
                    ui.ctx().copy_text(about_text());
                }
                if crate::widgets::btn(ui, ic::GITHUB_LOGO, "Source code").clicked() {
                    platform::open_url(REPO);
                }
                if crate::widgets::btn(ui, ic::BUG, "Report an issue").clicked() {
                    platform::open_url(&format!("{REPO}/issues/new"));
                }
                if crate::widgets::btn(ui, ic::ARROW_CIRCLE_UP, "Check for updates").clicked() {
                    self.go(Page::Support);
                }
            });
        });

        crate::widgets::section(ui, "Licence");
        crate::widgets::card(ui, |ui| {
            ui.label("Kitbag is free software: you can redistribute it and change it under the terms of the GNU General Public License, version 3 or (at your option) any later version.");
            ui.label("It is distributed in the hope that it will be useful, but without any warranty; without even the implied warranty of merchantability or fitness for a particular purpose. You use it, and the repairs it can run, at your own risk.");
            ui.horizontal_wrapped(|ui| {
                if crate::widgets::btn(ui, ic::SCALES, "Read the full licence").clicked() {
                    self.license_open = true;
                }
                if crate::widgets::btn(ui, ic::PACKAGE, "Licences of the parts Kitbag is built from").clicked() {
                    match third_party_file() {
                        Some(p) => platform::open_url(&p.display().to_string()),
                        None => platform::open_url(&format!("{REPO}/releases/latest")),
                    }
                }
            });
            if third_party_file().is_none() {
                ui.label(theme::muted("THIRD-PARTY-LICENSES.html was not found next to this program; the button opens the download page, where it is part of every release."));
            }
        });

        crate::widgets::section(ui, "Credits");
        crate::widgets::card(ui, |ui| {
            egui::Grid::new("credits").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                for (who, what) in CREDITS {
                    ui.label(RichText::new(*who).family(crate::theme::semibold_family()));
                    ui.label(*what);
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.label(theme::muted("Product and company names belong to their owners. Kitbag is not affiliated with or endorsed by any of them."));
        });

        crate::widgets::section(ui, "Privacy");
        crate::widgets::card(ui, |ui| {
            ui.label("Kitbag has no telemetry, no account and no background network activity. It contacts the internet only when you click a feature that needs it (public IP, connection test, speed test, update check). Reports, notes and snapshots stay in the folder shown in Settings.");
            ui.label(theme::muted("Every change Kitbag makes to a PC is written to a local audit log."));
        });
    }

    /// The licence text in its own window.
    pub(crate) fn license_window(&mut self, ctx: &egui::Context) {
        if !self.license_open {
            return;
        }
        let mut open = true;
        egui::Window::new("GNU General Public License, version 3").open(&mut open).default_size([640.0, 480.0]).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.monospace(LICENSE_TEXT);
            });
        });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.license_open = false;
        }
    }
}

fn third_party_file() -> Option<std::path::PathBuf> {
    let dir = platform::exe_dir()?;
    ["THIRD-PARTY-LICENSES.html", "docs/THIRD-PARTY-LICENSES.html"].iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_text_has_version_and_licence() {
        let t = about_text();
        assert!(t.contains(version()));
        assert!(t.contains("GPL-3.0-or-later"));
    }

    #[test]
    fn licence_text_is_the_gpl() {
        assert!(LICENSE_TEXT.contains("GNU GENERAL PUBLIC LICENSE"));
        assert!(LICENSE_TEXT.contains("Version 3"));
    }
}
