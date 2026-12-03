//! The in-app update card: Update now, progress, verify, install, restart and what to do when
//! something goes wrong. The rules (signatures, rollback, policy) live in `kitbag_core::selfupdate`.

use crate::theme;
use crate::{App, Msg};
use eframe::egui::{self, RichText};
use egui_phosphor::regular as ic;
use kitbag_core::selfupdate::apply::{self, ApplyError, StartOutcome};
use kitbag_core::selfupdate::download::Progress;
use kitbag_core::selfupdate::flow::{self, Launched};
use kitbag_core::selfupdate::{self, InstallKind};
use kitbag_core::update::Info;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Downloading,
    Installing,
}

pub enum UpdMsg {
    Phase(Phase),
    /// Files are in place; waiting for the person to restart.
    Installed { to: String },
    /// The installer helper was started with administrator rights; this window should close.
    MsiStarted,
    Failed { text: String, needs_admin: bool, cancelled: bool },
}

#[derive(Default)]
pub enum UpdState {
    #[default]
    Idle,
    Working { phase: Phase, progress: Arc<Progress> },
    Installed { to: String },
    Restarting(Box<Launched>),
    /// The new version did not confirm. `waiting` = still running but slow.
    StartProblem { text: String, launched: Option<Box<Launched>> },
    Failed { text: String, needs_admin: bool },
    MsiHandoff,
}

fn own_exe_name() -> String {
    std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "kitbag.exe".into())
}

fn size_text(bytes: u64) -> String {
    if bytes == 0 {
        "size unknown".into()
    } else {
        kitbag_core::system::human_bytes(bytes)
    }
}

impl App {
    /// Called for every `Msg::Upd`.
    pub(crate) fn on_upd_msg(&mut self, ctx: &egui::Context, m: UpdMsg) {
        match m {
            UpdMsg::Phase(p) => {
                if let UpdState::Working { phase, .. } = &mut self.upd {
                    *phase = p;
                }
            }
            UpdMsg::Installed { to } => self.upd = UpdState::Installed { to },
            UpdMsg::MsiStarted => {
                self.upd = UpdState::MsiHandoff;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            UpdMsg::Failed { text, needs_admin, cancelled } => {
                self.upd = if cancelled { UpdState::Idle } else { UpdState::Failed { text, needs_admin } };
            }
        }
    }

    /// Can the program be restarted right now? Not while a fix, scan or test is running.
    fn can_restart(&self) -> bool {
        !self.busy
    }

    fn start_update(&mut self, ctx: &egui::Context, info: Info) {
        let progress = Progress::new();
        self.upd = UpdState::Working { phase: Phase::Downloading, progress: progress.clone() };
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let exe_name = own_exe_name();
        std::thread::spawn(move || {
            let send = |m: UpdMsg| {
                let _ = tx.send(Msg::Upd(m));
                ctx.request_repaint();
            };
            let fail = |text: String, needs_admin: bool| {
                let cancelled = text == selfupdate::download::CANCELLED;
                send(UpdMsg::Failed { text, needs_admin, cancelled });
            };
            let key = match selfupdate::verify::builtin_key() {
                Ok(k) => k,
                Err(e) => return fail(e, false),
            };
            let kind = selfupdate::install_kind();
            let current = env!("CARGO_PKG_VERSION");
            let v = match flow::download_verified(&info, kind, current, &key, &progress) {
                Ok(v) => v,
                Err(e) => return fail(e, false),
            };
            send(UpdMsg::Phase(Phase::Installing));
            match kind {
                InstallKind::Portable => {
                    let Some(app) = std::env::current_exe().ok().and_then(|e| apply::app_dir_for(&e)) else {
                        return fail("Could not find Kitbag's folder.".into(), false);
                    };
                    match flow::install_portable(&app, &exe_name, &v, current, apply::Hooks::default()) {
                        Ok(()) => send(UpdMsg::Installed { to: v.version.clone() }),
                        Err(ApplyError::NotWritable(w)) => fail(ApplyError::NotWritable(w).to_string(), true),
                        Err(e) => fail(e.to_string(), false),
                    }
                }
                InstallKind::Msi => match selfupdate::msi::prepare(&v).and_then(|(m, s)| selfupdate::msi::launch_elevated(&m, &s, &v.version)) {
                    Ok(()) => send(UpdMsg::MsiStarted),
                    Err(e) => fail(e, false),
                },
            }
        });
    }

    /// Per-frame housekeeping: watch a restarting update.
    pub(crate) fn upd_tick(&mut self, ctx: &egui::Context) {
        let outcome = match &mut self.upd {
            UpdState::Restarting(l) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                l.poll()
            }
            UpdState::StartProblem { launched: Some(l), .. } => {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
                match l.poll() {
                    Some(StartOutcome::Started) => Some(StartOutcome::Started),
                    _ => None,
                }
            }
            _ => None,
        };
        let Some(o) = outcome else { return };
        let prev = std::mem::take(&mut self.upd);
        let launched = match prev {
            UpdState::Restarting(l) => Some(l),
            UpdState::StartProblem { launched, .. } => launched,
            _ => None,
        };
        match o {
            StartOutcome::Started => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            StartOutcome::Exited(code) => {
                let restored = launched.map(|l| l.restore_previous());
                let tail = match restored {
                    Some(Ok(())) => "The previous version was restored.".to_string(),
                    Some(Err(e)) => format!("Restoring the previous version also failed ({e}). Run \"kb update --recover\" or see the recovery steps in the guide."),
                    None => String::new(),
                };
                self.upd = UpdState::StartProblem { text: format!("The new version closed right after starting (code {}). {tail}", code.map(|c| c.to_string()).unwrap_or_else(|| "none".into())), launched: None };
            }
            StartOutcome::TimedOut => {
                self.upd = UpdState::StartProblem {
                    text: "The new version has not reported that it started yet. Antivirus can take a few minutes to scan a new program; you can keep waiting, or go back to the previous version.".into(),
                    launched,
                };
            }
        }
    }

