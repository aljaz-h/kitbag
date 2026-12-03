//! "Save / copy results" bar shown under every page that has results, and the plain-text
//! rendering of each page's results.

use crate::pages::Page;
use crate::{theme, App};
use eframe::egui;
use kitbag_core::system::human_bytes;
use kitbag_core::{export, platform};
use std::fmt::Write as _;

impl App {
    /// The current page's results as plain text, or `None` when there is nothing to export.
    pub(crate) fn export_text(&self) -> Option<String> {
        if let Some(t) = self.diag_export_text() {
            return t;
        }
        let mut s = String::new();
        let err = |e: &String| format!("Error: {e}\n");
        match self.page {
            Page::SysOverview => return Some(self.summary.to_text()),
            Page::SysProcs => {
                if self.procs.is_empty() && self.io_procs.is_none() {
                    return None;
                }
                for p in &self.procs {
                    let _ = writeln!(s, "{:<32} {:>10}  (pid {})", p.name, human_bytes(p.memory_bytes), p.pid);
                }
                if let Some(io) = &self.io_procs {
                    s.push_str("\nDisk activity:\n");
                    for p in io {
                        let _ = writeln!(s, "{:<32} read {:>10}  wrote {:>10}", p.name, human_bytes(p.read_bytes), human_bytes(p.written_bytes));
                    }
                }
            }
            Page::SysStartup => match self.startup.as_ref()? {
                Err(e) => s = err(e),
                Ok(v) => {
                    for i in v {
                        let _ = writeln!(s, "{}{} [{}]\n    {}", i.name, if i.target_missing { "  (program missing)" } else { "" }, i.scope, i.command);
                    }
                }
            },
            Page::SysEvents => match self.events.as_ref()? {
                Err(e) => s = err(e),
                Ok(items) => {
                    for g in kitbag_core::eventlog::group_events(items) {
                        let _ = writeln!(s, "{}x  {} (ID {})  latest {}", g.count, g.provider, g.id, g.latest.replace('T', " "));
                        if let Some(x) = g.explanation {
                            let _ = writeln!(s, "      {x}");
                        }
                    }
                }
            },
            Page::SysServices => match self.services.as_ref()? {
                Err(e) => s = err(e),
                Ok(v) => {
                    for x in v.iter().filter(|x| x.problem) {
                        let _ = writeln!(s, "PROBLEM  {:<9} {:<8} {} ({})", x.state, x.start_mode, x.display_name, x.name);
                    }
                    let _ = writeln!(s, "\n{} services in total, {} flagged (automatic but not running).", v.len(), v.iter().filter(|x| x.problem).count());
                }
            },
            Page::SysHardware => match self.hardware.as_ref()? {
                Err(e) => s = err(e),
                Ok(h) => s = h.to_text(),
            },
            Page::SysBattery => match self.battery.as_ref()? {
                Err(e) => s = err(e),
                Ok(b) => {
                    let _ = writeln!(s, "{}\n{}", b.name, b.advice);
                    if let Some(h) = b.health_percent {
                        let _ = writeln!(s, "Health: {h:.0}% of original capacity ({} of {} mWh)", b.full_mwh.unwrap_or(0), b.design_mwh.unwrap_or(0));
                    }
                    if let Some(c) = b.cycles {
                        let _ = writeln!(s, "Charge cycles: {c}");
                    }
                }
            },
            Page::SysSecurity => match self.security.as_ref()? {
                Err(e) => s = err(e),
                Ok(v) => {
                    for c in v {
                        let _ = writeln!(s, "[{:?}] {}: {}", c.status, c.name, c.detail);
                    }
                }
            },
            Page::SysAccounts => match self.accounts.as_ref()? {
                Err(e) => s = err(e),
                Ok(r) => {
                    for a in &r.accounts {
                        let _ = writeln!(s, "{}  {}{}  last sign-in: {}", a.name, if a.enabled { "enabled" } else { "disabled" }, if a.is_admin { "  ADMIN" } else { "" }, if a.last_logon.is_empty() { "never".to_string() } else { a.last_logon.replace('T', " ") });
                        for w in &a.warnings {
                            let _ = writeln!(s, "    ! {w}");
                        }
                    }
                    for o in &r.other_admins {
                        let _ = writeln!(s, "Also administrator: {o}");
                    }
                }
            },
            Page::SysDevices => match self.devices.as_ref()? {
                Err(e) => s = err(e),
                Ok(r) => {
                    if r.problems.is_empty() {
                        s.push_str("No devices report problems.\n");
                    }
                    for p in &r.problems {
                        let _ = writeln!(s, "{} [{}] code {}: {}", p.name, p.class, p.code, p.explanation);
                    }
                    s.push_str("\nOldest drivers:\n");
                    for d in &r.oldest_drivers {
                        let _ = writeln!(s, "  {}  {}  {}  {}", d.date, d.device, d.version, d.maker);
                    }
                }
            },
            Page::SysPrinters => match self.printers.as_ref()? {
                Err(e) => s = err(e),
                Ok(v) => {
                    for p in v {
                        let _ = writeln!(s, "{}{}  [{}]  {} job(s)  port {}", p.name, if p.is_default { " (default)" } else { "" }, p.status, p.jobs, p.port);
                        if let Some(a) = &p.advice {
                            let _ = writeln!(s, "    {a}");
                        }
                    }
                }
            },
            Page::SysSoftware => {
                if self.programs.is_none() && self.updates.is_none() {
                    return None;
                }
                if let Some(u) = &self.updates {
                    match u {
                        Err(e) => s.push_str(&err(e)),
                        Ok(v) => {
                            let _ = writeln!(s, "Updates available ({}):", v.len());
                            for x in v {
                                let _ = writeln!(s, "  {}  {} -> {}  ({})", x.name, x.current, x.available, x.id);
                            }
                            s.push('\n');
                        }
                    }
                }
                if let Some(p) = &self.programs {
                    match p {
                        Err(e) => s.push_str(&err(e)),
                        Ok(v) => {
                            let _ = writeln!(s, "Installed programs ({}):", v.len());
                            for x in v {
                                let _ = writeln!(s, "  {}  {}  {}", x.name, x.version, x.publisher);
                            }
                        }
                    }
                }
            }
            Page::NetDoctor => {
                if self.checks.is_empty() {
                    return None;
                }
                for c in &self.checks {
                    let _ = writeln!(s, "[{}] {}  {}", if c.ok { "OK" } else { "FAIL" }, c.name, c.detail);
                }
                let _ = writeln!(s, "\n{}", self.diagnosis);
            }
            Page::NetTrace => {
                let r = self.trace_result.as_ref()?;
                if let Some(e) = &r.error {
                    s = format!("Error: {e}\n");
                } else {
                    let _ = writeln!(s, "Route to {}", r.host);
                    for h in &r.hops {
                        let _ = writeln!(s, "{:>2}  {:<40} {}", h.number, h.addr.as_deref().unwrap_or("(no answer)"), h.avg_ms().map(|a| format!("{a:.0} ms")).unwrap_or("-".into()));
                    }
                    let _ = writeln!(s, "\n{}", r.summary);
                }
            }
            Page::NetPing => {
                let samples = self.ping_samples.lock().ok()?.clone();
                if samples.is_empty() {
                    return None;
                }
                let st = kitbag_core::ping::stats(&samples);
                let _ = writeln!(s, "Ping to {}: sent {}, lost {} ({:.0}%)", self.ping_host, st.sent, st.lost, st.loss_percent);
                let f = |v: Option<f64>| v.map(|x| format!("{x:.0} ms")).unwrap_or("-".into());
                let _ = writeln!(s, "min {}  avg {}  max {}  jitter {}", f(st.min_ms), f(st.avg_ms), f(st.max_ms), st.jitter_ms.map(|j| format!("{j:.1} ms")).unwrap_or("-".into()));
                let _ = writeln!(s, "{}", st.verdict);
            }
            Page::NetDns => {
                let r = self.dns_result.as_ref()?;
                match &r.error {
                    Some(e) => {
                        let _ = writeln!(s, "{}: {e}", r.host);
                    }
                    None => {
                        let _ = writeln!(s, "{} resolves to:", r.host);
                        for a in &r.addresses {
                            let _ = writeln!(s, "  {a}");
                        }
                        let _ = writeln!(s, "answered in {} ms", r.elapsed_ms);
                    }
                }
            }
            Page::NetPorts => {
                if self.port_results.is_empty() {
                    return None;
                }
                for p in &self.port_results {
                    let _ = writeln!(s, "{}:{}  {}", p.host, p.port, if p.open { "open" } else { "closed" });
                }
            }
            Page::NetShares => match self.shares.as_ref()? {
                Err(e) => s = err(e),
                Ok(t) => s = t.clone(),
            },
            Page::NetWifi => match self.wifi.as_ref()? {
                Err(e) => s = err(e),
                Ok(r) => {
                    let st = &r.status;
                    if st.connected {
                        let _ = writeln!(s, "{}  signal {}%  channel {}  {}", st.ssid, st.signal_percent.unwrap_or(0), st.channel.unwrap_or(0), st.radio_type);
                    }
                    for a in &r.advice {
                        let _ = writeln!(s, "- {a}");
                    }
                    s.push_str("\nNearby:\n");
                    for n in &r.nearby {
                        let _ = writeln!(s, "  {:<28} ch {:>3}  {}%", n.ssid, n.channel.unwrap_or(0), n.signal_percent.unwrap_or(0));
                    }
                }
            },
            Page::NetListen => match self.listen.as_ref()? {
                Err(e) => s = err(e),
                Ok(v) => {
                    for l in v {
                        let _ = writeln!(s, "{:>5}  {:<24} {:<8} {}  {}", l.port, format!("{} ({})", l.process, l.pid), if l.exposed { "network" } else { "this PC" }, l.address, l.note.clone().unwrap_or_default());
                    }
                }
            },
            Page::NetPublicIp => match self.public_ip.as_ref()? {
                Err(e) => s = err(e),
                Ok(r) => {
                    let _ = writeln!(s, "{}\nISP: {} {}\nLocation: {}, {}, {}\nTime zone: {}", r.ip, r.isp, r.asn, r.city, r.region, r.country, r.timezone);
                }
            },
            Page::DiskVolumes => {
                if self.volumes.is_empty() && self.health.is_none() {
                    return None;
                }
                for v in &self.volumes {
                    let _ = writeln!(s, "{:<10} {:<6} {} free of {} ({:.0}%)", v.mount, v.fs, human_bytes(v.free_bytes), human_bytes(v.total_bytes), v.percent_free);
                }
                match &self.health {
                    Some(Ok(d)) => {
                        s.push('\n');
                        for x in d {
                            let _ = writeln!(s, "{} [{} {}] {}  health: {}", x.name, x.media, x.bus, human_bytes(x.size_bytes), x.health);
                            for w in &x.warnings {
                                let _ = writeln!(s, "    ! {w}");
                            }
                        }
                    }
                    Some(Err(e)) => s.push_str(&err(e)),
                    None => {}
                }
            }
            Page::DiskSmart => match self.smart.as_ref()? {
                Err(e) => s = err(e),
                Ok(v) => {
                    for d in v {
                        let _ = writeln!(s, "{:?}  {}  ({})", d.verdict, d.model, d.device);
                        for n in &d.notes {
                            let _ = writeln!(s, "    {n}");
                        }
                    }
                }
            },
            Page::DiskLarge => {
                let v = self.large.as_ref()?;
                for f in v {
                    let _ = writeln!(s, "{:>10}  {}", human_bytes(f.size), f.path);
                }
            }
            Page::DiskDupes => {
                let v = self.dupes.as_ref()?;
                for (i, g) in v.iter().enumerate() {
                    let _ = writeln!(s, "Group {} ({} each, {} wasted):", i + 1, human_bytes(g.size), human_bytes(g.wasted));
                    for p in &g.paths {
                        let _ = writeln!(s, "  {p}");
                    }
                }
            }
            Page::DiskSimilar => {
                let r = self.similar.as_ref()?;
                for (i, g) in r.groups.iter().enumerate() {
                    let _ = writeln!(s, "Group {}:", i + 1);
                    for im in &g.images {
                        let _ = writeln!(s, "  {}x{}  {}  {}", im.width, im.height, human_bytes(im.size), im.path);
                    }
                }
                let _ = writeln!(s, "{} pictures checked, {} group(s)", r.images_checked, r.groups.len());
            }
            Page::DiskBad => {
                let v = self.bad_files.as_ref()?;
                for b in v {
                    let _ = writeln!(s, "{}: {}", b.path, b.detail);
                }
                let _ = writeln!(s, "{} problem file(s)", v.len());
            }
            Page::DiskEmpty => {
                let v = self.empty_dirs.as_ref()?;
                for d in v {
                    let _ = writeln!(s, "{d}");
                }
                let _ = writeln!(s, "{} empty folder(s)", v.len());
            }
            Page::DiskSpeed => match self.speed.as_ref()? {
                Err(e) => s = err(e),
                Ok(r) => {
                    let _ = writeln!(s, "{}\nWrite {:.0} MB/s  Read {:.0} MB/s  Random 4K reads {:.0} IOPS\n{}", r.dir, r.write_mb_s, r.read_mb_s, r.rand_read_4k_iops, r.note);
                }
            },
            Page::DiskScan => {
                let r = self.scan.as_ref()?;
                let _ = writeln!(s, "{} files read ({}), {} errors, {} slow{}", r.files, human_bytes(r.bytes), r.errors.len(), r.slow.len(), if r.cancelled { " (cancelled - incomplete)" } else { "" });
                for e in &r.errors {
                    let _ = writeln!(s, "ERROR  {}  {}", e.path, e.detail);
                }
                for e in &r.slow {
                    let _ = writeln!(s, "SLOW   {}  {}", e.path, e.detail);
                }
            }
            Page::DiskLongPaths => {
                let v = self.long_paths.as_ref()?;
                for (n, p) in v {
                    let _ = writeln!(s, "{n:>4}  {p}");
                }
            }
            Page::DiskPerms => match self.perms.as_ref()? {
                Err(e) => s = err(e),
                Ok(t) => s = t.clone(),
            },
            Page::Report => {
                if self.report_text.trim().is_empty() {
                    return None;
                }
                s = self.report_text.clone();
            }
            Page::HealthCheck => {
                let (_, r) = self.health_snapshot();
                return r.map(|r| r.to_text());
            }
            Page::SysTasks => match self.tasks.as_ref()? {
                Err(e) => s = err(e),
                Ok(v) => {
                    for t in v {
                        let flag = if t.suspicious { "CHECK " } else if t.problem { "FAILED" } else { "      " };
                        let _ = writeln!(s, "{flag} {}{}  [{}]  last run {} ({})  next {}\n         runs: {}", t.path, t.name, t.state, t.last_run, t.last_result_text, t.next_run, t.action);
                    }
                }
            },
            Page::NetLan => match self.lan.as_ref()? {
                Err(e) => s = err(e),
                Ok(r) => return Some(r.to_text()),
            },
            Page::SysTemps => return self.temps_text(),
            Page::Compliance => match self.compliance.as_ref()? {
                Err(e) => s = err(e),
                Ok(r) => return Some(r.to_text()),
            },
            Page::Support => return Some(self.diagnostics_text()),
            Page::NetHosts => match self.hosts.as_ref()? {
                Err(e) => s = err(e),
                Ok(h) => return Some(h.to_text()),
            },
            _ => return None,
        }
        if s.trim().is_empty() {
            None
        } else {
            Some(s)
        }
    }

