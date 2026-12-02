# Kitbag

A portable IT troubleshooting toolkit written in Rust. One shared core library, two frontends:

- `kitbag` - desktop GUI (egui/eframe), "Ash" dark theme
- `kb` - terminal CLI (clap), scriptable with `--json`

## Tools

The GUI groups everything in a sidebar (only the group you are working in is open, plus a
search box). The CLI uses the same groups as subcommands.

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
| | Installed software, and updates via winget (Windows) | `kb sys software`, `kb sys software --updates` |
| Security | Security health check: antivirus, firewall, BitLocker, updates, activation, Secure Boot, TPM (Windows) | `kb sys security` |
| | Local accounts and administrators (Windows) | `kb sys accounts` |
| Network | Network doctor (IP -> DNS -> HTTPS + diagnosis) | `kb net doctor` |
| | Listening ports and the program behind each (Windows) | `kb net listen` |
| | Wi-Fi diagnostics: signal, channel, crowding (Windows) | `kb net wifi` |
| | Public IP address and ISP (asks ipinfo.io) | `kb net ip` |
| | Traceroute (where traffic stops) | `kb net trace example.com` |
| | Ping graph: live latency, loss and jitter | `kb net ping 1.1.1.1 --count 30` |
| | DNS lookup | `kb net dns example.com` |
| | Port scanner | `kb net port host 80,443,8000-8010` |
| | Mapped drives (Windows) | `kb net shares` |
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
| Reports | Ticket report (system + volumes + network) | `kb report -o report.txt` |

## Download

Every push is built and tested on a real Windows machine by GitHub Actions. Open the
**Actions** tab, pick the latest run and download the `kitbag-windows-x64` artifact: a zip with
`kitbag.exe` (GUI) and `kb.exe` (terminal). Pushing a tag such as `v0.1.0` also publishes it
as a GitHub Release. Nothing needs installing; run as administrator for the full results.

## Saving and sharing results

Every page that shows results has a bar at the bottom: **Save as text**, **Save as web page**
and **Copy**. Files go in a `kitbag-reports` folder next to the program (so they travel with a
USB stick), or in Documents if that folder is read-only.

## Build (on Windows)

Install Rust from https://rustup.rs (MSVC toolchain), then:

```
cargo build --release -p kitbag-gui
cargo build --release -p kitbag-cli
```

Outputs: `target\release\kitbag.exe` (GUI) and `target\release\kb.exe` (CLI).
Each is a single file you can copy to a USB stick. `.cargo/config.toml` enables `+crt-static`
so the .exe does not need the Visual C++ Redistributable.

Run the tests: `cargo test --workspace`

## Safety notes

- **Privacy:** Kitbag never phones home. The only tool that contacts the internet is "Public IP & ISP" (`kb net ip`), and only when you click it; it sends your public address to ipinfo.io like any website would.
- Everything is read-only except the Cleanup assistant and the confirmed One-click fixes. It only empties known temp/cache
  folders, never follows symlinks/junctions, never touches a drive root, and always asks
  for confirmation (GUI dialog, or `--apply` plus typing YES in the CLI).
- Duplicate finder, similar pictures, damaged-file check, empty folders, large files and the read-error scan never modify anything.
- The speed test writes one temp file in the folder you pick and removes it afterwards.

## Limits you should know about

- **Drive health, mapped drives and permissions run Windows tools** (PowerShell storage
  cmdlets, `net use`, `icacls`). They are written but were not run on Windows during
  development. Temperature/wear/hours can show n/a without administrator rights.
- **Folders you can't open are skipped** (for example System Volume Information), so a scan of
  a whole drive can total less than the drive's used space. The count of skipped folders is
  shown; running as administrator includes more of them.
- If you press Cancel, results are whatever was found so far (the status bar says so).
- The read-error scan finds unreadable or slow *files*; it is not a raw sector scan.
- "Drive health" is Windows' own health summary plus a few counters (temperature, wear,
  hours, error totals). For real SMART data use "SMART details", which runs `smartctl`
  (smartmontools, GPL). Kitbag does not ship it: install smartmontools or put `smartctl.exe`
  next to `kitbag.exe` (or in a `tools` folder beside it), and run as administrator.
- Mapped drives shows the raw output of `net use`; it does not test each share.
- **CLI commands are now grouped**: `kb doctor` became `kb net doctor`, `kb sys` became
  `kb sys info`, `kb hash` became `kb util hash`, and so on.
- Speed-test read numbers can be inflated by the OS cache.
- Not included yet: locked-file finder, secure free-space wipe, SMART attribute table.
- The GUI uses OpenGL (`glow`). On machines with no GPU/OpenGL (some VMs, RDP sessions) it
  may fail to start. Fallback: eframe's `wgpu` backend.
- Unsigned, network-scanning binaries are sometimes flagged by antivirus. Code signing helps.

## Handy

- `KITBAG_PAGE=diskspace kitbag` opens straight to a tool (names = page names in
  `crates/gui/src/pages.rs`, case-insensitive). Add `KITBAG_AUTORUN=1` to also start its scan.

## Layout

```
crates/core   all tool logic + tests (no UI code)
crates/cli    `kb` terminal app
crates/gui    `kitbag` desktop app (pages.rs = navigation, theme.rs = Ash colors, ui_*.rs = pages)
```

Adding a tool: write a function in `core` (with a test), add a `Page` variant in `pages.rs`,
a `ui_*` function, and a CLI subcommand.

## License

Kitbag is free software, released under the GNU General Public License v3.0 or later (see [LICENSE](LICENSE)). You may use, modify and redistribute it, provided derivative works are released under the same license.
