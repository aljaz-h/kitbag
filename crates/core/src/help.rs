//! Built-in troubleshooting guides: short, practical "what to try, in what order" notes for the
//! problems technicians meet every day. They work offline (they are part of the program) and
//! point at the Kitbag tools that help with each step.

pub struct Guide {
    pub id: &'static str,
    pub title: &'static str,
    /// Words people search for.
    pub keywords: &'static str,
    pub summary: &'static str,
    pub steps: &'static [&'static str],
    /// Kitbag pages that help (page ids, e.g. "SysTemps").
    pub pages: &'static [&'static str],
    /// When to stop fiddling and escalate.
    pub escalate: &'static str,
}

pub const GUIDES: &[Guide] = &[
    Guide {
        id: "slow-pc",
        title: "The PC is slow",
        keywords: "slow lag freezing sluggish takes forever performance",
        summary: "Slowness has a handful of usual causes. Check them in this order: it takes five minutes.",
        steps: &[
            "Restart the PC. Many slow PCs have not been restarted for weeks.",
            "Run \"Why is this PC slow?\": it checks processor, memory, disk, heat, start-up load and drive health together.",
            "Look at what is busy right now (Processes & disk I/O). One runaway program is the most common cause.",
            "Check free space on the Windows drive: under 10% free makes Windows crawl.",
            "Check Start-up programs and disable what is not needed.",
            "If the PC has a hard disk (not an SSD), an SSD upgrade is the biggest improvement available.",
            "Check temperatures and run the Stress test: a PC that is fast at first and slow later is usually overheating.",
        ],
        pages: &["SysProcs", "SysStartup", "SysTemps", "DiskCleanup", "DiskSmart"],
        escalate: "If the drive reports problems in SMART details, back up first and replace it before doing anything else.",
    },
    Guide {
        id: "blue-screen",
        title: "Blue screens and unexpected restarts",
        keywords: "bsod blue screen crash restart reboot stop code freeze power off random",
        summary: "A blue screen names a stop code. The same code repeating points at a real fault; a single one is often a one-off.",
        steps: &[
            "Run \"Crashes & blue screens\": it lists each stop code, what it usually means and how often it happened.",
            "Think about what changed before the first one: a new driver, update, device or program (see Reliability history).",
            "If the stop codes mention drivers, update or roll back the graphics, network and storage drivers (Driver check).",
            "If they mention memory or vary a lot, run the Stress test and the Windows Memory Diagnostic.",
            "If the PC simply switches off without an error, suspect heat or power: check temperatures, clean the fans, try another power cable or socket.",
            "Check the drive with SMART details, and run sfc /scannow and DISM from One-click fixes.",
            "Unplug USB devices you do not need and test again.",
        ],
        pages: &["SysEvents", "SysDevices", "SysTemps", "DiskSmart", "FixIt"],
        escalate: "If it keeps happening after drivers and memory are ruled out, back up the data and suspect the drive, motherboard or power supply.",
    },
    Guide {
        id: "app-crashes",
        title: "A program keeps crashing",
        keywords: "program application crash hang not responding closes error exe",
        summary: "A crashing program is usually damaged, outdated, or fighting with an add-in or driver.",
        steps: &[
            "Update the program and Windows.",
            "Restart the PC, then start only that program.",
            "Disable add-ins or plug-ins (Outlook add-ins, browser extensions).",
            "Repair or reinstall the program (Settings > Apps > Advanced options, or its installer).",
            "If the crash names a graphics driver file, clean-install the graphics driver.",
            "If many different programs crash, run sfc /scannow and test the memory.",
        ],
        pages: &["SysSoftware", "SysDevices", "FixIt"],
        escalate: "If only one document makes it crash, the document is damaged: restore from backup.",
    },
    Guide {
        id: "update-fails",
        title: "Windows Update fails",
        keywords: "windows update fail error 0x8007 stuck pending download install cumulative",
        summary: "Most update failures come from a damaged update cache, a damaged component store, or no connection to the update server.",
        steps: &[
            "Restart the PC and try again: a pending restart blocks updates.",
            "Run the Windows Update troubleshooter: it reads each failed update's error code and explains it.",
            "Check there is at least 10 GB free on the Windows drive.",
            "Run \"Reset Windows Update components\" in One-click fixes, then check for updates again.",
            "Run DISM (Repair Windows image) and then sfc /scannow.",
            "On a company PC, errors starting 0x8024401 or 0x8024402 mean the update server cannot be reached: check the network and tell IT.",
        ],
        pages: &["FixIt", "DiskCleanup", "NetDoctor"],
        escalate: "If a specific update fails again and again after all of this, download it from the Microsoft Update Catalog and install it by hand.",
    },
    Guide {
        id: "no-internet",
        title: "No internet or a flaky connection",
        keywords: "internet wifi network offline dns slow connection cannot connect dropped",
        summary: "Work from the PC outwards: adapter, router, DNS, internet. The Connection test does this and tells you where it stops.",
        steps: &[
            "Run the Connection test. The first failing step is the problem.",
            "No adapter or no address: check the cable, the Wi-Fi switch and airplane mode, then \"Release and renew IP address\".",
            "Router answers but the internet does not: restart the modem and router, then phone the provider.",
            "Internet works by number but not by name: it is DNS. Try 1.1.1.1 or 8.8.8.8 as DNS servers, and flush the DNS cache.",
            "Secure pages fail but plain ones load: check the date and time, a proxy, or security software blocking HTTPS.",
            "A sign-in page in the way (hotel, guest Wi-Fi): open a browser and complete it.",
            "If only some devices are affected, check the Wi-Fi signal and look for packet loss to the router.",
        ],
        pages: &["NetDoctor", "NetWifi", "NetPing", "NetTrace", "FixIt"],
        escalate: "If the router itself shows packet loss on a cable, replace the cable and port before blaming the provider.",
    },
    Guide {
        id: "wifi-drops",
        title: "Wi-Fi drops or is weak",
        keywords: "wifi wireless signal weak drops disconnect roaming access point channel",
        summary: "Wi-Fi problems are almost always distance, interference or a driver.",
        steps: &[
            "Run the Wi-Fi signal monitor and walk to where the problem happens.",
            "Under 40% signal: move closer to the access point or add one.",
            "Check the Wi-Fi diagnostics page for crowded channels; change the access point's channel.",
            "Update the Wi-Fi driver and turn off power saving for the adapter (Device Manager > adapter > Power Management).",
            "If the PC jumps between access points, reduce the roaming aggressiveness in the adapter's advanced settings.",
            "Use a cable for anything important.",
        ],
        pages: &["NetWifi", "SysDevices", "NetDoctor"],
        escalate: "If many devices drop at the same time, the access point or router is the problem.",
    },
    Guide {
        id: "printer",
        title: "The printer will not print",
        keywords: "printer print queue offline stuck spooler jobs network printer driver",
        summary: "Check the printer is reachable, then the queue, then the driver.",
        steps: &[
            "Run the Printer connection test to see whether each network printer answers.",
            "If it does not answer, check power, network cable or Wi-Fi, and that its address has not changed (give it a fixed address in the router).",
            "If jobs are stuck, use \"Clear stuck print jobs\" in One-click fixes (it restarts the print service).",
            "Check the printer is not set to \"Use Printer Offline\".",
            "If only one program cannot print, try printing to PDF to separate the program from the printer.",
            "Reinstall the printer with the maker's current driver if the driver is old.",
        ],
        pages: &["SysPrinters", "FixIt", "NetPing"],
        escalate: "If the printer prints a test page from its own panel but not from any PC, the problem is the network or its settings, not Windows.",
    },
    Guide {
        id: "disk-failing",
        title: "A drive may be failing",
        keywords: "disk drive failing smart errors clicking bad sectors ssd hdd health",
        summary: "Growing SMART error counts mean the drive is wearing out. Treat it as urgent: back up first.",
        steps: &[
            "Back up the important files now, before running anything that stresses the drive.",
            "Open SMART details and Drive & battery trends: a count that keeps growing is the real warning.",
            "Do not run repair tools such as chkdsk on a drive with growing bad sectors before the backup is done.",
            "Clone or replace the drive, then restore.",
            "If the drive is an SSD with high wear, check what writes so much before the replacement wears out too.",
        ],
        pages: &["DiskSmart", "DiskVolumes", "DiskScan"],
        escalate: "If the drive makes clicking noises or disappears, stop using it and consider a data-recovery service.",
    },
    Guide {
        id: "overheating",
        title: "Overheating and fans",
        keywords: "hot heat temperature fan loud throttling shutdown dust thermal paste laptop",
        summary: "Heat slows a PC down and shortens its life. Dust is the usual cause.",
        steps: &[
            "Check the Temperatures page and run the Stress test to see how hot it gets under load.",
            "Clean the fans, vents and heatsink with compressed air (switch the PC off first).",
            "Check every fan spins; a stopped fan needs replacing.",
            "Laptops: use a hard surface and keep the vents clear.",
            "On a PC more than four years old, replace the dried-out thermal paste on the processor.",
            "Check the power plan is not set to maximum performance on a laptop that overheats.",
        ],
        pages: &["SysTemps", "DiagStress"],
        escalate: "If it shuts down by itself at high temperature even after cleaning, the cooler or heatsink needs replacing.",
    },
    Guide {
        id: "battery",
        title: "Battery drains fast",
        keywords: "battery laptop drain charge capacity worn replace",
        summary: "A battery loses capacity with age. Compare its capacity with when it was new.",
        steps: &[
            "Open Battery health: capacity under about 60% of new means a worn battery.",
            "Run Drive & battery trends to see how fast capacity has been falling on this PC.",
            "Check what uses power (Processes & disk I/O) and screen brightness.",
            "Use the Balanced power plan.",
            "Replace the battery if the runtime is no longer enough.",
        ],
        pages: &["SysBattery", "SysProcs"],
        escalate: "A swollen or deformed battery is dangerous: stop using it and have it replaced.",
    },
    Guide {
        id: "uninstall-fails",
        title: "A program will not uninstall",
        keywords: "uninstall remove program cannot installer broken leftover msi",
        summary: "Usually the uninstaller file is gone, or the installer service is not working.",
        steps: &[
            "Run Software problems: it lists programs whose uninstaller is missing and any pending restart.",
            "Restart the PC and try again (a pending restart blocks installers).",
            "Reinstall the program over the top, then uninstall it properly.",
            "Run Microsoft's Program Install and Uninstall troubleshooter to remove a stubborn entry.",
            "Check the Windows Installer service is not disabled.",
        ],
        pages: &["SysSoftware"],
        escalate: "If a security product will not uninstall, use the maker's removal tool.",
    },
    Guide {
        id: "malware",
        title: "Suspicious programs or possible malware",
        keywords: "malware virus suspicious unsigned ransomware popup hijack trojan infected",
        summary: "Kitbag is not an antivirus. It can point at what deserves a closer look.",
        steps: &[
            "Run the Running program check for programs pretending to be Windows files or changed after signing.",
            "Check Start-up programs, Scheduled tasks and the Hosts file for entries you do not recognise.",
            "Check Security check: antivirus on, firewall on, protection up to date.",
            "Run a full scan with Microsoft Defender, and Defender Offline for stubborn cases.",
            "Change important passwords from a different, clean device if you suspect data theft.",
        ],
        pages: &["SysStartup", "SysTasks", "NetHosts", "SysSecurity", "NetListen"],
        escalate: "If files are being encrypted or a ransom is demanded, switch the PC off and disconnect it from the network now.",
    },
    Guide {
        id: "low-disk-space",
        title: "The drive is full",
        keywords: "disk full space storage low cleanup c drive large files",
        summary: "Find what is using the space before deleting anything.",
        steps: &[
            "Open the Space analyzer on the Windows drive to see which folders are big.",
            "Run the Cleanup assistant for temp files, caches and old update downloads.",
            "Check Large & old files and the Duplicate finder.",
            "Empty the recycle bin and uninstall programs nobody uses.",
            "If the drive is small, move the user's documents and pictures to another drive or the cloud.",
        ],
        pages: &["DiskSpace", "DiskCleanup", "DiskLarge", "DiskDupes"],
        escalate: "Never delete the Windows, Program Files or ProgramData folders by hand.",
    },
    Guide {
        id: "usb-not-working",
        title: "A USB device is not recognised",
        keywords: "usb device not recognised not working keyboard mouse drive port unknown device",
        summary: "Try the simple things first: port, cable, driver.",
        steps: &[
            "Try another USB port (directly on the PC, not a hub) and another cable.",
            "Open Problem devices: an error code explains what Windows thinks is wrong.",
            "Run the Driver check for unknown devices and old drivers.",
            "Disable USB selective suspend in the power plan if devices disconnect now and then.",
            "Test the device on another PC to see whether the device or the PC is at fault.",
        ],
        pages: &["SysDevices", "SysEvents"],
        escalate: "If several different devices fail on every port, the USB controller or motherboard may be failing.",
    },
    Guide {
        id: "boot-problems",
        title: "Windows will not start",
        keywords: "boot start startup black screen won't turn on no boot repair recovery",
        summary: "Kitbag runs inside Windows, so it cannot help until Windows starts. These are the usual first steps.",
        steps: &[
            "Unplug every USB device and try again.",
            "Hold the power button to switch off three times in a row to open the Windows Recovery Environment, then try Startup Repair.",
            "Try Safe Mode, then remove the last program or driver that was installed.",
            "From the recovery command prompt, run sfc /scannow /offbootdir and DISM against the offline image.",
            "If the drive is not detected in the BIOS, check the cable and the drive.",
            "Once it starts again, run Crashes & blue screens and Drive & battery trends.",
        ],
        pages: &["SysEvents", "DiskSmart"],
        escalate: "If the drive is not detected at all, or the PC does not power on, it is a hardware repair.",
    },
    Guide {
        id: "outlook-teams",
        title: "Outlook, Teams or the browser is slow or broken",
        keywords: "outlook teams browser chrome edge slow cache profile office crash email",
        summary: "Caches and add-ins cause most day-to-day trouble with these programs.",
        steps: &[
            "Close the program completely, including from the tray.",
            "Use the Cleanup assistant to clear its cache (Browser, Teams and Outlook caches are listed).",
            "Start Outlook in safe mode (hold Ctrl while starting) to test without add-ins.",
            "Check the mailbox file (.ost) is not huge and the drive has free space.",
            "Update the program and Windows.",
            "Create a fresh profile if only one user is affected.",
        ],
        pages: &["DiskCleanup", "SysProcs"],
        escalate: "If a whole team has the same problem, check the service status page of the provider.",
    },
];

