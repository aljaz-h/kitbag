## Kitbag 0.4.0 - ready for IT departments

### What's new
- **Compliance check** (Security) and `kb compliance`: 23 facts (BitLocker, TPM, firewall, local admins, certificate expiry, RDP, SMBv1, shares, domain/Entra join and more) judged against a JSON baseline, with pass / fail / unknown results and exit codes for scripts.
- **MSI installer** with silent install (`msiexec /i ... /qn`), optional PATH entry and clean uninstall. Installed copies keep their data in the user profile, never in Program Files.
- **Group Policy templates** (ADMX/ADML): read-only mode, update settings, proxy, audit and baseline paths. See `docs/IT-ADMIN.md`.
- **Read-only mode** that blocks cleanup and fixes in the app and the CLI, plus a **tamper-evident audit log** (`kb audit show`, `kb audit verify`).
- **Update check** (opt-in, never downloads or installs): `kb update`, or a daily check at start-up if you turn it on.
- **Proxy support**: policy, setting, environment variables or the Windows proxy; Windows certificate store trusted for inspecting proxies.
- **Self-check** (Support page, `kb selfcheck`): admin rights, PowerShell mode, writable folders, audit integrity, policy and proxy. Offers a restart as administrator.
- **Crash handling**: crash reports with the user name redacted, and a notice after an unclean exit.
- **Temperatures page** and `kb sys temps`: CPU, GPU, drives and board where Windows or tools expose them.
- **App icon and version info**, third-party licence list, SBOM (CycloneDX), SHA-256 checksums, a security policy and a weekly `cargo audit`.

### How to use it
Install the MSI, or unzip and run `kitbag-<version>.exe` (desktop) or `kb-<version>.exe` (terminal). For complete results right-click and choose **Run as administrator**. The files are not code-signed yet, so Windows SmartScreen may warn: choose **More info**, then **Run anyway**.

### Good to know
- Almost everything is read-only. Cleanup and fixes ask first, and read-only mode blocks them.
- Kitbag only contacts the internet for "Public IP & ISP" and the update check, and only when you ask or turn it on.
- Domain-joined and Entra machines, non-administrator use and real temperature sensors have not been tested on real hardware yet. Please report anything that looks wrong.
- The update check reports "not published yet" on 0.3.0 and earlier; it works from this release on.

Licensed under GPL-3.0-or-later.
