//! Settings and About pages.

use crate::pages::Page;
use crate::{theme, App};
use eframe::egui;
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

        crate::widgets::card_titled(ui, "Appearance and accessibility", |ui| {
            let mut pct = (ctx.zoom_factor() as f64 * 100.0).round();
            ui.horizontal(|ui| {
                ui.allocate_ui(egui::vec2(ui.available_width().min(480.0), 0.0), |ui| {
                    let r = crate::widgets::slider(ui, "Text and interface size", &mut pct, settings::ZOOM_MIN as f64 * 100.0..=settings::ZOOM_MAX as f64 * 100.0, 5.0, "%");
                    if r.changed() {
                        let zoom = (pct / 100.0) as f32;
                        ctx.set_zoom_factor(zoom);
                        self.settings.zoom = zoom;
                        self.save_settings();
                    }
                });
                if crate::widgets::btn(ui, "", "Reset").clicked() {
                    ctx.set_zoom_factor(1.0);
                    self.settings.zoom = 1.0;
                    self.save_settings();
                }
            });
            ui.label(theme::muted("Ctrl and + or - (Ctrl and mouse wheel) also change the size, and Ctrl+0 resets it."));
            ui.add_space(theme::S1);
            let mut hc = self.settings.high_contrast;
            if crate::widgets::switch(ui, &mut hc, "High contrast (white text, strong borders)").changed() {
                self.settings.high_contrast = hc;
                theme::apply(ctx, hc, self.settings.reduce_motion);
                self.save_settings();
            }
            let mut rm = self.settings.reduce_motion;
            if crate::widgets::switch(ui, &mut rm, "Reduce motion (no fading or sliding)").changed() {
                self.settings.reduce_motion = rm;
                theme::apply(ctx, self.settings.high_contrast, rm);
                self.save_settings();
            }
        });

        crate::widgets::card_titled(ui, "Keyboard", |ui| {
            crate::widgets::kv_list(ui, &[
                ("Tab, Shift+Tab", "move between buttons, boxes and list items".to_string()),
                ("Enter or Space", "press the focused button or open the focused item".to_string()),
                ("Ctrl+K", "jump to any tool by typing part of its name".to_string()),
                ("Ctrl + / Ctrl -", "make everything larger or smaller".to_string()),
                ("Esc", "close a dialog or the tool finder".to_string()),
                ("Right-click a table row", "copy the row".to_string()),
            ]);
            ui.label(theme::muted("Kitbag tells screen readers (such as Narrator and NVDA) what each control is. Findings always carry a word (Fix, Check, OK), never only a colour."));
        });

        crate::widgets::card_titled(ui, "Start", |ui| {
            let current = self.settings.start_page.as_deref().and_then(Page::from_id);
            let pages: Vec<Page> = std::iter::once(Page::Home).chain(Page::all().into_iter().filter(|p| !matches!(p, Page::Home | Page::Settings | Page::About | Page::Gallery))).collect();
            let names: Vec<&str> = pages.iter().map(|p| p.title()).collect();
            let mut sel = current.and_then(|c| pages.iter().position(|p| *p == c)).unwrap_or(0);
            crate::widgets::field_label(ui, "Open this page when Kitbag starts");
            if crate::widgets::dropdown(ui, "start-page", &mut sel, &names, ui.available_width().min(360.0)).changed() || pages.get(sel).copied() != Some(current.unwrap_or(Page::Home)) {
                self.settings.start_page = match pages.get(sel) {
                    Some(Page::Home) | None => None,
                    Some(p) => Some(p.id()),
                };
                self.save_settings();
            }
        });

        crate::widgets::card_titled(ui, "Updates and network", |ui| {
            let proxy = kitbag_core::http::resolve_proxy();
            crate::widgets::kv_list(ui, &[("Proxy", proxy.url.as_deref().map(kitbag_core::http::redact_proxy).unwrap_or_else(|| "none".into())), ("Proxy comes from", proxy.source.to_string())]);
            if pol.updates_disabled() || pol.network_lookups_disabled() {
                ui.label(theme::warn_text("Your organisation limits internet lookups or update checks."));
            }
            ui.add(egui::Label::new(theme::muted("Kitbag never contacts the internet on its own, except the once-a-day update check if you turn it on. The proxy and that switch are on the Diagnostics page.")).wrap());
            if crate::widgets::btn(ui, ic::ARROW_SQUARE_OUT, "Open diagnostics and updates").clicked() {
                self.go(Page::Support);
            }
        });

        crate::widgets::card_titled(ui, "Your data", |ui| {
            let loc = settings::Settings::location();
            crate::widgets::kv_list(ui, &[
                ("Settings file", loc.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(none)".into())),
                ("Reports, notes and snapshots", kitbag_core::export::reports_dir().display().to_string()),
            ]);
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
                    ui.label(theme::semibold("Kitbag", theme::T_STAT).color(theme::TEXT));
                    ui.label("A portable IT troubleshooting toolkit for Windows.");
                    ui.label(theme::muted(format!("Version {}  (build {})  {}", version(), commit(), if platform::installed() { "installed" } else { "portable" })));
                });
            });
            ui.add_space(theme::S2);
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

        crate::widgets::card_titled(ui, "Licence", |ui| {
            ui.add(egui::Label::new("Kitbag is free software: you can redistribute it and change it under the terms of the GNU General Public License, version 3 or (at your option) any later version.").wrap());
            ui.add(egui::Label::new("It is distributed in the hope that it will be useful, but without any warranty; without even the implied warranty of merchantability or fitness for a particular purpose. You use it, and the repairs it can run, at your own risk.").wrap());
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

        crate::widgets::card_titled(ui, "Credits", |ui| {
            crate::widgets::rows(ui, CREDITS, |ui, _, (who, what)| {
                ui.label(theme::semibold(*who, theme::T_BODY).color(theme::TEXT));
                ui.add(egui::Label::new(theme::dim(*what)).wrap());
            });
            ui.add_space(theme::S1);
            ui.label(theme::muted("Product and company names belong to their owners. Kitbag is not affiliated with or endorsed by any of them."));
        });

        crate::widgets::card_titled(ui, "Privacy", |ui| {
            ui.add(egui::Label::new("Kitbag has no telemetry, no account and no background network activity. It contacts the internet only when you click a feature that needs it (public IP, connection test, speed test, update check). Reports, notes and snapshots stay in the folder shown in Settings.").wrap());
            ui.label(theme::muted("Every change Kitbag makes to a PC is written to a local audit log."));
        });
    }

    /// The licence text in its own window.
    pub(crate) fn license_window(&mut self, ctx: &egui::Context) {
        if !self.license_open {
            return;
        }
        let closed = crate::widgets::dialog(ctx, "licence-dialog", "GNU General Public License, version 3", 680.0, |ui| {
            egui::Frame::none().fill(theme::OUTPUT).stroke(egui::Stroke::new(1.0_f32, theme::BORDER)).rounding(theme::R_CONTROL).inner_margin(theme::S3).show(ui, |ui| {
                egui::ScrollArea::vertical().max_height((ui.ctx().screen_rect().height() - 260.0).max(200.0)).show(ui, |ui| {
                    ui.add(egui::Label::new(theme::mono(LICENSE_TEXT).color(theme::TEXT)).selectable(true).wrap());
                });
            });
            ui.add_space(theme::S2);
            if crate::widgets::primary(ui, "", "Close").clicked() {
                ui.data_mut(|d| d.insert_temp(egui::Id::new("licence-close"), true));
            }
        });
        let button = ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("licence-close"))).unwrap_or(false);
        if closed || button {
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