    /// The card shown on the Support page (and, in short form, on Home).
    pub(crate) fn update_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, i: &Info) {
        let current = env!("CARGO_PKG_VERSION");
        let kind = selfupdate::install_kind();
        let key_ok = selfupdate::verify::builtin_key().is_ok();
        let policy_block = selfupdate::allowed().err();
        ui.add_space(6.0);
        ui.label(RichText::new(format!("Version {} is available (you have {current})", i.version)).family(crate::theme::semibold_family()).color(theme::OK));
        if i.published.len() >= 10 {
            ui.label(theme::muted(format!("Published {}", &i.published[..10])));
        }
        match kind {
            InstallKind::Portable => ui.label(theme::muted(format!("Download: {}", size_text(i.size)))),
            InstallKind::Msi => ui.label(theme::muted(format!("Download: {} (installer; Windows asks for administrator permission)", size_text(i.msi_size)))),
        };
        if !i.notes.is_empty() {
            egui::CollapsingHeader::new("What's new").id_salt("upd-notes").default_open(true).show(ui, |ui| {
                ui.label(theme::muted(i.notes.chars().take(1500).collect::<String>()));
            });
        }
        let mut start = false;
        let mut dismiss_failed = false;
        let mut restart = false;
        let mut wait_more = false;
        let mut restore = false;
        let mut admin = false;
        match &self.upd {
            UpdState::Idle => {
                if let Some(why) = &policy_block {
                    ui.label(theme::warn_text(why));
                } else if !key_ok {
                    ui.label(theme::warn_text("This copy of Kitbag cannot install updates by itself (it has no signing key built in). Use the release page and update by hand."));
                }
                ui.horizontal(|ui| {
                    let can = policy_block.is_none() && key_ok;
                    let r = ui.add_enabled(can, egui::Button::new(RichText::new(format!("{}  Update now", ic::DOWNLOAD_SIMPLE)).family(crate::theme::semibold_family())));
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, can, "Update now"));
                    if r.clicked() {
                        start = true;
                    }
                    if !i.page.is_empty() && crate::widgets::btn(ui, ic::ARROW_SQUARE_OUT, "Open release page").clicked() {
                        kitbag_core::platform::open_url(&i.page);
                    }
                });
                ui.label(theme::muted("Only a file signed by Kitbag's release key is ever installed. Your settings, notes, snapshots and reports are not touched."));
            }
            UpdState::Working { phase, progress } => {
                let (label, frac) = match phase {
                    Phase::Downloading if progress.fraction() >= 1.0 => ("Checking size, checksum and signature...", None),
                    Phase::Downloading => ("Downloading...", Some(progress.fraction())),
                    Phase::Installing => ("Installing...", None),
                };
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(label);
                });
                match frac {
                    Some(f) => {
                        ui.add(egui::ProgressBar::new(f).show_percentage());
                    }
                    None => {
                        ui.add(egui::ProgressBar::new(1.0).animate(true));
                    }
                }
                if *phase == Phase::Downloading && crate::widgets::btn(ui, ic::X, "Cancel").clicked() {
                    progress.cancel();
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            UpdState::Installed { to } => {
                ui.label(theme::ok_text(format!("{}  Version {to} is installed and checked.", ic::CHECK_CIRCLE)));
                if self.can_restart() {
                    ui.label(theme::muted("Restart to start using it. The old version is kept until the new one has started."));
                } else {
                    ui.label(theme::warn_text("A fix, scan or test is still running. Restart is available when it finishes."));
                }
                let can = self.can_restart();
                let r = ui.add_enabled(can, egui::Button::new(RichText::new(format!("{}  Restart now", ic::ARROW_CLOCKWISE)).family(crate::theme::semibold_family())));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, can, "Restart now"));
                if r.clicked() {
                    restart = true;
                }
            }
            UpdState::Restarting(l) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("Starting the new version... ({} s)", l.waited().as_secs()));
                });
                ui.label(theme::muted("This can take a while if antivirus is scanning the new program."));
            }
            UpdState::StartProblem { text, launched } => {
                ui.label(theme::warn_text(format!("{}  {text}", ic::WARNING)));
                ui.horizontal(|ui| {
                    if launched.is_some() {
                        if crate::widgets::btn(ui, ic::HOURGLASS, "Keep waiting").clicked() {
                            wait_more = true;
                        }
                        if crate::widgets::btn(ui, ic::ARROW_COUNTER_CLOCKWISE, "Go back to the previous version").clicked() {
                            restore = true;
                        }
                    } else if crate::widgets::btn(ui, ic::X, "Close").clicked() {
                        dismiss_failed = true;
                    }
                });
            }
            UpdState::Failed { text, needs_admin } => {
                ui.label(theme::warn_text(format!("{}  {text}", ic::WARNING)));
                ui.horizontal(|ui| {
                    if *needs_admin && crate::widgets::btn(ui, ic::SHIELD_CHECK, "Restart as administrator").clicked() {
                        admin = true;
                    }
                    if crate::widgets::btn(ui, ic::ARROW_CLOCKWISE, "Retry").clicked() {
                        start = true;
                    }
                    if !i.page.is_empty() && crate::widgets::btn(ui, ic::ARROW_SQUARE_OUT, "Open release page").clicked() {
                        kitbag_core::platform::open_url(&i.page);
                    }
                    if crate::widgets::btn(ui, ic::X, "Later").clicked() {
                        dismiss_failed = true;
                    }
                });
            }
            UpdState::MsiHandoff => {
                ui.label("The installer is starting. Kitbag closes now; start it again from the Start menu when the installer is done.");
            }
        }
        if start {
            self.start_update(ctx, i.clone());
        }
        if dismiss_failed {
            self.upd = UpdState::Idle;
        }
        if restart {
            let exe = own_exe_name();
            let Some(app) = std::env::current_exe().ok().and_then(|e| apply::app_dir_for(&e)) else { return };
            let to = match &self.upd {
                UpdState::Installed { to } => to.clone(),
                _ => return,
            };
            match flow::launch_new(&app, &exe, &to) {
                Ok(l) => self.upd = UpdState::Restarting(Box::new(l)),
                Err(e) => self.upd = UpdState::Failed { text: e, needs_admin: false },
            }
        }
        if wait_more {
            if let UpdState::StartProblem { launched: Some(l), .. } = std::mem::take(&mut self.upd) {
                self.upd = UpdState::Restarting(l);
            }
        }
        if restore {
            if let UpdState::StartProblem { launched: Some(l), .. } = std::mem::take(&mut self.upd) {
                self.upd = UpdState::StartProblem {
                    text: match l.restore_previous() {
                        Ok(()) => "The previous version was restored. Nothing else was changed.".to_string(),
                        Err(e) => format!("Restoring failed ({e}). Run \"kb update --recover\" or see the recovery steps in the guide."),
                    },
                    launched: None,
                };
            }
        }
        if admin && kitbag_core::platform::restart_elevated().is_ok() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Small indicator for the status bar.
    pub(crate) fn upd_indicator(&mut self, ui: &mut egui::Ui) {
        let text = match &self.upd {
            UpdState::Working { phase: Phase::Downloading, progress } => Some(format!("{}  Downloading update {}%", ic::DOWNLOAD_SIMPLE, (progress.fraction() * 100.0) as u32)),
            UpdState::Working { .. } => Some(format!("{}  Installing update...", ic::DOWNLOAD_SIMPLE)),
            UpdState::Installed { to } => Some(format!("{}  Version {to} ready: restart", ic::ARROW_CLOCKWISE)),
            UpdState::Restarting(_) => Some(format!("{}  Starting new version...", ic::ARROW_CLOCKWISE)),
            UpdState::StartProblem { .. } | UpdState::Failed { .. } => Some(format!("{}  Update problem", ic::WARNING)),
            _ => match &self.update_status {
                Some(Ok(kitbag_core::update::Status::Available(i))) => Some(format!("{}  Update available: {}", ic::ARROW_CIRCLE_UP, i.version)),
                _ => None,
            },
        };
        if let Some(t) = text {
            let r = ui.add(egui::Label::new(RichText::new(&t).color(theme::ACCENT)).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t.clone()));
            if r.clicked() {
                self.go(crate::pages::Page::Support);
            }
        }
    }
}
