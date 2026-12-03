# Kitbag for IT departments

This page is for the people who deploy and manage Kitbag. Nothing here is needed to use it at home.

## Installing

| How | Command |
|---|---|
| Portable | Unzip anywhere and run `kitbag.exe`. Data (settings, reports, crash reports, audit log) is kept beside the program, or in the user profile if that folder is read-only. |
| MSI, silent | `msiexec /i kitbag-<version>-x64.msi /qn` (per machine, adds a Start menu shortcut and puts `kb` on PATH) |
| MSI without PATH | `msiexec /i kitbag-<version>-x64.msi /qn ADDPATH=0` |
| Uninstall | `msiexec /x kitbag-<version>-x64.msi /qn` |

The MSI has a fixed upgrade code, so a newer MSI upgrades in place (Intune, SCCM and GPO software install all work). An installed copy keeps its data in `%LOCALAPPDATA%\Kitbag` (per user) and, for the audit log, `%ProgramData%\Kitbag\audit` when writable.

Every release lists `SHA256SUMS.txt`. Binaries are signed when the project has a signing certificate configured; see *Signing* below.

## Managing it with policy

Copy `policy\kitbag.admx` to `C:\Windows\PolicyDefinitions` and `policy\en-US\kitbag.adml` to `C:\Windows\PolicyDefinitions\en-US` (or your central store). The settings appear under **Kitbag**, for both computer and user configuration. Computer policy wins over user policy.

For machines without Group Policy, or portable use, put the same names in a `kitbag-policy.json` next to the program (or `%ProgramData%\Kitbag\policy.json`):

```json
{ "ReadOnlyMode": true, "ProxyUrl": "http://proxy.contoso.com:8080", "AuditPath": "\\\\fileserver\\kitbag-audit" }
```

| Value | Type | What it does |
|---|---|---|
| `ReadOnlyMode` | yes/no | Blocks the one-click fixes and the cleanup assistant, in the window **and** on the command line. Blocked attempts are written to the audit log. |
| `DisableUpdateCheck` | yes/no | Removes the update check. |
| `UpdateUrl` | text | Read update information from this https address (an internal copy of `latest.json`) instead of GitHub. |
| `ProxyUrl` | text | Web proxy for the public IP lookup and the update check. |
| `DisableNetworkLookups` | yes/no | Kitbag contacts no internet service at all. |
| `AuditPath` | text | Folder for the audit log, for example a share. |
| `BaselinePath` | text | Compliance baseline file to use instead of the built-in one. |

Settings controlled by policy are shown as "Set by your organisation" and cannot be changed in the window. **Reports > Diagnostics & support** lists every active policy value and where it came from.

## Collecting results from many PCs

```
kb compliance --out \\fileserver\kitbag-results
```

writes `<computer>-<date>.json` for each run. The JSON holds every measured value and every rule result, so one script can build a fleet table. Run it from a logon script, a scheduled task or Intune remediation.

**Exit codes:** `0` nothing failed and nothing was unknown, `1` at least one rule failed, `2` nothing failed but something could not be checked.

Other scriptable commands (add `--json` for machine-readable output): `kb health`, `kb sys security`, `kb sys accounts`, `kb sys tasks`, `kb net hosts`, `kb selfcheck`, `kb audit show`, `kb audit verify`.

## Compliance baselines

`kb compliance` judges the PC against a list of rules. Start from `baseline/kitbag-standard.json` in the source (also built in), copy it, and edit. Check your file with `kb compliance --baseline mine.json --validate`.

```json
{ "schema": 1, "name": "Contoso laptops", "rules": [
  { "id": "disk-encrypted", "title": "System drive is encrypted", "fact": "bitlocker_system_drive", "op": "is_true", "severity": "high" },
  { "id": "few-admins", "title": "At most 2 local administrators", "fact": "local_admins", "op": "max_len", "value": 2 }
] }
```

