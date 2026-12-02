## Kitbag 0.1.0 - first release

A portable IT troubleshooting toolkit for Windows. Two single-file programs, nothing to install:

- **`kitbag.exe`**: desktop app with a grouped sidebar and search
- **`kb.exe`**: terminal app, scriptable with `--json`

### How to use it
Unzip, then run `kitbag.exe`. For complete results (BitLocker, event logs, SMART, one-click fixes) right-click it and choose **Run as administrator**. Windows SmartScreen may warn about an unknown publisher because the program is not code-signed: choose **More info**, then **Run anyway**.

### What's in it
- **System:** overview, top memory and disk users, startup programs, event-log errors explained in plain language, services, hardware inventory (model and serial number), battery health, problem devices and drivers, printers, installed software and available updates
- **Network:** network doctor, traceroute, live ping graph, DNS lookup, public IP and ISP, port scanner, listening ports with the program behind each, Wi-Fi diagnostics, mapped drives
- **Disk & Storage:** volumes and drive health, SMART details, space analyzer, large and old files, duplicate finder, similar pictures, damaged or mislabeled files, cleanup assistant, empty folders, speed test, read-error scan, long paths, permissions
- **Security:** one-page security check (antivirus, firewall, BitLocker, updates, activation, Secure Boot, TPM), local accounts and administrators
- **Fix it:** flush DNS, renew IP, restart Explorer, clear print queue, reset Winsock and TCP/IP, `sfc`, `DISM` (always asks first)
- **Utilities:** file hashes, subnet calculator, password generator, ticket report
- **Share results:** save any result as text or a web page, or copy it

### Good to know
- Almost everything is read-only. Cleanup and the one-click fixes ask for confirmation first.
- Kitbag never phones home. Only "Public IP & ISP" contacts the internet (ipinfo.io), and only when you click it.
- Built and tested on a real Windows machine on every change. That machine has no battery, Wi-Fi or physical disks, so **battery, Wi-Fi and the one-click fixes have not been tried on real hardware yet**. Please report anything that looks wrong.
- "SMART details" needs `smartctl.exe` from smartmontools (not included): install it, or place it next to `kitbag.exe` or in a `tools` folder beside it.
- Wi-Fi diagnostics read Windows' English labels.

Licensed under GPL-3.0-or-later.