    pub(crate) fn export_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(text) = self.export_text() else { return };
        let now = ctx.input(|i| i.time);
        let mut toast: Option<(bool, String)> = None;
        crate::widgets::card(ui, |ui| {
            ui.label(theme::card_title("Share these results"));
            ui.horizontal_wrapped(|ui| {
                let title = self.page.title();
                if crate::widgets::btn(ui, egui_phosphor::regular::FLOPPY_DISK, "Save as text").clicked() {
                    let r = export::save(title, &text, false);
                    toast = Some(match &r {
                        Ok(_) => (true, "Report saved".into()),
                        Err(_) => (false, "Couldn't save. See the message below.".into()),
                    });
                    self.export_msg = Some(r);
                }
                if crate::widgets::btn(ui, egui_phosphor::regular::GLOBE, "Save as web page").clicked() {
                    let r = export::save(title, &text, true);
                    toast = Some(match &r {
                        Ok(_) => (true, "Web page saved".into()),
                        Err(_) => (false, "Couldn't save. See the message below.".into()),
                    });
                    self.export_msg = Some(r);
                }
                if crate::widgets::btn(ui, egui_phosphor::regular::COPY_SIMPLE, "Copy").clicked() {
                    ctx.copy_text(format!("Kitbag - {title}\n\n{text}"));
                    self.export_msg = None;
                    toast = Some((true, "Copied".into()));
                }
            });
            match &self.export_msg {
                Some(Ok(path)) => {
                    let p = path.clone();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(theme::ok_text("Saved:"));
                        ui.label(theme::mono(p.display().to_string()));
                        if crate::widgets::small_btn(ui, egui_phosphor::regular::FOLDER_OPEN, "Show in folder").clicked() {
                            platform::open_in_explorer(&p);
                        }
                    });
                }
                Some(Err(e)) => {
                    ui.label(theme::bad_text(e));
                }
                None => {}
            }
        });
        if let Some((ok, text)) = toast {
            self.toasts.push(crate::widgets::Toast { ok, text, until: now + 3.5 });
        }
    }
}