pub fn find(id: &str) -> Option<&'static Guide> {
    GUIDES.iter().find(|g| g.id == id)
}

/// Every word of the query must appear in the title, keywords, summary or steps.
pub fn search(query: &str) -> Vec<&'static Guide> {
    let words: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    GUIDES
        .iter()
        .filter(|g| {
            let hay = format!(
                "{} {} {} {}",
                g.title,
                g.keywords,
                g.summary,
                g.steps.join(" ")
            )
            .to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .collect()
}

pub fn to_text(g: &Guide) -> String {
    let mut s = format!("{}\n{}\n\n", g.title, g.summary);
    for (i, st) in g.steps.iter().enumerate() {
        s.push_str(&format!("{}. {st}\n", i + 1));
    }
    s.push_str(&format!("\nEscalate: {}\n", g.escalate));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_guides_are_complete() {
        let mut ids: Vec<&str> = GUIDES.iter().map(|g| g.id).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
        for g in GUIDES {
            assert!(g.steps.len() >= 4, "{} has too few steps", g.id);
            assert!(!g.escalate.is_empty() && !g.summary.is_empty() && !g.keywords.is_empty());
        }
    }

    #[test]
    fn every_guide_named_in_code_exists() {
        // Findings point at guides with .guide("id"); a typo would give a dead button.
        let sources = [
            include_str!("slow.rs"),
            include_str!("crashes.rs"),
            include_str!("reliability.rs"),
            include_str!("winupdate.rs"),
            include_str!("drivers.rs"),
            include_str!("connect.rs"),
            include_str!("speed.rs"),
            include_str!("wifimon.rs"),
            include_str!("printfix.rs"),
            include_str!("trends.rs"),
            include_str!("softissues.rs"),
            include_str!("procsig.rs"),
            include_str!("stress.rs"),
            include_str!("memdiag.rs"),
        ];
        let mut found = 0;
        for src in sources {
            for part in src.split(".guide(\"").skip(1) {
                let id = part.split('"').next().unwrap();
                assert!(find(id).is_some(), "unknown guide id {id:?}");
                found += 1;
            }
        }
        assert!(found > 10, "the scan found only {found} references");
    }

    #[test]
    fn search_needs_every_word() {
        assert!(search("blue screen").iter().any(|g| g.id == "blue-screen"));
        assert!(search("printer offline").iter().any(|g| g.id == "printer"));
        assert!(search("zzzz nothing").is_empty());
        assert!(search("").len() == GUIDES.len());
    }

    #[test]
    fn text_has_numbered_steps() {
        let t = to_text(find("slow-pc").unwrap());
        assert!(t.contains("1. Restart the PC"));
        assert!(t.contains("Escalate:"));
    }
}
