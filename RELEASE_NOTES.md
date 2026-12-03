## Next release - in-app updates (rename this heading when releasing)

### What's new
- **Update now**: the update card downloads the new version, verifies its signature, size and SHA-256, and installs it. Portable copies (USB stick, share) swap files in place and keep your settings, reports, `fixes\`, and any existing policy file. MSI installs download and verify the MSI, then run it after the Windows administrator prompt. A status-bar *Update available* indicator is shown too. `kb update --install` does the same from the terminal; `kb update --recover` undoes an interrupted update.
- **Safe by design**: only files signed with the Kitbag release key are installed (no unsigned fallback); the signature names the version and file so an old signed build cannot be passed off as a new one; an interrupted update is rolled back at the next start; running programs or locked files stop the update with a clear message; organisation policy that disables update checks also disables installing.
- **Stable file names**: the zip now contains `kitbag.exe` and `kb.exe` (no version in the name). A copy you renamed keeps its name when updated.
- **New look**: a darker, higher-contrast theme with the Inter and JetBrains Mono fonts (embedded, SIL Open Font License), 44-point buttons and rows, status badges that always carry a word (OK, Check, Fix, Missing, Not checked), and page content centred up to a comfortable width with a 3/2/1-column grid. Home now leads with this PC's details, the worst problem with its fix button, other things to check, passing areas and live usage beside the processor graph. The health check orders areas Fix, Check, OK; services, processes (grouped by program) and start-up programs (missing first) use expandable rows. Right-click a table row to copy it. Saving or copying shows a short confirmation.

### Important: install this release by hand once
Releases up to 0.5.2 are **not signed**, so they cannot update themselves. Download this release and replace your copy (or run the MSI) once. From then on **Update now** works. Recovery steps are in `docs/RECOVERY.md`.

## Kitbag 0.5.2 - readability

### What's new
- **Sidebar tidied up**: categories and tools use the same text size, tools are indented under their category, and category names are title case instead of small gray capitals.
- **Easier to read**: small labels are larger, and gray text (hints, disabled items, secondary text) is lighter. All text follows one size scale and grows with the Windows display scale and the Text size setting.
- The sidebar narrows in small windows so content is not squeezed at large text sizes.

## Kitbag 0.5.1 - logo, settings, accessibility, smartctl

### What's new
- **smartctl is now included** (smartmontools 7.5, GPL-2.0-or-later, unmodified) in the zip and MSI under `tools\`, with its licence text and a source link, so drive health (SMART) works out of the box. Run as administrator.
- **Settings page** (gear icon): text size, high contrast, reduce motion, start page, data locations. **About page** (info icon): version, licence, credits.
- **Logo and icons** for the app, installer and repository.
- **Accessibility**: keyboard use throughout, visible focus, named buttons, text boxes and drop-downs. The accessibility tree was checked on Linux (AT-SPI); it has **not** been tried with Narrator or NVDA.

## Kitbag 0.5.0 - troubleshooting

### What's new
- **Troubleshooting tools** (`kb diag` lists them, `kb diag <id>` runs one; exit code 0 clean, 1 problems, 2 things to check, 3 could not run): *Why is this PC slow?*, crashes and blue screens (stop codes explained), reliability history, Windows Update troubleshooter, driver check, step-by-step connection test, internet speed test, Wi-Fi signal monitor, printer connection test, drive and battery trends, software problems, running-program signature check, stress test with temperature, memory-diagnostic results. Where Windows gives no data they say "could not check" and why.
- **Before/after snapshots** (`kb snapshot take|list|diff`): save the state of a PC, change something, save again, see exactly what changed.
- **Customer summary** (`kb summary`): what was checked, found and done (from the audit log, this PC only) and your notes, in plain language.
- **Notes per PC** (`kb notes`), kept on the stick with that PC's history.
- **Offline help** (`kb guide`): 16 step-by-step guides (slow PC, blue screen, no internet, printer, Outlook/Teams and more) linked to the tools that help. Findings link straight to the matching guide.
- **Toolbox**: finds Process Explorer, Autoruns, TCPView, Process Monitor, RAMMap, smartctl and LibreHardwareMonitor if you copy them next to Kitbag, and starts them. Kitbag does not ship other vendors' tools.
- **Approved scripts** (`kb fix hash|scripts|script`): your own PowerShell fixes listed in `fixes\fixes.json` run only if their SHA-256 matches, are audited and are blocked by read-only mode. The hash catches edits and corruption; it is not code signing. See `docs/IT-ADMIN.md`.
- **More fixes**: reset Windows Update components, restart network adapters, resync the clock, restart audio, clear the icon cache, update Defender signatures. **More cleanup**: every Chrome/Edge profile and Firefox, Teams cache, Outlook attachment temp folder.
- 14 new pages in the app, and the deeper checks appear under the devices, connection, printers, Wi-Fi, drive and battery pages.

### How to use it
Install the MSI, or unzip and run `kitbag-<version>.exe` (desktop) or `kb-<version>.exe` (terminal). For complete results right-click and choose **Run as administrator**. The files are not code-signed yet, so Windows SmartScreen may warn: choose **More info**, then **Run anyway**.

### Good to know
- **The new pages in the desktop app have not been looked at on a screen yet.** The Windows test machine has no graphics acceleration, so the window cannot open there; the code compiles and the checks behind every page run, but how the new pages look and behave is untested. Please report anything odd.
- The tools were run on a GitHub Windows virtual machine, which has no battery, Wi-Fi, printers, temperature sensors or real faults, and no non-administrator run. They have not been tried on real broken PCs.
- **The new fixes (including the Windows Update reset, which renames two system folders) and the new cleanup targets have never been run.** They ask before running, and read-only mode blocks them.
- Kitbag contacts the internet only when you click: Public IP & ISP (ipinfo.io), the **connection test** (1.1.1.1, 8.8.8.8, example.com, msftconnecttest.com), the **speed test** (a 25 MB download from speed.cloudflare.com, or `KITBAG_SPEED_URL`), and the update check. All can be switched off with `DisableNetworkLookups`.
- Snapshots and notes are written to the stick (or the user profile when installed) and are not blocked by read-only mode, because they do not change the PC.
- Domain-joined and Entra machines are untested, as before.

Licensed under GPL-3.0-or-later.
