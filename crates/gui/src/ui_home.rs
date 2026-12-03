//! Home: this PC in one line, the worst problem with its fix, what else to check,
//! what passed, and live usage beside the processor graph.

use crate::charts::health_status;
use crate::pages::Page;
use crate::ui_new::section_page;
use crate::widgets::{self as w, Severity, Tip};
use crate::{theme, App};
use eframe::egui;
use egui_phosphor::regular as ic;
use kitbag_core::healthreport::{Health, HealthItem, HealthSection};
use kitbag_core::system::{human_bytes, human_duration};

/// The action that fixes (or leads to fixing) a health area: button label and page.
fn fix_action(section_id: &str) -> Option<(&'static str, Page)> {
    Some(match section_id {
        "storage" => ("Free up space", Page::DiskCleanup),
        "memory" => ("See what uses memory", Page::SysProcs),
        "security" => ("Review security", Page::SysSecurity),
        "updates" => ("Check updates", Page::DiagUpdate),
        "battery" => ("Check battery", Page::SysBattery),
        "startup" => ("Review start-up", Page::SysStartup),
        "services" => ("Review services", Page::SysServices),
        "events" => ("See the errors", Page::SysEvents),
        _ => return None,
    })
}

fn severity(h: Health) -> Severity {
    if h == Health::Bad {
        Severity::Fix
    } else {
        Severity::Check
    }
}

impl App {
    pub(crate) fn ui_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::ui_sys::ensure_live_sampler(self, ctx);
        let (running, report) = self.health_snapshot();
        let s = self.summary.clone();
        let mut goto: Option<Page> = None;
        let mut recheck = false;