* **Operators:** `is_true`, `is_false`, `eq`, `ne`, `ge`, `le`, `max_len`, `min_len`, `not_contains` (the last three work on lists such as the local administrators).
* **Facts** are listed in `kb compliance --json` under `facts`. Unknown fact names, operators or missing values are reported by `--validate`.
* **Four results:** *pass*, *fail*, *unknown* (could not be measured, with the reason: usually missing administrator rights) and *not applicable*. An unreadable value is never reported as a failure.
* The default rules are a sensible starting point, not a copy of any published benchmark, and Kitbag makes no claim of compliance with CIS or any other standard.
* Checks avoid translated command output (they use SIDs, WMI/CIM, the registry and event IDs), so they work on any Windows display language.

## Audit log

Every change made with Kitbag (a one-click fix, a cleanup, a blocked attempt, an update check, a compliance run) is appended to `audit.jsonl` with the real user name, whether the program was elevated, and the result. Each line contains the SHA-256 of the previous line.

* `kb audit show` lists entries, `kb audit verify` checks the chain.
* Editing or deleting an earlier entry is detected. **It is tamper-evident, not tamper-proof:** someone who can write the file can rewrite all of it, and removing only the newest entries cannot be noticed from the file alone. Point `AuditPath` at a share with restricted rights, or collect the file centrally, if that matters to you.

## Network, proxies and TLS inspection

Only two features use the internet, each only when asked: the public IP lookup (ipinfo.io) and the update check. Both:

* trust the **Windows certificate store**, so a firewall that re-signs HTTPS with a company root certificate works;
* use the proxy from policy, then Kitbag settings, then `HTTPS_PROXY`/`HTTP_PROXY`, then the Windows (Internet Options) proxy, and honour `NO_PROXY` / the Windows bypass list;
* retry once through Windows PowerShell, which signs in to the proxy with the user's credentials (this covers NTLM/Kerberos and PAC/WPAD setups that Kitbag cannot evaluate itself);
* never show or log a password in a proxy address.

## Updates

Checking is off by default. A person can click **Check for updates**, or tick *Check when Kitbag starts* (at most once a day). Kitbag reads one small file, `latest.json` (version, sizes, SHA-256, notes, release page). If a newer version exists, the update card offers **Update now**, **Open release page** and **Remind me later**, and the status bar shows *Update available*.

**Update now** never installs anything that is not signed. Every release zip and MSI has a `.minisig` signature (minisign, Ed25519) made with the release key, whose public half is built into Kitbag. The signature's trusted comment names the version and the file (`kitbag version=X asset=NAME`); Kitbag checks both, checks that the version is newer than the running one, and checks the size and SHA-256. A wrong key, a tampered or truncated download, a signature for another file, a signature for an older release, or a missing signature all stop the update with an explanation. There is no fallback to an unsigned install. Downloads use HTTPS from `github.com/aljaz-h/kitbag/releases` only; the feed cannot point anywhere else. Nothing needs a token.

