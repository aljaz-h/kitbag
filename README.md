<div align="center">

<img src="assets/logo.png" alt="Kitbag" width="420">

**A portable IT troubleshooting toolkit for Windows.**
One small file, nothing to install: diagnose slow PCs, flaky networks, failing disks and security gaps.

[![build](https://github.com/aljaz-h/kitbag/actions/workflows/build.yml/badge.svg)](https://github.com/aljaz-h/kitbag/actions/workflows/build.yml)
[![license](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)
![platform](https://img.shields.io/badge/platform-Windows-0078D6)
![rust](https://img.shields.io/badge/built%20with-Rust-b7410e)

[**Download**](https://github.com/aljaz-h/kitbag/releases/latest) | [Tools](#whats-inside) | [Command line](#command-line) | [Build from source](#build-from-source)

<img src="docs/screenshots/space.png" alt="Kitbag space analyzer" width="720">

</div>

## Why Kitbag

- **Portable.** `kitbag-<version>.exe` (desktop app) and `kb-<version>.exe` (terminal) are single files. Put them on a USB stick, run them on any Windows PC. No installer, no Visual C++ runtime needed.
- **Explains, not just dumps.** Results come with plain-language verdicts: "Traffic stops after hop 4", "3 sectors remapped: the surface is wearing out", "The PC shut down without a clean shutdown".
- **Safe by default.** Almost everything is read-only. The few tools that change anything ask first.
- Kitbag never phones home. Four features use the internet, each only when you click: **Public IP & ISP** (`kb net ip`) asks [ipinfo.io](https://ipinfo.io), so your public address is sent to that service; the **Connection test** (`kb diag connect`) contacts 1.1.1.1, 8.8.8.8, example.com and msftconnecttest.com; the **Internet speed test** (`kb diag speed`) downloads a 25 MB test file from speed.cloudflare.com (or the address in `KITBAG_SPEED_URL`); and **Check for updates** reads one small file from GitHub (off unless you click, or tick *Check when Kitbag starts*); **Update now** then downloads the release and installs it only if its signature verifies. Both honour your proxy and can be switched off by policy.
- Everything that changes the computer is written to a tamper-evident **audit log** with your user name (`kb audit show`).
- **Health at a glance.** The Home screen runs a quick check on start-up and shows traffic lights for storage, memory, security, updates, start-up programs, services and recent errors.
- **Fast to use.** Press **Ctrl+K** to jump to any tool, star the ones you use most to pin them to the top of the sidebar, and click any table header to sort.
- **Share what you find.** Save any result as text or a web page, or copy it into a ticket.
- **Free and open source** under the GPL-3.0.

<div align="center">
<img src="docs/screenshots/health-check.png" alt="Full health check" width="440">
<img src="docs/screenshots/fixit.png" alt="One-click fixes" width="440">
</div>

<div align="center">
<img src="docs/screenshots/home-health.png" alt="Home health summary" width="440">
<img src="docs/screenshots/launcher.png" alt="Ctrl+K quick launcher" width="440">
</div>

## What's inside

| | |
|---|---|
| **System** | Overview, top memory and disk users, startup programs, event-log errors explained, services, scheduled tasks, hardware inventory (serial numbers for warranty), battery health, problem devices and drivers, printers, installed software and available updates |
| **Network** | Network doctor, traceroute, live ping graph, DNS lookup, public IP and ISP, port scanner, listening ports and the program behind each, Wi-Fi diagnostics, local network scan (every device with name and maker), mapped drives, hosts file viewer |
| **Disk & Storage** | Volumes and health, SMART details, space analyzer, large and old files, duplicate finder, similar pictures, damaged or mislabeled files, cleanup assistant, empty folders, speed test, read-error scan, long paths, permissions |
| **Security** | One-page security check (antivirus, firewall, BitLocker, updates, activation, Secure Boot, TPM), local accounts and administrators |
| **Troubleshooting** | *Why is this PC slow?*, crashes and blue screens with the stop code explained, reliability history, Windows Update troubleshooter, driver check, step-by-step connection test, internet speed test, Wi-Fi signal monitor, printer connection test, drive and battery trends, stress test with temperature, memory-diagnostic results, software problems, running-program signature check |
| **Fix it** | One-click fixes: flush DNS, renew IP, restart Explorer, clear print queue, reset Winsock/TCP-IP, reset Windows Update, restart network adapters, resync the clock, `sfc`, `DISM` (always asks first), plus your own approved scripts, offline step-by-step guides (*what to try next*) and a toolbox that finds and starts Process Explorer, Autoruns and similar |
| **Reports** | Customer summary in plain language, before/after snapshots, notes kept with each PC, full health check, ticket report |
| **Utilities** | File hashes (SHA-256, MD5), IPv4 subnet calculator, password generator, ticket report |

<details>
<summary><b>Every tool with its terminal command</b></summary>

| Group | Tool | CLI |
|---|---|---|
| Home | Health dashboard, low-space warnings, quick actions | |
| System | System overview | `kb sys info` |
| | Top memory users, disk I/O per process | `kb sys procs`, `kb sys io` |
| | Startup programs (Windows) | `kb sys startup` |
| | Event log errors, grouped and explained (Windows) | `kb sys events --days 7` |
| | Services; automatic-but-stopped highlighted (Windows) | `kb sys services` |
| | Hardware inventory: model, serial, BIOS, RAM, GPU (Windows) | `kb sys hardware` |
| | Battery health (Windows laptops) | `kb sys battery` |
| | Problem devices and oldest drivers (Windows) | `kb sys devices` |
| | Printers, status and queued jobs (Windows) | `kb sys printers` |
| | Scheduled tasks, failing and suspicious ones flagged (Windows) | `kb sys tasks`, `kb sys tasks --all` |
| | Compliance check against a security baseline (pass, fail, could not check), collectable as JSON from many PCs | `kb compliance`, `kb compliance --out <folder>` |
| | Temperatures: processor, graphics card and drives, live with history. Per-core and AMD/Intel GPU values need LibreHardwareMonitor running (Windows) | `kb sys temps` |
| | Installed software, and updates via winget (Windows) | `kb sys software`, `kb sys software --updates` |
| | Why is this PC slow? (processor, memory, disk, heat, power plan, start-up) | `kb diag slow` |
| | Crashes and blue screens, stop codes explained (admin for crash dumps) | `kb diag crashes` |
| | Reliability history: failures and installs by day | `kb diag reliability` |
| | Memory diagnostic results, and start a new test | `kb diag memdiag` |
| | Stress test (processor and memory, with temperature) | `kb diag stress` |
| | Software problems: pending restarts, broken uninstalls, duplicate runtimes | `kb diag softissues` |
| | Running-program signature check | `kb diag procsig` |
| | Driver check: unsigned, old and recently changed drivers (also on the devices page) | `kb diag drivers` |
| | Printer connection test (also on the printers page) | `kb diag printports` |
| | Drive and battery trends against the last visit (also on the drive and battery pages) | `kb diag trends` |
| Security | Security health check: antivirus, firewall, BitLocker, updates, activation, Secure Boot, TPM (Windows) | `kb sys security` |
| | Local accounts and administrators (Windows) | `kb sys accounts` |
| Network | Network doctor (IP -> DNS -> HTTPS + diagnosis) | `kb net doctor` |
| | Listening ports and the program behind each (Windows) | `kb net listen` |
| | Wi-Fi diagnostics: signal, channel, crowding (Windows) | `kb net wifi` |
| | Public IP address and ISP (asks ipinfo.io) | `kb net ip` |
| | Local network scan: every device with name and maker (Windows) | `kb net lan` |
| | Hosts file with suspicious redirects flagged | `kb net hosts` |
| | Traceroute (where traffic stops) | `kb net trace example.com` |
| | Ping graph: live latency, loss and jitter | `kb net ping 1.1.1.1 --count 30` |
| | DNS lookup | `kb net dns example.com` |
| | Port scanner | `kb net port host 80,443,8000-8010` |
| | Mapped drives (Windows) | `kb net shares` |
| | Connection test: adapter, router, DNS through several servers, HTTPS, packet loss (contacts 1.1.1.1, 8.8.8.8, example.com, msftconnecttest.com) | `kb diag connect` |
| | Internet speed test (downloads 25 MB from speed.cloudflare.com) | `kb diag speed` |
| | Wi-Fi signal monitor (about a minute) | `kb diag wifimon` |
| Disk & Storage | Volumes with low-space warnings | `kb disk volumes` |
| | Physical drive health (Windows) | `kb disk health` |
| | SMART details (needs smartctl) | `kb disk smart` |
| | Space analyzer (folder sizes) | `kb disk tree C:\Users -d 3` |
| | Large & old files | `kb disk large C:\ --min-mb 500`, `kb disk old C:\ --days 365` |
| | Duplicate finder (read-only) | `kb disk dupes D:\ --min-mb 5` |
| | Similar pictures (resized/re-saved copies) | `kb disk similar D:\Photos` |
| | Damaged & mislabeled files | `kb disk bad D:\` |
| | Cleanup assistant (temp, caches) | `kb disk cleanup` (dry run), `kb disk cleanup user-temp --apply` |
| | Empty folders | `kb disk empty D:\` |
| | Speed test | `kb disk speed D:\ --mb 512` |
| | Read-error scan | `kb disk scan D:\` |
| | Long paths (over 260 chars) | `kb disk longpaths D:\` |
| | Permissions | `kb disk perms C:\Some\Folder` |
| Utilities | File hash (SHA-256 + MD5; drop a file on the window) | `kb util hash file` |
| | IPv4 subnet calculator | `kb util subnet 192.168.1.10/24` |
| | Password generator | `kb util pass -l 20` |
| Fix it | One-click fixes: flush DNS, reset Winsock/TCP-IP, restart Explorer, clear print queue, sfc, DISM (Windows, confirms first, most need admin) | `kb fix list`, `kb fix run flush-dns` |
| | Windows Update troubleshooter (services, policy, error codes, pending restart) | `kb diag winupdate` |
| | Your own approved scripts (SHA-256 checked, audited) | `kb fix hash file.ps1`, `kb fix scripts`, `kb fix script id` |
| | Offline help: what to try next, linked to the tools | `kb guide`, `kb guide "blue screen"` |
| | Toolbox: finds and starts Process Explorer, Autoruns, TCPView and others if you copied them beside Kitbag | |
| Reports | Full health check: storage, memory, security, updates, battery, start-up, services, errors | `kb health` |
| | Ticket report (system + volumes + network) | `kb report -o report.txt` |
| | Customer summary in plain language | `kb summary` |
| | Before and after snapshots | `kb snapshot take before`, `kb snapshot diff` |
| | Notes kept with each PC | `kb notes "text"`, `kb notes` |

</details>

The desktop app groups everything in a sidebar (only the group you are working in is open) and has a search box that finds any tool.

## Download

1. Go to the [latest release](https://github.com/aljaz-h/kitbag/releases/latest) and download `kitbag-<version>-windows-x64.zip`.
2. Unzip it and run `kitbag.exe` (older releases: `kitbag-<version>.exe`). For complete results (BitLocker, event logs, SMART, fixes) right-click it and choose **Run as administrator**.

Windows SmartScreen may warn about an unknown publisher because the program is not code-signed. Choose **More info**, then **Run anyway**.

**Updating.** From the first signed release on, the update card in the app has **Update now**: it downloads the new version, checks its signature, and replaces the program (portable copies swap files in place and keep your settings and policy; MSI installs run the new installer after the Windows administrator prompt). Releases up to 0.5.2 are not signed, so 0.6.0 (the first signed release) must be installed by hand once. If an update is ever interrupted, the next start puts the old version back; see [docs/RECOVERY.md](docs/RECOVERY.md).

Every change is built and tested on a real Windows machine by [GitHub Actions](https://github.com/aljaz-h/kitbag/actions); the same zip is available there as a build artifact.

## Command line

`kb` is scriptable and every command accepts `--json`.

```
kb net doctor                    # is the problem DNS, the router or the internet?
kb net trace example.com         # where does traffic stop?
kb sys security                  # security check at a glance
kb sys hardware                  # model and serial number
kb disk large C:\ --min-mb 500   # biggest files
kb disk cleanup                  # dry run; add --apply to delete (asks to confirm)
kb fix list                      # available one-click fixes
kb diag                          # list the troubleshooting tools; `kb diag slow` runs one
kb snapshot take before          # ...change something...  kb snapshot take after  &&  kb snapshot diff
kb guide "blue screen"           # offline step-by-step help
kb summary                       # plain-language summary for the PC's owner
kb notes "replaced the PSU"      # a note kept with this PC
kb report -o report.txt          # system, volumes and network in one ticket-ready file
```

## Saving and sharing results

Every page with results has **Save as text**, **Save as web page** and **Copy** at the bottom. Files go in a `kitbag-reports` folder next to the program (so they travel with a USB stick), or in Documents if that folder is read-only.

## Safety and privacy

- Everything is read-only except the **Cleanup assistant** and the **One-click fixes**, which ask for confirmation first. Cleanup only empties known temp and cache folders, never follows symlinks or junctions, and never touches a drive root.
- The speed test writes one temporary file in the folder you pick and removes it afterwards.
- Kitbag never phones home. **Public IP & ISP** (`kb net ip`) asks [ipinfo.io](https://ipinfo.io), so your public address is sent to that service, only when you click it.

## For IT departments

Kitbag can be deployed and managed centrally: a silent **MSI**, **Group Policy / Intune templates** (read-only mode, proxy, update feed, audit location), a **compliance check** against an editable baseline with script-friendly exit codes and JSON for collecting results from many PCs, an **audit log**, a **self-check** that explains empty pages (not administrator, PowerShell locked down, proxy), and proxy / TLS-inspection support. Releases include `SHA256SUMS.txt`, third-party licence notices and an SBOM. Everything is in **[docs/IT-ADMIN.md](docs/IT-ADMIN.md)**.

## If something goes wrong

- A crash never goes silent. Kitbag saves a plain-text report (version, Windows version, the error, a short log) in a `kitbag-crashes` folder next to the program, with your user name removed from paths.
- A problem inside one tool or background job shows an error on that page; the rest of the app keeps working.
- Next start, Kitbag tells you it closed unexpectedly and offers **Show folder**, **Copy report** and **Report on GitHub** (a prefilled issue). Nothing is ever sent automatically.
- **Reports → Diagnostics & support** lists reports and recent activity. Try it with `kitbag.exe --test-crash`.
- Releases include `SHA256SUMS.txt` so you can check your download.

## Settings, accessibility and About

The gear and info icons at the top of the sidebar open **Settings** (text size 75-200%, high contrast, reduce motion, start page, where files are kept) and **About** (version and build, the GPL-3.0-or-later licence and warranty notice, credits, privacy, links to the licences of every dependency).

Accessibility: everything can be used from the keyboard (Tab, Enter/Space, Ctrl+K to jump to a tool, Ctrl +/- to resize); focused items get a visible outline; icon-only buttons have names; findings always show a word (Problem, Check, OK) as well as a colour; text colours meet WCAG AA contrast on the dark theme. Kitbag exposes its controls to Windows screen readers through AccessKit. **That has not been tried with Narrator or NVDA yet**, so treat screen-reader support as untested and tell us what is missing.

## Known limits

- The troubleshooting tools (slow PC, crashes, reliability, updates, drivers, connection test, speed test, stress test, snapshots) are exercised on a GitHub Windows virtual machine on every change, which has no battery, Wi-Fi, printers or real temperature sensors and no real blue screens. **They have not been tried on real faulty PCs yet.** Where Windows gives no data they say "could not check" and why, rather than guessing. The stress test is short by default; set `KITBAG_STRESS_SECS` (5-300) for longer.
- Per-PC history, notes and snapshots are stored on the stick (or wherever Kitbag runs from) under `kitbag-reports\machines\<computer name>-<id>`. A PC reimaged with a new Windows identity starts a new history.
- The only third-party program Kitbag ships is `smartctl` (smartmontools, GPL-2.0-or-later), unmodified, in the `tools` folder with its licence text and a source link. Sysinternals tools are not redistributed (Microsoft's licence does not allow it); the *Toolbox* finds them if you copy them into the `tools` folder.
- Most system, security and network tools use Windows features (PowerShell, `netsh`, `winget`) and say so on other systems. They are tested on a GitHub Windows machine on every change, but that machine has no battery, Wi-Fi or physical disks, so **battery, Wi-Fi and the one-click fixes have not been exercised on real hardware yet**. Please report anything that looks wrong.
- Wi-Fi diagnostics read Windows' English labels.
- Folders Windows won't let you open are skipped (the count is shown); run as administrator to include more.
- "SMART details" needs `smartctl` from [smartmontools](https://www.smartmontools.org) (GPL). The release zip and MSI include it in `tools\` (version 7.5, checked against a pinned SHA-256 when built); you can also use your own copy next to `kitbag.exe`, or set `KITBAG_SMARTCTL`. Running it needs administrator rights.
- The speed test's read numbers can be inflated by the OS cache. The read-error scan finds unreadable or slow *files*; it is not a raw sector scan.
- The desktop app uses OpenGL; on machines without it (some VMs, remote sessions) it may not start.
- Unsigned programs that inspect the network are sometimes flagged by antivirus.

## Build from source

Install Rust from <https://rustup.rs> (MSVC toolchain), then:

```
cargo build --release --workspace
cargo test --workspace
```

Outputs `target\release\kitbag.exe` and `target\release\kb.exe`. `.cargo/config.toml` links the C runtime statically so the files run anywhere.

Tip: `KITBAG_PAGE=diskspace KITBAG_PATH=C:\Users kitbag` opens straight to a tool (page names are in `crates/gui/src/pages.rs`); add `KITBAG_AUTORUN=1` to start its scan.

## Project layout

```
crates/core   all tool logic and tests (no UI code)
crates/cli    `kb` terminal app
crates/gui    `kitbag` desktop app (pages.rs = navigation, theme.rs = Ash colors, ui_*.rs = pages)
```

Adding a tool: write a function in `core` with a test, add a `Page` variant in `pages.rs`, a `ui_*` function and a CLI subcommand.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). You may use, modify and redistribute Kitbag; derivative works must be released under the same license.
