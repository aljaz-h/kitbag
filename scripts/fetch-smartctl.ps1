# Downloads the official smartmontools Windows installer, checks its SHA-256 against the pinned
# value, and unpacks only smartctl.exe, drivedb.h and the licence into <out>.
# smartmontools is GPL-2.0-or-later. Kitbag runs it as a separate program (it is not linked in).
# Usage: ./scripts/fetch-smartctl.ps1 <out-folder>
# Result: exit 0 and files in <out> on success; exit 1 (nothing written) when it could not be verified.
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$ver = '7.5'
$url = "https://sourceforge.net/projects/smartmontools/files/smartmontools/$ver/smartmontools-$ver.win32-setup.exe/download"
$srcUrl = "https://sourceforge.net/projects/smartmontools/files/smartmontools/$ver/smartmontools-$ver.tar.gz/download"
$pin = (Get-Content (Join-Path $PSScriptRoot 'smartctl.sha256') -Raw).Trim().ToLower()

$tmp = Join-Path $env:RUNNER_TEMP "smartctl-$ver"
if (-not $env:RUNNER_TEMP) { $tmp = Join-Path ([IO.Path]::GetTempPath()) "smartctl-$ver" }
Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $tmp | Out-Null
$exe = Join-Path $tmp 'setup.exe'
curl.exe -L --fail --retry 4 --retry-delay 5 -sS -o $exe $url
if ($LASTEXITCODE -ne 0) { Write-Host "::warning::could not download smartmontools"; exit 1 }
$got = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
Write-Host "smartmontools-$ver.win32-setup.exe sha256 = $got ($((Get-Item $exe).Length) bytes)"
if ($pin -notmatch '^[0-9a-f]{64}$') { Write-Host "::warning::no pinned hash yet, smartctl not bundled. Pin: $got"; exit 1 }
if ($got -ne $pin) { Write-Host "::error::smartmontools installer hash differs from the pinned value, not bundling"; exit 1 }

$x = Join-Path $tmp 'x'
7z x $exe "-o$x" -y | Out-Null
$ctl = Get-ChildItem $x -Recurse -Filter smartctl.exe | Select-Object -First 1
if (-not $ctl) { Write-Host "::error::smartctl.exe not found in the installer"; exit 1 }
New-Item -ItemType Directory -Force $Out | Out-Null
Copy-Item $ctl.FullName $Out
$db = Get-ChildItem $x -Recurse -Filter drivedb.h | Select-Object -First 1
if ($db) { Copy-Item $db.FullName $Out }
$lic = Get-ChildItem $x -Recurse -Include 'COPYING*', 'COPYING.txt' | Select-Object -First 1
if (-not $lic) { Write-Host "::error::GPL licence text not found in the installer"; exit 1 }
Copy-Item $lic.FullName (Join-Path $Out 'smartmontools-COPYING.txt')
@"
smartctl.exe (smartmontools $ver) is included with Kitbag, unmodified, as a separate program.
smartmontools is free software under the GNU General Public License, version 2 or later
(see smartmontools-COPYING.txt). Home page: https://www.smartmontools.org/

Source code for exactly this version:
  $($srcUrl -replace '/download$','')
If that link ever stops working, write to https://github.com/aljaz-h/kitbag/issues and the
source will be provided for at least three years after the release you received.

Kitbag runs smartctl as a separate command; it is not linked into Kitbag.
"@ | Set-Content (Join-Path $Out 'SMARTMONTOOLS-README.txt') -Encoding utf8
& (Join-Path $Out 'smartctl.exe') --version | Select-Object -First 2
Write-Host "smartctl bundled into $Out"
