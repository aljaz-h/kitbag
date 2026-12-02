## Kitbag 0.3.0 - health at a glance, faster navigation, new tools

### What's new
- **Home health summary:** on start-up Kitbag checks storage, memory, security, updates, start-up programs, services and recent errors, and shows traffic lights with a "needs attention" list. Click any light to open the matching tool.
- **Full health check** (Reports) and `kb health`: the same check with details, ready to save or copy.
- **Local network scan** and `kb net lan`: every device on your network with name, maker and MAC address; the router and this PC are marked.
- **Scheduled tasks** and `kb sys tasks`: what runs on a schedule, failing tasks, and tasks whose command looks odd.
- **Hosts file viewer** and `kb net hosts`: read-only, flags redirects of well-known sites and security products.
- **Sortable, filterable tables** for services, start-up programs, listening ports, processes, disk activity and software.
- **Ctrl+K quick launcher**, **favourites** (star any tool to pin it) and a **recent tools** list.
- **Icon cards** for hardware inventory, system overview, battery, public IP and Wi-Fi, a redesigned ping graph, live processor and memory graphs, and helpful empty states instead of blank pages.
- Bigger sidebar text, and the zip and `.exe` files now carry the version in their names.

### How to use it
Unzip, then run `kitbag-<version>.exe` (desktop app) or `kb-<version>.exe` (terminal app). For complete results (BitLocker, event logs, SMART, one-click fixes) right-click it and choose **Run as administrator**. Windows SmartScreen may warn about an unknown publisher because the program is not code-signed: choose **More info**, then **Run anyway**.

### Good to know
- Almost everything is read-only. Cleanup and the one-click fixes ask for confirmation first.
- Kitbag never phones home. Only "Public IP & ISP" contacts the internet (ipinfo.io), and only when you click it.
- Battery, Wi-Fi, the one-click fixes and the local network scan have not been tried on real hardware yet. Please report anything that looks wrong.
- "SMART details" needs `smartctl.exe` from smartmontools (not included): install it, or place it next to the Kitbag `.exe` or in a `tools` folder beside it.

See the 0.1.0 release for the full list of tools. Licensed under GPL-3.0-or-later.
