## Kitbag 0.2.0 - a fresh look for the graphs

### What's new
- **Redesigned ping graph:** stat tiles (average, best, worst, jitter, loss), a gradient chart with a fixed 3-minute window, a dashed average line, soft red bands for lost packets and a hover read-out.
- **Live load in System overview:** processor and memory graphs that update every second, with tiles for current, average and peak load. It only samples while you are on that page.
- **One chart style everywhere:** drive and memory bars on Home and Volumes, the battery health bar and the speed test (write and read tiles with comparison bars) now share the same look.

### How to use it
Unzip, then run `kitbag-<version>.exe` (desktop app) or `kb-<version>.exe` (terminal app). For complete results (BitLocker, event logs, SMART, one-click fixes) right-click it and choose **Run as administrator**. Windows SmartScreen may warn about an unknown publisher because the program is not code-signed: choose **More info**, then **Run anyway**.

### Good to know
- Almost everything is read-only. Cleanup and the one-click fixes ask for confirmation first.
- Kitbag never phones home. Only "Public IP & ISP" contacts the internet (ipinfo.io), and only when you click it.
- Battery, Wi-Fi and the one-click fixes have not been tried on real hardware yet. Please report anything that looks wrong.
- "SMART details" needs `smartctl.exe` from smartmontools (not included): install it, or place it next to the Kitbag `.exe` or in a `tools` folder beside it.

See the 0.1.0 release for the full list of tools. Licensed under GPL-3.0-or-later.
