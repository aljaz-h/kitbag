//! Windows troubleshooting pages: startup programs, event log, Wi-Fi, listening ports, fixes.

use crate::table::{col, col_w, Cell, SortKey};
use crate::{theme, App, Msg};
use eframe::egui::{self, RichText};
use kitbag_core::repair;

fn note(ui: &mut egui::Ui, text: &str) {
    crate::widgets::card(ui, |ui| {
        ui.label(theme::dim(text));
    });
}

/// A tool could not run: the reason, as a warning row.
pub(crate) fn error_card(ui: &mut egui::Ui, e: &str) {
    crate::widgets::issue_row(ui, crate::widgets::Severity::Check, "Could not finish", e, None);
    ui.add_space(theme::GAP - ui.spacing().item_spacing.y);
}

impl App {
    pub(crate) fn ui_sys_startup(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::widgets as w;
        crate::widgets::card(ui, |ui| {
            if self.run_button(ui, "List startup programs") {
                self.spawn(ctx, "Reading startup programs", |_| Msg::Startup(kitbag_core::startup::list()));
            }
            ui.label(theme::muted("To turn one off, use Task Manager > Startup apps. Kitbag only shows the list."));
        });
        match self.startup.clone() {
            Some(Err(e)) => error_card(ui, &e),
            Some(Ok(v)) if v.is_empty() => note(ui, "No startup entries found."),
            Some(Ok(mut v)) => {
                let missing = v.iter().filter(|i| i.target_missing).count();
                w::tile_row(ui, &[
                    ("Start with Windows", v.len().to_string(), "programs", theme::TEXT),
                    ("Program missing", missing.to_string(), "safe to remove", if missing > 0 { theme::WARN } else { theme::OK }),
                ]);
                ui.add_space(theme::GAP - ui.spacing().item_spacing.y);
                // Missing programs first, then by name.
                v.sort_by(|a, b| b.target_missing.cmp(&a.target_missing).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
                w::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::card_title("Programs"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            w::input_w(ui, &mut self.startup_filter, "Filter by name or command", "Filter startup programs", 260.0);
                        });
                    });
                    let f = self.startup_filter.trim().to_lowercase();
                    let shown: Vec<_> = v.iter().filter(|i| f.is_empty() || i.name.to_lowercase().contains(&f) || i.command.to_lowercase().contains(&f)).collect();
                    if shown.is_empty() {
                        ui.label(theme::dim("Nothing matches the filter."));
                    }
                    for (k, i) in shown.iter().enumerate() {
                        w::expandable_rich(
                            ui,
                            ("startup", k, &i.name),
                            false,
                            |ui| {
                                w::badge_slot(ui, if i.target_missing { w::Status::Missing } else { w::Status::Ok }, 92.0);
                                ui.label(theme::semibold(&i.name, theme::T_BODY).color(theme::TEXT));
                                ui.label(theme::muted(&i.scope))
                            },
                            &format!("{}{}", i.name, if i.target_missing { ", program missing" } else { "" }),
                            |ui| {
                                w::kv_list(ui, &[("Command", i.command.clone()), ("Where it is set", i.location.clone()), ("Applies to", i.scope.clone())]);
                                if i.target_missing {
                                    ui.label(theme::warn_text("The program this entry starts is not on the disk any more, so the entry does nothing. It is safe to remove in Task Manager or Autoruns."));
                                }
                            },
                        );
                        ui.add_space(theme::S1);
                    }
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::ROCKET_LAUNCH, "Not listed yet", "List the programs that launch with Windows, and find leftovers from programs you removed."),
        }
    }

    pub(crate) fn ui_sys_events(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            let mut days = self.events_days as f64;
            ui.allocate_ui(egui::vec2(ui.available_width().min(420.0), 0.0), |ui| {
                crate::widgets::slider(ui, "Look back", &mut days, 1.0..=30.0, 1.0, " days");
            });
            self.events_days = days as _;
            if self.run_button(ui, "Read event log") {
                let d = self.events_days;
                self.spawn(ctx, "Reading event log", move |_| Msg::Events(kitbag_core::eventlog::recent_errors(d)));
            }
            ui.label(theme::muted("Critical and error events from System and Application, up to 500."));
        });
        match &self.events {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(items)) if items.is_empty() => note(ui, "No critical or error events in that period."),
            Some(Ok(items)) => {
                let groups = kitbag_core::eventlog::group_events(items);
                crate::widgets::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::card_title("Grouped events"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(theme::muted(format!("{} events in {} groups", items.len(), groups.len())));
                        });
                    });
                    for (k, g) in groups.iter().enumerate() {
                        let critical = g.level == "Critical";
                        crate::widgets::expandable_rich(
                            ui,
                            ("evgroup", k),
                            false,
                            |ui| {
                                crate::widgets::badge_slot(ui, if critical { crate::widgets::Status::Fix } else { crate::widgets::Status::Check }, 80.0);
                                ui.label(theme::semibold(format!("{}×", g.count), theme::T_BODY).color(if critical { theme::FIX } else { theme::WARN }));
                                ui.label(theme::semibold(&g.provider, theme::T_BODY).color(theme::TEXT));
                                ui.label(theme::muted(format!("ID {}", g.id)))
                            },
                            &format!("{} {} events from {}", g.count, g.level, g.provider),
                            |ui| {
                                if let Some(x) = &g.explanation {
                                    ui.add(egui::Label::new(RichText::new(x).color(theme::TEXT)).wrap());
                                }
                                crate::widgets::kv_list(ui, &[("Level", g.level.clone()), ("Event ID", g.id.to_string()), ("Latest", g.latest.replace('T', " ")), ("Example", g.sample.clone())]);
                            },
                        );
                        ui.add_space(theme::S1);
                    }
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::WARNING_CIRCLE, "Log not read yet", "Read recent crashes and errors from the Windows logs, grouped and explained."),
        }
    }

    pub(crate) fn ui_net_wifi(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "Check Wi-Fi") {
            self.spawn(ctx, "Checking Wi-Fi", |_| Msg::Wifi(kitbag_core::wifi::diagnose()));
        }
        match &self.wifi {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(r)) => {
                crate::widgets::card_titled(ui, "Advice", |ui| {
                    for a in &r.advice {
                        ui.add(egui::Label::new(RichText::new(a).color(theme::TEXT)).wrap());
                    }
                });
                let s = &r.status;
                if s.connected {
                    let dash = |o: Option<String>| o.unwrap_or("-".into());
                    crate::charts::info_card(ui, "wifistatus", egui_phosphor::regular::WIFI_HIGH, "Connected network", &[
                        (egui_phosphor::regular::WIFI_HIGH, "Network", s.ssid.clone()),
                        (egui_phosphor::regular::CELL_SIGNAL_FULL, "Signal", dash(s.signal_percent.map(|x| format!("{x}%")))),
                        (egui_phosphor::regular::HASH, "Channel", dash(s.channel.map(|x| x.to_string()))),
                        (egui_phosphor::regular::BROADCAST, "Band", s.band.clone()),
                        (egui_phosphor::regular::WAVE_SINE, "Standard", s.radio_type.clone()),
                        (egui_phosphor::regular::GAUGE, "Speed (down / up)", format!("{} / {} Mbps", dash(s.rx_mbps.map(|x| format!("{x:.0}"))), dash(s.tx_mbps.map(|x| format!("{x:.0}"))))),
                    ]);
                }
                let rows: Vec<Vec<Cell>> = r
                    .nearby
                    .iter()
                    .map(|n| {
                        vec![
                            Cell::text(if n.ssid.is_empty() { "(hidden)".to_string() } else { n.ssid.clone() }),
                            n.channel.map(|c| Cell::num(c as f64, c.to_string())).unwrap_or_else(|| Cell::text("-")),
                            n.signal_percent.map(|c| Cell::num(c as f64, format!("{c}%"))).unwrap_or_else(|| Cell::text("-")),
                        ]
                    })
                    .collect();
                crate::widgets::card_titled(ui, "Nearby access points", |ui| {
                    self.table(ui, "wifinear", &[col_w("Network", 40), col("Channel"), col("Signal")], &rows, false);
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::WIFI_HIGH, "No diagnosis yet", "Check signal, channel and crowding, with advice on what to change."),
        }
    }

    pub(crate) fn ui_net_listen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "List listening ports") {
            self.spawn(ctx, "Reading listening ports", |_| Msg::Listen(kitbag_core::listen::listeners()));
        }
        ui.label(theme::muted("\"Network\" means other computers can reach it; \"This PC\" means only local programs can."));
        match self.listen.clone() {
            Some(Err(e)) => error_card(ui, &e),
            Some(Ok(v)) if v.is_empty() => note(ui, "Nothing is listening."),
            Some(Ok(v)) => {
                let exposed = v.iter().filter(|l| l.exposed).count();
                crate::charts::tile_row(ui, &[
                    ("LISTENING PORTS", v.len().to_string(), "", theme::TEXT),
                    ("OPEN TO THE NETWORK", exposed.to_string(), "", if exposed > 0 { theme::WARN } else { theme::OK }),
                ]);
                ui.add_space(theme::S2);
                let rows: Vec<Vec<Cell>> = v
                    .iter()
                    .map(|l| {
                        vec![
                            Cell::num(l.port as f64, l.port.to_string()).mono().strong(),
                            Cell::text(format!("{} ({})", l.process, l.pid)),
                            if l.exposed { Cell::chip("NETWORK", theme::WARN).sort_by(SortKey::Num(0.0)) } else { Cell::chip("THIS PC", theme::MUTED).sort_by(SortKey::Num(1.0)) },
                            Cell::text(l.address.clone()).mono(),
                            Cell::text(l.note.clone().unwrap_or_default()),
                        ]
                    })
                    .collect();
                crate::widgets::card(ui, |ui| {
                    self.table(ui, "listentable", &[col("Port"), col_w("Program", 36), col("Reachable from"), col("Address"), col_w("Note", 50)], &rows, true);
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::PLUGS, "Not listed yet", "See which programs are listening on which ports, and which ones other computers can reach."),
        }
    }

    pub(crate) fn ui_fixit(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let read_only = self.read_only_notice(ui);
        if cfg!(windows) && !self.is_admin && crate::widgets::admin_banner(ui, "Kitbag is not running as administrator. Fixes marked \"admin\" will fail until you restart it as administrator.") {
            self.restart_as_admin(ctx);
        }
        crate::widgets::card_titled(ui, "One-click fixes", |ui| {
            for (k, r) in repair::all().into_iter().enumerate() {
                if k > 0 {
                    crate::widgets::divider(ui);
                }
                ui.horizontal(|ui| {
                    ui.set_min_height(theme::CONTROL_H + theme::S2);
                    ui.allocate_ui_with_layout(egui::vec2((ui.available_width() - 110.0).max(160.0), 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        crate::widgets::pill_row(ui, |ui| {
                            ui.label(theme::semibold(r.title, theme::T_BODY).color(theme::TEXT));
                            if r.needs_admin {
                                crate::widgets::pill(ui, "", "Admin", theme::MUTED, theme::NEUTRAL_BG);
                            }
                            if r.needs_reboot {
                                crate::widgets::pill(ui, "", "Restart needed", theme::WARN, theme::WARN_BG);
                            }
                            if r.slow {
                                crate::widgets::pill(ui, "", "Slow", theme::MUTED, theme::NEUTRAL_BG);
                            }
                        });
                        ui.add(egui::Label::new(theme::dim(r.description)).wrap());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled_ui(!self.busy && !read_only, |ui| crate::widgets::btn(ui, egui_phosphor::regular::PLAY, "Run...")).inner.clicked() {
                            self.repair_confirm = Some(r.id);
                        }
                    });
                });
            }
        });
        self.ui_scripts_section(ui, read_only);
        match &self.repair_result {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(res)) => {
                crate::widgets::card_titled(ui, "Last result", |ui| {
                    if res.ok {
                        ui.label(theme::ok_text("Finished successfully."));
                    } else {
                        ui.label(theme::bad_text("Finished with errors. Details below; many fixes need administrator rights."));
                    }
                    let saved = match crate::widgets::command_output(ui, "repair-output", &res.output, 260.0) {
                        crate::widgets::OutputAction::SaveText => Some(kitbag_core::export::save("Fix output", &res.output, false)),
                        crate::widgets::OutputAction::SaveHtml => Some(kitbag_core::export::save("Fix output", &res.output, true)),
                        _ => None,
                    };
                    if let Some(r) = saved {
                        let until = ui.input(|i| i.time) + 4.0;
                        let (ok, text) = match r {
                            Ok(p) => (true, format!("Saved {}", p.display())),
                            Err(e) => (false, e),
                        };
                        self.toasts.push(crate::widgets::Toast { ok, text, until });
                    }
                });
            }
            None => {}
        }
    }

    pub(crate) fn ui_sys_battery(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use kitbag_core::battery::Condition;
        if self.run_button(ui, "Check battery") {
            self.spawn(ctx, "Reading battery", |_| Msg::Battery(kitbag_core::battery::read()));
        }
        match &self.battery {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(b)) if !b.present => note(ui, &b.advice),
            Some(Ok(b)) => {
                crate::widgets::card(ui, |ui| {
                    let col = match b.condition {
                        Condition::Good => theme::OK,
                        Condition::Fair => theme::WARN,
                        Condition::Worn => theme::FIX,
                        Condition::Unknown => theme::MUTED,
                    };
                    if let Some(h) = b.health_percent {
                        ui.label(theme::semibold(format!("{h:.0}% of original capacity"), theme::T_STAT).color(col));
                        crate::widgets::bar(ui, (h / 100.0) as f32, col);
                    }
                    ui.label(&b.advice);
                });
                crate::charts::info_card(ui, "batterygrid", egui_phosphor::regular::BATTERY_FULL, "Battery details", &[
                    (egui_phosphor::regular::BATTERY_FULL, "Battery", b.name.clone()),
                    (egui_phosphor::regular::LIGHTNING, "Charge now", b.charge_percent.map(|c| format!("{c}%")).unwrap_or("-".into())),
                    (egui_phosphor::regular::PLUGS, "State", b.status.clone()),
                    (egui_phosphor::regular::RULER, "Designed capacity", b.design_mwh.map(|c| format!("{c} mWh")).unwrap_or("-".into())),
                    (egui_phosphor::regular::GAUGE, "Full-charge capacity now", b.full_mwh.map(|c| format!("{c} mWh")).unwrap_or("-".into())),
                    (egui_phosphor::regular::ARROWS_CLOCKWISE, "Charge cycles", b.cycles.map(|c| c.to_string()).unwrap_or("not reported".into())),
                ]);
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::BATTERY_FULL, "Not checked yet", "See how much charge the battery holds compared with when it was new."),
        }
    }

    pub(crate) fn ui_sys_services(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::widgets as w;
        w::card(ui, |ui| {
            if self.run_button(ui, "List services") {
                self.spawn(ctx, "Reading services", |_| Msg::Services(kitbag_core::services::list()));
            }
            ui.label(theme::muted("Kitbag only shows services; use services.msc to change them."));
        });
        match self.services.clone() {
            Some(Err(e)) => error_card(ui, &e),
            Some(Ok(v)) => {
                let problems = v.iter().filter(|s| s.problem).count();
                let running = v.iter().filter(|s| s.state.eq_ignore_ascii_case("Running")).count();
                w::tile_row(ui, &[
                    ("Services", v.len().to_string(), "", theme::TEXT),
                    ("Running", running.to_string(), "", theme::OK),
                    ("Automatic but stopped", problems.to_string(), "", if problems > 0 { theme::WARN } else { theme::OK }),
                ]);
                ui.add_space(theme::GAP - ui.spacing().item_spacing.y);
                let f = self.services_filter.trim().to_lowercase();
                let matches = |s: &&kitbag_core::services::ServiceInfo| f.is_empty() || s.name.to_lowercase().contains(&f) || s.display_name.to_lowercase().contains(&f);
                let flagged: Vec<_> = v.iter().filter(|s| s.problem).filter(matches).collect();
                let stopped: Vec<_> = v.iter().filter(|s| !s.problem && !s.state.eq_ignore_ascii_case("Running")).filter(matches).collect();
                let runs: Vec<_> = v.iter().filter(|s| s.state.eq_ignore_ascii_case("Running")).filter(matches).collect();
                w::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::card_title("Services"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            w::input_w(ui, &mut self.services_filter, "Filter by name", "Filter services by name", 240.0);
                        });
                    });
                    let row = |s: &kitbag_core::services::ServiceInfo| {
                        vec![
                            Cell::text(s.display_name.clone()).strong(),
                            Cell::text(s.name.clone()).mono().color(theme::MUTED),
                            Cell::text(s.start_mode.clone()),
                            Cell::text(s.account.clone()).color(theme::MUTED),
                        ]
                    };
                    let cols = [col_w("Service", 50), col_w("Name", 30), col("Starts"), col_w("Runs as", 30)];
                    if !flagged.is_empty() {
                        w::expandable_rich(
                            ui,
                            "svc-flagged",
                            true,
                            |ui| {
                                w::badge(ui, w::Status::Check);
                                ui.label(RichText::new(format!("{} automatic services are not running", flagged.len())).color(theme::TEXT))
                            },
                            "Automatic services that are not running",
                            |ui| {
                                ui.label(theme::muted("Set to start automatically but not running. Some are meant to stop after their job is done (for example update services)."));
                                let rows: Vec<Vec<Cell>> = flagged.iter().map(|s| row(s)).collect();
                                self.table(ui, "svc-flagged", &cols, &rows, false);
                            },
                        );
                        ui.add_space(theme::S2);
                    }
                    if !stopped.is_empty() {
                        w::expandable(ui, "svc-stopped", &format!("{} other services are stopped (manual or disabled)", stopped.len()), false, |ui| {
                            let rows: Vec<Vec<Cell>> = stopped.iter().map(|s| row(s)).collect();
                            self.table(ui, "svc-stopped", &cols, &rows, false);
                        });
                        ui.add_space(theme::S2);
                    }
                    if !runs.is_empty() {
                        w::expandable(ui, "svc-running", &format!("{} services are running", runs.len()), false, |ui| {
                            let rows: Vec<Vec<Cell>> = runs.iter().map(|s| row(s)).collect();
                            self.table(ui, "svc-running", &cols, &rows, false);
                        });
                    }
                    if flagged.is_empty() && stopped.is_empty() && runs.is_empty() {
                        ui.label(theme::dim("Nothing matches the filter."));
                    }
                });
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::GEAR_SIX, "Not listed yet", "List Windows services and spot automatic ones that are not running."),
        }
    }

    pub(crate) fn ui_sys_hardware(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.run_button(ui, "Read hardware") {
            self.spawn(ctx, "Reading hardware", |_| Msg::Hardware(kitbag_core::hardware::read()));
        }
        match &self.hardware {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(h)) => {
                let text = h.to_text();
                if crate::widgets::btn(ui, egui_phosphor::regular::COPY_SIMPLE, "Copy as text").clicked() {
                    ctx.copy_text(text.clone());
                }
                crate::charts::device_card(ui, egui_phosphor::regular::DESKTOP_TOWER, theme::ACCENT, &format!("{} {}", h.manufacturer, h.model).trim().to_string(), &format!("Serial number: {}", h.serial), &[]);
                let cores: u32 = h.cpus.iter().map(|c| c.cores).sum();
                let threads: u32 = h.cpus.iter().map(|c| c.threads).sum();
                crate::charts::tile_row(ui, &[
                    ("MEMORY", format!("{:.0}", h.total_ram_bytes as f64 / 1_073_741_824.0), "GB", theme::TEXT),
                    ("CORES", cores.to_string(), "", theme::TEXT),
                    ("THREADS", threads.to_string(), "", theme::TEXT),
                    ("GRAPHICS", h.gpus.len().to_string(), "", theme::TEXT),
                ]);
                ui.add_space(theme::S2);
                crate::charts::info_card(ui, "hwsys", egui_phosphor::regular::CIRCUITRY, "System", &[
                    (egui_phosphor::regular::HARD_DRIVES, "BIOS", h.bios.clone()),
                    (egui_phosphor::regular::CIRCUITRY, "Motherboard", h.board.clone()),
                    (egui_phosphor::regular::APP_WINDOW, "Windows", h.os.clone()),
                    (egui_phosphor::regular::CALENDAR, "Installed on", h.os_installed.clone()),
                ]);
                if !h.cpus.is_empty() {
                    crate::widgets::card_titled(ui, "Processor", |ui| {
                        crate::widgets::rows(ui, &h.cpus, |ui, _, c| crate::widgets::status_row(ui, None, &c.name, &[&format!("{} cores, {} threads", c.cores, c.threads)]));
                    });
                }
                if !h.memory.is_empty() {
                    crate::widgets::card_titled(ui, "Memory modules", |ui| {
                        crate::widgets::rows(ui, &h.memory, |ui, _, m| {
                            let size = kitbag_core::system::human_bytes(m.bytes);
                            let speed = m.mhz.map(|x| format!("  ·  {x} MHz")).unwrap_or_default();
                            let detail = [m.slot.clone(), m.maker.clone(), if m.part.trim().is_empty() { String::new() } else { format!("part {}", m.part.trim()) }].into_iter().filter(|x| !x.trim().is_empty()).collect::<Vec<_>>().join("  ·  ");
                            crate::widgets::status_row(ui, None, &format!("{size}{speed}"), &[&detail]);
                        });
                    });
                }
                if !h.gpus.is_empty() {
                    crate::widgets::card_titled(ui, "Graphics", |ui| {
                        crate::widgets::rows(ui, &h.gpus, |ui, _, g| crate::widgets::status_row(ui, None, &g.name, &[&format!("Driver {}", g.driver)]));
                    });
                }
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::DESKTOP_TOWER, "Not read yet", "Read the model, serial number, BIOS, processor, memory and graphics."),
        }
    }

    pub(crate) fn ui_net_publicip(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::card(ui, |ui| {
            if self.run_button(ui, "Look up my public IP") {
                self.spawn(ctx, "Looking up public IP", |_| Msg::PublicIp(kitbag_core::publicip::lookup()));
            }
            ui.label(theme::muted("Asks ipinfo.io, so your public address is sent to that service. Nothing else is sent."));
        });
        match &self.public_ip {
            Some(Err(e)) => error_card(ui, e),
            Some(Ok(r)) => {
                crate::widgets::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::semibold(&r.ip, theme::T_STAT).color(theme::TEXT));
                        if crate::widgets::small_btn(ui, egui_phosphor::regular::COPY_SIMPLE, "Copy").clicked() {
                            ctx.copy_text(r.ip.clone());
                        }
                    });
                });
                let place = [r.city.as_str(), r.region.as_str(), r.country.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", ");
                crate::charts::info_card(ui, "pipgrid", egui_phosphor::regular::GLOBE, "Where this address comes from", &[
                    (egui_phosphor::regular::BUILDINGS, "ISP", r.isp.clone()),
                    (egui_phosphor::regular::NETWORK, "Network (ASN)", r.asn.clone()),
                    (egui_phosphor::regular::MAP_PIN, "Location", place),
                    (egui_phosphor::regular::CLOCK, "Time zone", r.timezone.clone()),
                    (egui_phosphor::regular::SIGNPOST, "Reverse DNS", r.hostname.clone()),
                ]);
                ui.label(theme::muted("Location is approximate and often reflects the ISP's hub, not your street."));
            }
            None => crate::charts::empty_state(ui, egui_phosphor::regular::GLOBE, "Not looked up yet", "See the address the internet sees for this connection, and who your ISP is."),
        }
    }

    pub(crate) fn repair_confirm_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.repair_confirm else { return };
        let Some(r) = repair::all().into_iter().find(|r| r.id == id) else {
            self.repair_confirm = None;
            return;
        };
        let mut notes: Vec<(String, egui::Color32)> = Vec::new();
        if r.needs_reboot {
            notes.push(("A restart is needed afterwards for this to take effect.".into(), theme::WARN));
        }
        if r.slow {
            notes.push(("This can take many minutes. Kitbag stays usable but cannot cancel it once started.".into(), theme::MUTED));
        }
        if r.needs_admin && !self.is_admin {
            notes.push(("Not running as administrator: this will probably fail.".into(), theme::WARN));
        }
        let answer = crate::widgets::confirm_dialog_with(ctx, "repair-confirm", &format!("Run \"{}\"?", r.title), r.description, "No backup is made; this changes Windows settings or files.", "Run fix", |ui| {
            for (t, c) in &notes {
                ui.add(egui::Label::new(RichText::new(t).color(*c)).wrap());
            }
        });
        let (run, close) = (answer == crate::widgets::Confirm::Go, answer == crate::widgets::Confirm::Cancel);
        if run {
            self.repair_confirm = None;
            self.repair_result = None;
            self.spawn(ctx, "Running fix", move |_| Msg::Repaired(repair::run(id)));
        }
        if close {
            self.repair_confirm = None;
        }
    }
}