        // ---- header: this PC in one line ----
        let line = [s.os.clone(), if s.cpu_brand.trim().is_empty() { format!("{} cores", s.cpu_cores) } else { format!("{} ({} cores)", s.cpu_brand.trim(), s.cpu_cores) }, format!("up {}", human_duration(s.uptime_secs))]
            .into_iter()
            .filter(|t| !t.trim().is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
        w::page_header(ui, "", &s.hostname, &line, None);
        self.home_notices(ui);

        // ---- the worst issue, large, with its fix ----
        match &report {
            None => {
                w::card(ui, |ui| {
                    w::loading(ui, "Checking this PC...");
                    ui.label(theme::muted("Storage, memory, security, updates, start-up, services and recent errors."));
                    w::skeleton(ui, 2);
                });
            }
            Some(r) => {
                let attention: Vec<(&HealthSection, &HealthItem)> = r.attention();
                if let Some((sec, it)) = attention.first() {
                    let action = fix_action(&sec.id);
                    let title = format!("{}: {}", sec.title, it.name);
                    if w::issue_banner(ui, severity(it.status), &title, &it.detail, action.map(|a| a.0)) {
                        goto = action.map(|a| a.1);
                    }
                } else {
                    w::card(ui, |ui| {
                        ui.horizontal(|ui| {
                            w::badge(ui, w::Status::Ok);
                            ui.label(theme::semibold(&r.headline, theme::T_CARD).color(theme::TEXT));
                        });
                        ui.label(theme::muted("Nothing needs attention right now."));
                    });
                }

                // ---- things to check, then what passed ----
                let rest: Vec<&(&HealthSection, &HealthItem)> = attention.iter().skip(1).take(6).collect();
                w::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::card_title("Things to check"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if running {
                                ui.add(egui::Spinner::new().size(18.0).color(theme::ACCENT));
                            } else if w::button_compact(ui, w::Kind::Ghost, ic::ARROWS_CLOCKWISE, "Check again").clicked() {
                                recheck = true;
                            }
                            if w::button_compact(ui, w::Kind::Ghost, "", "Full health check").clicked() {
                                goto = Some(Page::HealthCheck);
                            }
                        });
                    });
                    if rest.is_empty() {
                        ui.label(theme::dim("Nothing else to check."));
                    }
                    for (i, (sec, it)) in rest.iter().enumerate() {
                        if i > 0 {
                            w::divider(ui);
                        }
                        ui.horizontal(|ui| {
                            ui.set_min_height(theme::CONTROL_H + theme::S2);
                            w::badge_slot(ui, health_status(it.status), 80.0);
                            let open = section_page(&sec.id);
                            let right = if open.is_some() { 90.0 } else { 0.0 };
                            ui.allocate_ui_with_layout(egui::vec2((ui.available_width() - right).max(120.0), 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.add(egui::Label::new(theme::semibold(format!("{}: {}", sec.title, it.name), theme::T_BODY).color(theme::TEXT)).wrap());
                                ui.add(egui::Label::new(theme::muted(w::truncate(&it.detail, 160))).wrap());
                            });
                            if let Some(p) = open {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if w::button_compact(ui, w::Kind::Secondary, "", "Open").tip(format!("Open {}", p.title())).clicked() {
                                        goto = Some(p);
                                    }
                                });
                            }
                        });
                    }
                    let passing: Vec<&HealthSection> = r.sections.iter().filter(|s| s.status == Health::Good).collect();
                    let unknown: Vec<&HealthSection> = r.sections.iter().filter(|s| s.status == Health::Unknown).collect();
                    if !passing.is_empty() || !unknown.is_empty() {
                        ui.add_space(theme::S2);
                        w::divider(ui);
                        ui.add_space(theme::S2);
                        w::pill_row(ui, |ui| {
                            if !passing.is_empty() {
                                ui.label(theme::muted("Passing"));
                                for sec in &passing {
                                    let (_, _, fg, bg) = w::Status::Ok.style();
                                    w::pill(ui, ic::CHECK, &sec.title, fg, bg).tip(&sec.summary);
                                }
                            }
                            if !unknown.is_empty() {
                                ui.add_space(theme::S2);
                                ui.label(theme::muted("Not checked"));
                                for sec in &unknown {
                                    let (_, _, fg, bg) = w::Status::NotChecked.style();
                                    w::pill(ui, ic::MINUS, &sec.title, fg, bg).tip(&sec.summary);
                                }
                            }
                        });
                    }
                    ui.add_space(theme::S1);
                    ui.label(theme::muted(format!("Checked {}", kitbag_core::timefmt::display(r.generated_unix))));
                });
            }
        }

        // ---- usage bars beside the live processor graph ----
        let live = self.live.lock().map(|v| v.clone()).unwrap_or_default();
        let volumes = self.volumes.clone();
        w::pair(
            ui,
            |ui| {
                w::card_titled(ui, "Usage", |ui| {
                    let mem = if s.ram_total_bytes > 0 { s.ram_used_bytes as f32 / s.ram_total_bytes as f32 } else { 0.0 };
                    let mem = live.last().map(|l| l.mem_percent / 100.0).unwrap_or(mem);
                    w::usage(ui, "Memory", mem, &format!("{:.0}%  ·  {}", mem * 100.0, human_bytes(s.ram_total_bytes)));
                    for v in volumes.iter().take(5) {
                        let used = (1.0 - v.percent_free / 100.0).clamp(0.0, 1.0);
                        w::usage(ui, &format!("Drive {}", v.mount), used, &format!("{:.0}%  ·  {} free", used * 100.0, human_bytes(v.free_bytes)));
                    }
                    if volumes.len() > 5 && w::button_compact(ui, w::Kind::Ghost, "", &format!("All {} drives", volumes.len())).clicked() {
                        goto = Some(Page::DiskVolumes);
                    }
                });
            },
            |ui| {
                w::card_titled(ui, "Processor", |ui| {
                    let cpu: Vec<f32> = live.iter().map(|s| s.cpu_percent).collect();
                    w::LineGraph::new("Live, every second", &cpu, 100.0, "%", theme::ACCENT).show(ui);
                });
            },
        );

        // ---- starting points ----
        w::card_titled(ui, "Start here", |ui| {
            ui.horizontal_wrapped(|ui| {
                if w::btn(ui, ic::STETHOSCOPE, "Network doctor").clicked() {
                    goto = Some(Page::NetDoctor);
                    self.start_doctor(ctx);
                }
                if w::btn(ui, ic::CHART_PIE, "Analyze disk space").clicked() {
                    goto = Some(Page::DiskSpace);
                    self.start_tree(ctx);
                }
                if w::btn(ui, ic::BROOM, "Scan for cleanup").clicked() {
                    goto = Some(Page::DiskCleanup);
                    self.start_measure_cleanup(ctx);
                }
                if w::btn(ui, ic::FILE_TEXT, "Ticket report").clicked() {
                    goto = Some(Page::Report);
                    self.start_report(ctx);
                }
                if w::btn(ui, ic::GAUGE, "Why is this PC slow?").clicked() {
                    goto = Some(Page::DiagSlow);
                }
            });
            ui.label(theme::muted("Tip: drop any file onto the window to hash it."));
        });

        if recheck {
            self.start_health_check(ctx);
        }
        if let Some(p) = goto {
            self.go(p);
        }
    }
}
