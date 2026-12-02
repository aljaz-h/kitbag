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
            Category::System => &[Page::SysOverview, Page::SysProcs, Page::SysStartup, Page::SysEvents, Page::SysServices, Page::SysHardware, Page::SysBattery, Page::SysDevices, Page::SysPrinters, Page::SysSoftware],
            Category::Network => &[Page::NetDoctor, Page::NetTrace, Page::NetPing, Page::NetDns, Page::NetPublicIp, Page::NetPorts, Page::NetListen, Page::NetWifi, Page::NetShares],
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
            Category::Security => &[Page::SysSecurity, Page::SysAccounts],
            Category::Utilities => &[Page::UtilHash, Page::UtilSubnet, Page::UtilPass],
            Category::Fix => &[Page::FixIt],
            Category::Reports => &[Page::Report],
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
        assert_eq!(all.len(), 39); // everything except Home
    }
}
