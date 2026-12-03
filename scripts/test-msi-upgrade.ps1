# Installer upgrade tests on Windows:
#  A. an older MSI is upgraded in place by a newer one (one Kitbag entry, new version, data kept);
#  B. the elevated helper verifies a signed MSI, installs it from an administrator-only copy and
#     refuses a tampered or wrongly signed one.
# Usage: ./scripts/test-msi-upgrade.ps1 -Kb <update-test kb.exe> -Signer <kitbag-sign.exe> -Version <current x.y.z> [-Tools <dir>]
param([Parameter(Mandatory)][string]$Kb, [Parameter(Mandatory)][string]$Signer, [Parameter(Mandatory)][string]$Version, [string]$Tools = '')
$ErrorActionPreference = 'Stop'
$Kb = (Resolve-Path $Kb).Path; $Signer = (Resolve-Path $Signer).Path
function Need($ok, $what) { if (-not $ok) { throw "FAILED: $what" } else { Write-Host "ok: $what" } }
$env:PATH += ";$env:USERPROFILE\.dotnet\tools"
$tmp = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$root = Join-Path $tmp 'msitest'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $root | Out-Null
$dir = "$env:ProgramFiles\Kitbag"

function Build-Msi([string]$ver) {
  $out = "$root\kitbag-$ver-x64.msi"
  $t = if ($Tools) { @('-d', "Tools=$Tools") } else { @() }
  wix build installer/kitbag.wxs -arch x64 -d Version=$ver -d Bin=target/release -d Root=. @t -o $out
  if ($LASTEXITCODE -ne 0) { throw "wix build failed for $ver" }
  return $out
}
function Msi([string]$args_, [string]$log) {
  $p = Start-Process msiexec -ArgumentList "$args_ /qn /l*v `"$root\$log`"" -Wait -PassThru
  if ($p.ExitCode -notin 0, 3010) { Get-Content "$root\$log" -Tail 60; throw "msiexec $args_ failed with $($p.ExitCode)" }
}
function Entries() {
  @(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -eq 'Kitbag' })
}

$old = Build-Msi '0.0.1'
$cur = Build-Msi $Version
$new = Build-Msi '99.0.0'

# ---- A. plain upgrade -----------------------------------------------------------------
Msi "/i `"$old`"" 'a-old.log'
Need ((Entries).Count -eq 1 -and (Entries)[0].DisplayVersion -eq '0.0.1') 'the old version is installed'
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\Kitbag" | Out-Null
Set-Content "$env:LOCALAPPDATA\Kitbag\upgrade-marker.txt" 'MY DATA'
Msi "/i `"$cur`"" 'a-upgrade.log'
Need ((Entries).Count -eq 1) 'after the upgrade there is still exactly one Kitbag entry'
Need ((Entries)[0].DisplayVersion -eq $Version) "the upgrade installed $Version"
Need ((Test-Path "$dir\kb.exe") -and (Test-Path "$dir\kitbag.exe") -and (Test-Path "$dir\kitbag.installed")) 'program files and the installed marker are present'
Need ((Get-Content "$env:LOCALAPPDATA\Kitbag\upgrade-marker.txt") -eq 'MY DATA') 'user data survives the upgrade'
$p = Start-Process msiexec -ArgumentList "/i `"$old`" /qn /l*v `"$root-downgrade.log`"" -Wait -PassThru
Need ($p.ExitCode -ne 0) 'msiexec refuses to install an older version over a newer one'
Need ((Entries)[0].DisplayVersion -eq $Version) 'a downgrade changed nothing'

# ---- B. the elevated helper --------------------------------------------------------------
$env:KITBAG_UPDATE_TEST_KEY = ''
& $Signer test-keys "$root\good.pub" "$root\good.key"; & $Signer test-keys "$root\evil.pub" "$root\evil.key"
$env:KITBAG_UPDATE_TEST_KEY = Get-Content "$root\good.pub" -Raw
$env:KITBAG_NO_DIALOG = '1'
$helperDir = "$root\helper"; New-Item -ItemType Directory -Force $helperDir | Out-Null
Copy-Item $Kb "$helperDir\kb.exe"
$asset = 'kitbag-99.0.0-x64.msi'
function Run-Helper([string]$msi, [string]$sig) {
  $o = & "$helperDir\kb.exe" --install-update $msi $sig 99.0.0 999999 2>&1 | Out-String
  return @{ Code = $LASTEXITCODE; Out = $o }
}
$stage = "$root\handoff"; New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $new "$stage\$asset"

# wrong key
$env:MINISIGN_KEY_FILE = "$root\evil.key"; & $Signer sign "$stage\$asset" 99.0.0 $asset | Out-Null
$r = Run-Helper "$stage\$asset" "$stage\$asset.minisig"
Write-Host $r.Out
Need ($r.Code -ne 0 -and $r.Out -match 'signature') 'the helper refuses an installer signed by another key'
Need ((Entries)[0].DisplayVersion -eq $Version) 'nothing was installed'

# signed for a different file name
$env:MINISIGN_KEY_FILE = "$root\good.key"; & $Signer sign "$stage\$asset" 99.0.0 'kitbag-99.0.0-windows-x64.zip' | Out-Null
$r = Run-Helper "$stage\$asset" "$stage\$asset.minisig"
Need ($r.Code -ne 0) 'the helper refuses a signature that names another asset'
Need ((Entries)[0].DisplayVersion -eq $Version) 'still nothing installed'

# tampered after signing
& $Signer sign "$stage\$asset" 99.0.0 $asset | Out-Null
$bytes = [IO.File]::ReadAllBytes("$stage\$asset"); $bytes[[int]($bytes.Length / 2)] = $bytes[[int]($bytes.Length / 2)] -bxor 0xff
$tampered = "$stage\tampered.msi"; [IO.File]::WriteAllBytes($tampered, $bytes)
Copy-Item "$stage\$asset.minisig" "$tampered.minisig"
$r = Run-Helper $tampered "$tampered.minisig"
Need ($r.Code -ne 0) 'the helper refuses a tampered installer'
Need ((Entries)[0].DisplayVersion -eq $Version) 'still nothing installed after tamper test'

# the real thing
Copy-Item $new "$stage\$asset" -Force
& $Signer sign "$stage\$asset" 99.0.0 $asset | Out-Null
$r = Run-Helper "$stage\$asset" "$stage\$asset.minisig"
Write-Host $r.Out
Need ($r.Code -eq 0) 'the helper installs a correctly signed installer'
Need ((Entries).Count -eq 1 -and (Entries)[0].DisplayVersion -eq '99.0.0') 'the installed copy was upgraded to 99.0.0'
Need (-not (Get-ChildItem "$env:ProgramData\Kitbag" -Directory -Filter 'update-*' -ErrorAction SilentlyContinue)) 'the administrator-only copy was removed afterwards'

# ---- clean up -------------------------------------------------------------------------
Msi "/x `"$new`"" 'b-uninstall.log'
Need ((Entries).Count -eq 0) 'uninstalled'
Remove-Item "$env:LOCALAPPDATA\Kitbag\upgrade-marker.txt" -ErrorAction SilentlyContinue
Write-Host 'ALL INSTALLER UPGRADE TESTS PASSED'
