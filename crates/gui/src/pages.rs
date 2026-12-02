//! The navigation model: every tool is a `Page`, every page belongs to one `Category`.
//! The sidebar is generated from this, so adding a tool = add a variant + one line each.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    System,
    Network,
    Disk,
    Utilities,
    Reports,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::System,
        Category::Network,
        Category::Disk,
        Category::Utilities,
        Category::Reports,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Category::System => "System",
            Category::Network => "Network",
            Category::Disk => "Disk & Storage",
            Category::Utilities => "Utilities",
            Category::Reports => "Reports",
        }
    }

    pub fn icon(self) -> &'static str {
        use egui_phosphor::regular as i;
        match self {
            Category::System => i::MONITOR,
            Category::Network => i::GLOBE,
            Category::Disk => i::HARD_DRIVES,
            Category::Utilities => i::WRENCH,
            Category::Reports => i::FILE_TEXT,
        }
    }

    pub fn pages(self) -> &'static [Page] {
        match self {
            Category::System => &[Page::SysOverview, Page::SysProcs],
            Category::Network => &[Page::NetDoctor, Page::NetTrace, Page::NetDns, Page::NetPorts, Page::NetShares],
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
            Category::Utilities => &[Page::UtilHash, Page::UtilSubnet, Page::UtilPass],
            Category::Reports => &[Page::Report],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    SysOverview,
    SysProcs,
    NetDoctor,
    NetTrace,
    NetDns,
    NetPorts,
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
    Report,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::SysOverview => "System overview",
            Page::SysProcs => "Processes & disk I/O",
            Page::NetDoctor => "Network doctor",
            Page::NetTrace => "Traceroute",
            Page::NetDns => "DNS lookup",
            Page::NetPorts => "Port scanner",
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
            Page::Report => "Ticket report",
        }
    }

    pub fn icon(self) -> &'static str {
        use egui_phosphor::regular as i;
        match self {
            Page::Home => i::HOUSE,
            Page::SysOverview => i::MONITOR,
            Page::SysProcs => i::CPU,
            Page::NetDoctor => i::STETHOSCOPE,
            Page::NetTrace => i::SIGNPOST,
            Page::NetDns => i::GLOBE,
            Page::NetPorts => i::PLUGS_CONNECTED,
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
            Page::Report => i::FILE_TEXT,
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Page::Home => "Health at a glance and one-click starting points.",
            Page::SysOverview => "OS, CPU, memory and uptime of this machine.",
            Page::SysProcs => "Which programs use the most memory, and which are hammering the disk.",
            Page::NetDoctor => "Checks connectivity layer by layer and explains where it breaks.",
            Page::NetTrace => "See every router between this PC and a destination, and where traffic stops.",
            Page::NetDns => "Resolve a hostname through this machine's own resolver.",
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
        assert_eq!(all.len(), 24); // everything except Home
    }
}