**Portable copies** (USB stick, network share, any folder): the new files are unpacked beside the program, then swapped in with renames, with the old files kept for rollback. The new version confirms it started; if it does not start within three minutes (time for antivirus scanning) the old files are put back. Files you must keep are never touched: `kitbag-settings.json`, `kitbag-reports`, `kitbag-audit`, `fixes\`, anything starting `kitbag-` that is not a program, the `kitbag.installed` marker, and **any policy file that already exists** (new sample policy files are added only when missing). If you renamed `kitbag.exe` or `kb.exe`, your name is kept. If the folder is read-only Kitbag says so and offers to restart as administrator (it never elevates silently). If another Kitbag window, `kb.exe`, or a program in `tools\` is running from the folder, the update stops and names it.

**MSI installs** (`Program Files`): Kitbag downloads and verifies the MSI, then asks Windows for administrator rights (the normal UAC prompt) and closes itself. The elevated step re-verifies the signature on the exact bytes it installs, from a copy that only administrators can write, so the file cannot be swapped between the check and the install. Then it runs `msiexec` (upgrade in place; user data in the profile is untouched).

**Control.** Setting `DisableUpdateCheck` (or turning off network lookups) disables checking **and** installing, in the app and in `kb update --install`. To run your own update source, publish your own `latest.json` and signed files and set `UpdateUrl` (the public key must still match; Kitbag only installs files signed with the key built into that version). Proxies that need NTLM/Kerberos sign-in are not supported for the download.

**If an update is interrupted** (power loss, killed process): see [docs/RECOVERY.md](RECOVERY.md). Normally nothing needs doing: the next start of Kitbag puts the old version back and says so.

## Troubleshooting tools and the per-PC history

`kb diag` lists the troubleshooting tools; `kb diag <id>` runs one and exits with 0 (clean), 1 (problems), 2 (things to check) or 3 (could not run). Every tool reads Windows data by event ID and property rather than by translated text, has a timeout, and reports "could not check" with a reason when Windows gives nothing.

Tools that contact the internet run only when clicked or named on the command line, honour the proxy, and are blocked by `DisableNetworkLookups`: the connection test (1.1.1.1, 8.8.8.8, example.com, msftconnecttest.com) and the speed test (a 25 MB download from speed.cloudflare.com; set the environment variable `KITBAG_SPEED_URL` to an internal http(s) file to measure your own network instead). `KITBAG_STRESS_SECS` (5-300, default 20) and `KITBAG_STRESS_MB` set the length and memory size of the stress test, which stops itself at 95 °C.

Kitbag keeps, per PC, notes, drive and battery readings and before/after snapshots in `kitbag-reports\machines\<computer name>-<id>` beside the program (or in the user profile when installed). Nothing is sent anywhere. Snapshots and notes only write to that folder, not to the PC, so read-only mode does not block them; both are logged.

## Settings file

Per-user choices (text size, high contrast, reduce motion, start page, pinned and recent tools, proxy, update-check switch) live in `kitbag-settings.json` beside the program, or in `%APPDATA%\Kitbag` when installed or when the folder is read-only. Organisation policy always wins over it. Deleting the file restores defaults.

## Approved scripts

Put a `fixes.json` and the scripts in a folder named `fixes` next to `kitbag.exe`/`kb.exe` (or in `%ProgramData%\Kitbag\fixes` for installed copies) to add your own PowerShell fixes to **Fix it**:

```json
{ "schema": 1, "fixes": [
  { "id": "clear-teams", "name": "Clear Teams cache", "description": "Closes Teams and deletes its cache.",
    "file": "clear-teams.ps1", "sha256": "<output of: kb fix hash clear-teams.ps1>", "admin": false } ] }
```

`file` must be a plain `.ps1` name in the same `fixes` folder (no folders; links are refused). A script runs only if its SHA-256 matches the list, in the window (`Fix it`) or with `kb fix script <id>`; every run is audited, and read-only mode blocks it. **The hash catches accidental edits and corrupted copies. It is not code signing:** anyone who can edit `fixes.json` can approve any script, so keep that folder write-protected for ordinary users.

## When a page is empty: the self-check

**Reports > Diagnostics & support > Self-check** (or `kb selfcheck`) explains the usual causes: not running as administrator (with a *Restart as administrator* button), PowerShell blocked or in Constrained Language Mode (AppLocker / Device Guard), WMI not answering, folders not writable, proxy and policy in effect. Tools that give fuller answers as administrator say so at the top of the page.

If PowerShell is in Constrained Language Mode, most Windows tools cannot run. Allow `kitbag.exe` and `kb.exe` in your AppLocker/WDAC policy, or rely on the built-in tools that do not need PowerShell (ping, DNS, ports, disk, processes).

## Signing

**Update signing key (minisign).** In-app updating needs a release signing key. How to create it and add it to the repository is in [docs/RECOVERY.md](RECOVERY.md#release-signing-key-one-time-setup-for-the-maintainer). The Authenticode certificate below is separate (it affects SmartScreen, not in-app updates).


Release builds sign `kitbag.exe`, `kb.exe` and the MSI when the repository has the secrets `SIGN_PFX_BASE64` (a base64-encoded PFX) and `SIGN_PFX_PASSWORD`. Since 2023, public certificate authorities issue code-signing certificates on hardware keys, so a PFX in a secret mostly suits an internal CA. For public releases use [Azure Trusted Signing](https://learn.microsoft.com/azure/trusted-signing/) or [SignPath](https://signpath.org/) (free for open source) and replace the signing step in `.github/workflows/build.yml`. Until a certificate is configured the files are unsigned and Windows SmartScreen will warn on first run.

## Supply chain

Releases include `THIRD-PARTY-LICENSES.html` (all dependency licences), a CycloneDX SBOM, and run `cargo audit` on every change and weekly. See also `SECURITY.md`.
