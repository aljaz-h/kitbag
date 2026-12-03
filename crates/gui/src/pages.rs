//! The navigation model: every tool is a `Page`, every page belongs to one `Category`.
//! The sidebar is generated from this, so adding a tool = add a variant + one line each.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    System,
    Network,
    Disk,
    Security,
    Utilities,
    Fix,
    Reports,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::System,
        Category::Network,
        Category::Disk,
        Category::Security,
        Category::Utilities,
        Category::Fix,
        Category::Reports,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Category::System => "System",
            Category::Network => "Network",
            Category::Disk => "Disk & Storage",
            Category::Security => "Security",
            Category::Utilities => "Utilities",
            Category::Fix => "Fix it",
            Category::Reports => "Reports",
        }
    }

    pub fn icon(self) -> &'static str {
        use egui_phosphor::regular as i;
        match self {
            Category::System => i::MONITOR,
            Category::Network => i::GLOBE,
            Category::Disk => i::HARD_DRIVES,
            Category::Security => i::SHIELD_CHECK,
            Category::Utilities => i::WRENCH,
            Category::Fix => i::FIRST_AID_KIT,
            Category::Reports => i::FILE_TEXT,
        }
    }

    pub fn pages(self) -> &'static [Page] {
        match self {
            Category::System => &[
                Page::SysOverview,
                Page::SysProcs,
                Page::SysStartup,
                Page::SysEvents,
                Page::SysServices,
                Page::SysHardware,
                Page::SysBattery,
                Page::SysTemps,
                Page::SysTasks,
                Page::SysDevices,
                Page::SysPrinters,
                Page::SysSoftware,
                Page::DiagSlow,
                Page::DiagCrashes,
                Page::DiagReliability,
                Page::DiagMemory,
                Page::DiagStress,
                Page::DiagSoft,
                Page::DiagProcs,
            ],
            Category::Network => &[
                Page::NetDoctor,
                Page::NetTrace,
                Page::NetPing,
                Page::NetDns,
                Page::NetPublicIp,
                Page::NetPorts,
                Page::NetListen,
                Page::NetWifi,
                Page::NetLan,
                Page::NetShares,
                Page::NetHosts,
                Page::NetSpeed,
            ],
            Category::Disk => &[
                Page::DiskVolumes,
                Page::DiskSmart,
                Page::DiskSpace,
                Page::DiskLarge,
                Page::DiskDupes,
                Page::DiskSimilar,
                Page::DiskBad,
                Page::DiskCleanup,
                Page::DiskEmpty,
                Page::DiskSpeed,
                Page::DiskScan,
                Page::DiskLongPaths,
                Page::DiskPerms,
            ],
            Category::Security => &[Page::SysSecurity, Page::Compliance, Page::SysAccounts],
            Category::Utilities => &[Page::UtilHash, Page::UtilSubnet, Page::UtilPass],
            Category::Fix => &[Page::FixIt, Page::DiagUpdate, Page::Help, Page::Toolbox],
            Category::Reports => &[
                Page::HealthCheck,
                Page::CustomerSummary,
                Page::Snapshots,
                Page::Notes,
                Page::Report,
                Page::Support,
            ],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    SysOverview,
    SysProcs,
    SysStartup,
    SysEvents,
    SysServices,
    SysHardware,
    SysBattery,
    SysTasks,
    SysTemps,
    Compliance,
    SysDevices,
    SysPrinters,
    SysSoftware,
    SysSecurity,
    SysAccounts,
    NetDoctor,
    NetTrace,
    NetPing,
    NetDns,
    NetPorts,
    NetListen,
    NetPublicIp,
    NetWifi,
    NetShares,
    NetLan,
    NetHosts,
    Support,
    DiskVolumes,
    DiskSmart,
    DiskSpace,
    DiskLarge,
    DiskDupes,
    DiskSimilar,
    DiskBad,
    DiskCleanup,
    DiskEmpty,
    DiskSpeed,
    DiskScan,
    DiskLongPaths,
    DiskPerms,
    UtilHash,
    UtilSubnet,
    UtilPass,
    FixIt,
    Report,
    HealthCheck,
    Settings,
    About,
    /// Every widget in every state (debug builds only).
    Gallery,
    DiagSlow,
    DiagCrashes,
    DiagReliability,
    DiagMemory,
    DiagStress,
    DiagSoft,
    DiagProcs,
    NetSpeed,
    DiagUpdate,
    Help,
    Toolbox,
    Snapshots,
    CustomerSummary,
    Notes,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::SysOverview => "System overview",
            Page::SysProcs => "Processes & disk I/O",
            Page::SysStartup => "Startup programs",
            Page::SysEvents => "Event log errors",
            Page::SysServices => "Services",
            Page::SysHardware => "Hardware inventory",
            Page::SysBattery => "Battery health",
            Page::SysTasks => "Scheduled tasks",
            Page::SysTemps => "Temperatures",
            Page::Compliance => "Compliance check",
            Page::NetLan => "Local network scan",
            Page::NetHosts => "Hosts file",
            Page::Support => "Diagnostics & support",
            Page::HealthCheck => "Full health check",
            Page::Settings => "Settings",
            Page::About => "About Kitbag",
            Page::Gallery => "Component gallery",
            Page::DiagSlow => "Why is this PC slow?",
            Page::DiagCrashes => "Crashes & blue screens",
            Page::DiagReliability => "Reliability history",
            Page::DiagMemory => "Memory test results",
            Page::DiagStress => "Stress test",
            Page::DiagSoft => "Software problems",
            Page::DiagProcs => "Running program check",
            Page::NetSpeed => "Internet speed test",
            Page::DiagUpdate => "Update troubleshooter",
            Page::Help => "Help: what to try next",
            Page::Toolbox => "Toolbox",
            Page::Snapshots => "Snapshots",
            Page::CustomerSummary => "Customer summary",
            Page::Notes => "Notes for this PC",
            Page::SysDevices => "Problem devices",
            Page::SysPrinters => "Printers",
            Page::SysSoftware => "Software & updates",
            Page::SysSecurity => "Security check",
            Page::SysAccounts => "Accounts & admins",
            Page::NetDoctor => "Network doctor",
            Page::NetTrace => "Traceroute",
            Page::NetPing => "Ping graph",
            Page::NetDns => "DNS lookup",
            Page::NetPorts => "Port scanner",
            Page::NetListen => "Listening ports",
            Page::NetPublicIp => "Public IP & ISP",
            Page::NetWifi => "Wi-Fi diagnostics",
            Page::NetShares => "Mapped drives",
            Page::DiskVolumes => "Volumes & health",
            Page::DiskSmart => "SMART details",
            Page::DiskSpace => "Space analyzer",
            Page::DiskLarge => "Large & old files",
            Page::DiskDupes => "Duplicate finder",
            Page::DiskSimilar => "Similar pictures",
            Page::DiskBad => "Damaged & mislabeled",
            Page::DiskCleanup => "Cleanup assistant",
            Page::DiskEmpty => "Empty folders",
            Page::DiskSpeed => "Speed test",
            Page::DiskScan => "Read-error scan",
            Page::DiskLongPaths => "Long paths",
            Page::DiskPerms => "Permissions",
            Page::UtilHash => "File hash",
            Page::UtilSubnet => "Subnet calculator",
            Page::UtilPass => "Password generator",
            Page::FixIt => "One-click fixes",
            Page::Report => "Ticket report",
        }
    }

    pub fn icon(self) -> &'static str {
        use egui_phosphor::regular as i;
        match self {
            Page::Home => i::HOUSE,
            Page::SysOverview => i::MONITOR,
            Page::SysProcs => i::CPU,
            Page::SysStartup => i::ROCKET_LAUNCH,
            Page::SysEvents => i::WARNING_OCTAGON,
            Page::SysServices => i::GEAR_SIX,
            Page::SysHardware => i::DESKTOP_TOWER,
            Page::SysBattery => i::BATTERY_HIGH,
            Page::SysDevices => i::USB,
            Page::SysPrinters => i::PRINTER,
            Page::SysSoftware => i::PACKAGE,
            Page::SysSecurity => i::SHIELD_CHECK,
            Page::SysAccounts => i::USERS,
            Page::NetDoctor => i::STETHOSCOPE,
            Page::NetTrace => i::SIGNPOST,
            Page::NetPing => i::PULSE,
            Page::NetDns => i::GLOBE,
            Page::NetPorts => i::PLUGS_CONNECTED,
            Page::NetListen => i::PLUGS,
            Page::NetPublicIp => i::GLOBE_HEMISPHERE_WEST,
            Page::NetWifi => i::WIFI_HIGH,
            Page::NetShares => i::LINK,
            Page::NetLan => i::DEVICES,
            Page::NetHosts => i::LIST_MAGNIFYING_GLASS,
            Page::Support => i::LIFEBUOY,
            Page::SysTasks => i::CALENDAR_CHECK,
            Page::SysTemps => i::THERMOMETER,
            Page::Compliance => i::SEAL_CHECK,
            Page::HealthCheck => i::HEART_STRAIGHT,
            Page::Settings => i::GEAR,
            Page::About => i::INFO,
            Page::Gallery => i::SQUARES_FOUR,
            Page::DiagSlow => i::GAUGE,
            Page::DiagCrashes => i::BUG,
            Page::DiagReliability => i::CLOCK_COUNTER_CLOCKWISE,
            Page::DiagMemory => i::MEMORY,
            Page::DiagStress => i::LIGHTNING,
            Page::DiagSoft => i::PACKAGE,
            Page::DiagProcs => i::SEAL_CHECK,
            Page::NetSpeed => i::WIFI_HIGH,
            Page::DiagUpdate => i::ARROWS_CLOCKWISE,
            Page::Help => i::BOOK_OPEN,
            Page::Toolbox => i::TOOLBOX,
            Page::Snapshots => i::CAMERA,
            Page::CustomerSummary => i::CLIPBOARD_TEXT,
            Page::Notes => i::NOTE_PENCIL,
            Page::DiskVolumes => i::HARD_DRIVES,
            Page::DiskSmart => i::HEARTBEAT,
            Page::DiskSpace => i::CHART_PIE,
            Page::DiskLarge => i::FILE,
            Page::DiskDupes => i::COPY,
            Page::DiskSimilar => i::IMAGES,
            Page::DiskBad => i::FILE_X,
            Page::DiskCleanup => i::BROOM,
            Page::DiskEmpty => i::FOLDER_DASHED,
            Page::DiskSpeed => i::GAUGE,
            Page::DiskScan => i::SCAN,
            Page::DiskLongPaths => i::RULER,
            Page::DiskPerms => i::LOCK,
            Page::UtilHash => i::HASH,
            Page::UtilSubnet => i::NETWORK,
            Page::UtilPass => i::KEY,
            Page::FixIt => i::FIRST_AID_KIT,
            Page::Report => i::FILE_TEXT,
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Page::Home => "Health at a glance and one-click starting points.",
            Page::SysOverview => "OS, CPU, memory and uptime of this machine.",
            Page::SysStartup => "Programs that launch when Windows starts, and leftovers whose program is gone.",
            Page::SysServices => "Windows services, with automatic ones that are not running highlighted. Read only.",
            Page::SysHardware => "Model, serial number, BIOS, CPU, memory modules and graphics, ready to paste into a ticket.",
            Page::SysDevices => "Devices Windows flags with an error (the yellow ! in Device Manager) and the oldest drivers.",
            Page::SysPrinters => "Installed printers, their status and queued jobs.",
            Page::SysSoftware => "Everything installed, and which programs have newer versions available (winget).",
            Page::SysSecurity => "Antivirus, firewall, encryption, updates, activation and more on one page.",
            Page::SysAccounts => "Local user accounts, who is an administrator, and risky settings.",
            Page::SysBattery => "How much charge the battery holds now compared with when it was new.",
            Page::SysEvents => "Recent crashes and errors from the Windows logs, grouped and explained.",
            Page::SysProcs => "Which programs use the most memory, and which are hammering the disk.",
            Page::NetDoctor => "Checks connectivity layer by layer and explains where it breaks.",
            Page::NetPing => "Ping a host continuously and watch for drops and spikes.",
            Page::NetTrace => "See every router between this PC and a destination, and where traffic stops.",
            Page::NetDns => "Resolve a hostname through this machine's own resolver.",
            Page::NetPublicIp => "The address the internet sees for this connection, and who your ISP is.",
            Page::NetListen => "Which program is listening on which port, and whether it is open to the network.",
            Page::NetWifi => "Signal, channel, speed and crowding from nearby networks, with advice.",
            Page::NetPorts => "Check which TCP ports answer on a host.",
            Page::Compliance => "Check this PC against a security baseline: pass, fail, or could not check. Built for IT.",
            Page::SysTemps => "Processor, graphics card and drive temperatures, live, with warnings when something runs hot.",
            Page::SysTasks => "What runs by itself on a schedule, whether it works, and anything that looks odd.",
            Page::NetLan => "Find every device on your local network, with its name and maker.",
            Page::Support => "Crash reports, the log, and what to send when something goes wrong.",
            Page::NetHosts => "The hosts file can silently redirect websites. See every entry and what is suspicious.",
            Page::HealthCheck => "One pass over storage, memory, security, updates, battery, start-up, services and errors.",
            Page::Settings => "Text size, contrast, start page and where Kitbag keeps its files.",
            Page::About => "Version, licence, credits and privacy.",
            Page::Gallery => "Every component and state, for checking the design. Debug builds only.",
            Page::DiagSlow => "Checks processor, memory, disk, heat, power plan and start-up load together and names the likely cause.",
            Page::DiagCrashes => "Reads blue-screen codes, crash dumps and application crashes and says what they usually mean.",
            Page::DiagReliability => "A day-by-day view of failures and installs, linking problems to what changed just before.",
            Page::DiagMemory => "Shows the result of Windows Memory Diagnostic and can start a new test.",
            Page::DiagStress => "Loads the processor and memory for a short time and watches heat and speed. Cancel any time.",
            Page::DiagSoft => "Pending restarts, broken uninstall entries, duplicate runtimes and a disabled installer service.",
            Page::DiagProcs => "Checks the signatures of running programs and flags impostors and unsigned programs in user folders.",
            Page::NetSpeed => "Measures download speed with a short test. Contacts the internet only when you click.",
            Page::DiagUpdate => "Finds why updates fail: services, pending restart, policy, space and the error codes in the log.",
            Page::Help => "Offline step-by-step guides for everyday problems, linked to the tools that help.",
            Page::Toolbox => "Finds and starts companion tools such as Process Explorer and Autoruns if you have copied them next to Kitbag.",
            Page::Snapshots => "Save the state of this PC, change something, save again, and see exactly what changed.",
            Page::CustomerSummary => "A plain-language summary of what was checked, found and done, ready to hand over.",
            Page::Notes => "Notes kept with this PC's history, so the next visit starts with context.",
            Page::NetShares => "Network drives mapped on this PC and whether they are connected.",
            Page::DiskSmart => "Deep drive health from S.M.A.R.T.: remapped sectors, wear, temperature, age.",
            Page::DiskVolumes => "Free space on every drive, plus physical drive health.",
            Page::DiskSpace => "See which folders are using the space (like WinDirStat).",
            Page::DiskLarge => "The biggest files, optionally only ones nobody has touched in a long time.",
            Page::DiskSimilar => "Find pictures that look the same even if resized or re-saved. Read-only.",
            Page::DiskBad => "Files whose contents do not match their name, and pictures that are damaged.",
            Page::DiskDupes => "Find identical files wasting space. Read-only: you decide what to delete.",
            Page::DiskCleanup => "Clear temp files and caches that are safe to remove.",
            Page::DiskEmpty => "Folders that contain nothing at all.",
            Page::DiskSpeed => "Measure how fast a drive reads and writes.",
            Page::DiskScan => "Read every file and report ones that fail or read very slowly.",
            Page::DiskLongPaths => "Paths longer than Windows' 260-character limit break many programs.",
            Page::DiskPerms => "See exactly who can access a file or folder.",
            Page::UtilHash => "SHA-256 and MD5 of any file. Drop a file on the window.",
            Page::UtilSubnet => "IPv4 network, broadcast and host range from CIDR notation.",
            Page::UtilPass => "Strong random passwords from the OS secure random source.",
            Page::FixIt => "Safe, confirmed fixes for common Windows problems.",
            Page::Report => "System, volumes and network in one block you can paste into a ticket.",
        }
    }

    /// Stable name used in saved settings and the `KITBAG_PAGE` launch option.
    pub fn id(self) -> String {
        format!("{self:?}")
    }

    pub fn all() -> Vec<Page> {
        std::iter::once(Page::Home).chain(Category::ALL.iter().flat_map(|c| c.pages().iter().copied())).chain([Page::Settings, Page::About]).chain(cfg!(debug_assertions).then_some(Page::Gallery)).collect()
    }

    pub fn from_id(id: &str) -> Option<Page> {
        Page::all().into_iter().find(|p| p.id().eq_ignore_ascii_case(id.trim()))
    }

    /// Search used by both the sidebar box and the Ctrl+K launcher: every word must appear
    /// in the title, description or category name.
    pub fn matches(self, query: &str) -> bool {
        let hay = format!("{} {} {}", self.title(), self.blurb(), self.category().map(|c| c.name()).unwrap_or("")).to_lowercase();
        query.to_lowercase().split_whitespace().all(|w| hay.contains(w))
    }

    /// Lower is a better match for `query` (title first, then description).
    pub fn match_rank(self, query: &str) -> u8 {
        let q = query.trim().to_lowercase();
        let t = self.title().to_lowercase();
        if t.starts_with(&q) {
            0
        } else if t.contains(&q) {
            1
        } else {
            2
        }
    }

    pub fn category(self) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.pages().contains(&self))
    }

    /// Pages that operate on the shared "target path" bar.
    pub fn uses_path(self) -> bool {
        matches!(
            self,
            Page::DiskSpace
                | Page::DiskLarge
                | Page::DiskDupes
                | Page::DiskSimilar
                | Page::DiskBad
                | Page::DiskEmpty
                | Page::DiskSpeed
                | Page::DiskScan
                | Page::DiskLongPaths
                | Page::DiskPerms
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_exactly_one_category() {
        let all: Vec<Page> = Category::ALL.iter().flat_map(|c| c.pages().iter().copied()).collect();
        for p in &all {
            assert_eq!(all.iter().filter(|x| *x == p).count(), 1, "{p:?} listed twice");
            assert!(p.category().is_some());
        }
        assert_eq!(all.len(), 60); // everything except Home
    }

    #[test]
    fn ids_round_trip() {
        for p in Page::all() {
            assert_eq!(Page::from_id(&p.id()), Some(p));
        }
        assert_eq!(Page::from_id("syshardware"), Some(Page::SysHardware));
        assert_eq!(Page::from_id("nonsense"), None);
    }

    #[test]
    fn search_needs_every_word() {
        assert!(Page::SysHardware.matches("hardware serial"));
        assert!(Page::SysHardware.matches("HARDWARE"));
        assert!(!Page::SysHardware.matches("hardware wifi"));
        assert!(Page::NetLan.match_rank("local") == 0);
        assert!(Page::NetLan.match_rank("network") == 1);
    }

    #[test]
    fn every_page_reference_in_help_and_findings_resolves() {
        for g in kitbag_core::help::GUIDES {
            for p in g.pages {
                assert!(
                    Page::from_id(p).is_some(),
                    "guide {} points at unknown page {p}",
                    g.id
                );
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/src");
        let mut seen = 0;
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            for part in text.split(".page(\"").skip(1) {
                let id = part.split('"').next().unwrap();
                assert!(
                    Page::from_id(id).is_some(),
                    "{} refers to unknown page {id}",
                    entry.path().display()
                );
                seen += 1;
            }
        }
        assert!(seen > 0);
        for c in kitbag_core::toolbox::COMPANIONS {
            if let Some(p) = c.used_by {
                assert!(
                    Page::from_id(p).is_some(),
                    "toolbox refers to unknown page {p}"
                );
            }
        }
    }
}
