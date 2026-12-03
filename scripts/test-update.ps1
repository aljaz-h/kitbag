# End-to-end update tests on Windows, against a local test server. Nothing here touches the real
# releases. Needs the `update-test` build of kb.exe and the signing helper (kitbag-sign.exe).
# Usage: ./scripts/test-update.ps1 -Kb <update-test kb.exe> -Signer <kitbag-sign.exe>
param([Parameter(Mandatory)][string]$Kb, [Parameter(Mandatory)][string]$Signer)
$ErrorActionPreference = 'Stop'
$Kb = (Resolve-Path $Kb).Path; $Signer = (Resolve-Path $Signer).Path
function Need($ok, $what) { if (-not $ok) { throw "FAILED: $what" } else { Write-Host "ok: $what" } }
$tmp = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$root = Join-Path $tmp 'updtest'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$root\serve" | Out-Null

# --- keys: the real one is never used here -----------------------------------------------
& $Signer test-keys "$root\good.pub" "$root\good.key"
& $Signer test-keys "$root\evil.pub" "$root\evil.key"
$env:KITBAG_UPDATE_TEST_KEY = Get-Content "$root\good.pub" -Raw
$env:KITBAG_UPDATE_TEST_BASE = 'http://127.0.0.1:8099'
$env:KITBAG_NO_DIALOG = '1'

# --- a "newer release": version 99.0.0 with recognisable files -------------------------------
$ver = '99.0.0'
$asset = "kitbag-$ver-windows-x64.zip"
function New-Release([string]$keyFile, [string]$signVersion, [string]$signAsset, [switch]$NoSig, [switch]$Corrupt) {
  $st = Join-Path $root 'stage'
  Remove-Item $st -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force "$st\tools", "$st\policy" | Out-Null
  # Real, runnable executables that differ from the old ones (extra bytes after the program).
  foreach ($n in 'kitbag.exe', 'kb.exe') { Copy-Item $Kb "$st\$n"; [IO.File]::AppendAllText("$st\$n", "NEW-$n") }
  Set-Content "$st\README.md" 'new readme'
  Set-Content "$st\tools\extra.txt" 'new tool file'
  Set-Content "$st\policy\kitbag-policy.json" 'SAMPLE POLICY'
  Set-Content "$st\policy\new-sample.json" 'SAMPLE 2'
  $zip = "$root\serve\$asset"
  Remove-Item $zip, "$zip.minisig" -ErrorAction SilentlyContinue
  Compress-Archive -Path "$st\*" -DestinationPath $zip -Force
  $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
  $size = (Get-Item $zip).Length
  if (-not $NoSig) {
    $env:MINISIGN_KEY_FILE = $keyFile
    & $Signer sign $zip $signVersion $signAsset | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'signing failed' }
  }
  if ($Corrupt) {
    $bytes = [IO.File]::ReadAllBytes($zip); $bytes[[int]($bytes.Length / 2)] = $bytes[[int]($bytes.Length / 2)] -bxor 0xff
    [IO.File]::WriteAllBytes($zip, $bytes)  # same size, one byte changed after the feed was computed
  }
  [ordered]@{ version = $ver; page = 'https://github.com/aljaz-h/kitbag/releases/tag/v99.0.0'; sha256 = $hash; size = $size; msi_sha256 = ''; msi_size = 0; notes = 'test release'; published = '2026-12-10' } |
    ConvertTo-Json | Set-Content "$root\serve\latest.json" -Encoding utf8
}

# --- local server ----------------------------------------------------------------------
$srv = Start-Process python -ArgumentList '-m', 'http.server', '8099', '--bind', '127.0.0.1', '--directory', "$root\serve" -PassThru -WindowStyle Hidden
for ($i = 0; $i -lt 30; $i++) { try { Invoke-WebRequest 'http://127.0.0.1:8099/' -UseBasicParsing | Out-Null; break } catch { Start-Sleep 1 } }

# --- helpers: an "installed old copy" and a fingerprint of everything in it ----------------------
function New-App([string]$name) {
  $a = Join-Path $root $name
  Remove-Item $a -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $a, "$a\tools", "$a\policy", "$a\kitbag-reports\machines\PC\snapshots", "$a\fixes" | Out-Null
  Copy-Item $Kb "$a\kb.exe"; Copy-Item $Kb "$a\kitbag.exe"
  Set-Content "$a\README.md" 'old readme'
  Set-Content "$a\tools\old-tool.txt" 'old tool'
  Set-Content "$a\policy\kitbag-policy.json" 'ADMIN EDITED'
  Set-Content "$a\kitbag-settings.json" 'MY SETTINGS'
  Set-Content "$a\kitbag-reports\machines\PC\notes.txt" 'MY NOTES'
  Set-Content "$a\kitbag-reports\machines\PC\snapshots\s1.json" 'MY SNAPSHOT'
  Set-Content "$a\fixes\fixes.json" 'MY FIXES'
  return $a
}
function Fingerprint([string]$a) {
  (Get-ChildItem $a -Recurse -File | Where-Object { $_.FullName -notlike '*\.kitbag-update\*' -and $_.FullName -notlike '*\kitbag-audit\*' } | Sort-Object FullName |
    ForEach-Object { "$($_.FullName.Substring($a.Length)) $((Get-FileHash $_.FullName -Algorithm SHA256).Hash)" }) -join "`n"
}
function Run-Update([string]$a, [string[]]$more = @('--install')) {
  $o = & "$a\kb.exe" update @more 2>&1 | Out-String
  return @{ Code = $LASTEXITCODE; Out = $o }
}
$userData = @('kitbag-settings.json', 'kitbag-reports\machines\PC\notes.txt', 'kitbag-reports\machines\PC\snapshots\s1.json', 'fixes\fixes.json', 'policy\kitbag-policy.json')

try {
  # 1. A good update, run by the kb.exe that is being replaced (a running exe is renamed, not overwritten).
  New-Release "$root\good.key" $ver $asset
  $a = New-App 'app1'
  $oldKb = (Get-FileHash "$a\kb.exe").Hash
  $r = Run-Update $a
  Write-Host $r.Out
  Need ($r.Code -eq 0) 'a good update installs'
  Need ((Get-FileHash "$a\kb.exe").Hash -ne $oldKb) 'kb.exe was replaced'
  Need ((Get-Content "$a\README.md") -eq 'new readme') 'other files were replaced'
  Need (Test-Path "$a\tools\extra.txt") 'a new file was added under tools'
  Need ((Get-Content "$a\policy\kitbag-policy.json") -eq 'ADMIN EDITED') 'an existing policy file is untouched'
  Need ((Get-Content "$a\policy\new-sample.json") -eq 'SAMPLE 2') 'a missing policy sample is added'
  foreach ($u in $userData) { Need (Test-Path "$a\$u") "user data kept: $u" }
  Need ((Get-Content "$a\kitbag-settings.json") -eq 'MY SETTINGS') 'settings unchanged'
  Need ((Get-Content "$a\kitbag-reports\machines\PC\notes.txt") -eq 'MY NOTES') 'notes unchanged'
  Need ((Test-Path "$a\.kitbag-update\backup\kb.exe") -and ((Get-FileHash "$a\.kitbag-update\backup\kb.exe").Hash -eq $oldKb)) 'the old kb.exe is kept as a backup'
  & "$a\kb.exe" --version | Out-Host
  Need ($LASTEXITCODE -eq 0) 'the new kb.exe starts'

  # 2. Manual recovery brings the old version back exactly.
  $before = Fingerprint (New-App 'app1b')
  $r = Run-Update (Join-Path $root 'app1b')
  Need ($r.Code -eq 0) 'second copy installs'
  $r = & "$root\app1b\kb.exe" update --recover 2>&1 | Out-String
  Write-Host $r
  Need ($r -match 'rolled back') 'recover reports a roll back'
  $after = Fingerprint "$root\app1b"
  if ($after -ne $before) { Write-Host "--- before"; Write-Host $before; Write-Host "--- after"; Write-Host $after; Write-Host "--- tree"; Get-ChildItem "$root\app1b" -Recurse -Force | ForEach-Object { $_.FullName } | Write-Host }
  Need ($after -eq $before) 'recover restores every file exactly'

  # 3. Bad downloads and signatures: nothing is installed, nothing changes.
  $cases = @(
    @{ n = 'corrupted download'; f = { New-Release "$root\good.key" $ver $asset -Corrupt } },
    @{ n = 'signed by another key'; f = { New-Release "$root\evil.key" $ver $asset } },
    @{ n = 'an older genuinely signed build offered as the new one'; f = { New-Release "$root\good.key" '98.0.0' 'kitbag-98.0.0-windows-x64.zip' } },
    @{ n = 'signature names another file'; f = { New-Release "$root\good.key" $ver 'kitbag-99.0.0-x64.msi' } },
    @{ n = 'missing signature file'; f = { New-Release "$root\good.key" $ver $asset -NoSig } }
  )
  foreach ($c in $cases) {
    & $c.f
    $a = New-App 'appbad'
    $fp = Fingerprint $a
    $r = Run-Update $a
    Write-Host ($r.Out -split "`n" | Select-Object -Last 3)
    Need ($r.Code -ne 0) "$($c.n): refused"
    Need ((Fingerprint $a) -eq $fp) "$($c.n): nothing changed"
    Need (-not (Test-Path "$a\.kitbag-update\journal.json")) "$($c.n): no half-finished update left"
  }

  # 4. A failure part-way rolls back; a kill part-way is recovered at the next start.
  New-Release "$root\good.key" $ver $asset
  $a = New-App 'appfail'; $fp = Fingerprint $a
  $env:KITBAG_UPDATE_TEST_FAIL_AT = '3'
  $r = Run-Update $a; Remove-Item Env:KITBAG_UPDATE_TEST_FAIL_AT
  Need ($r.Code -ne 0) 'an injected failure stops the update'
  Need ((Fingerprint $a) -eq $fp) 'the failed replace was rolled back exactly'

  $a = New-App 'appkill'; $fp = Fingerprint $a
  $env:KITBAG_UPDATE_TEST_KILL_AT = '3'
  $r = Run-Update $a; Remove-Item Env:KITBAG_UPDATE_TEST_KILL_AT
  Need (Test-Path "$a\.kitbag-update\journal.json") 'a killed update leaves its journal'
  $o = & "$a\kb.exe" guide 2>&1 | Out-String
  Write-Host ($o -split "`n" | Select-Object -First 3)
  Need ($o -match 'interrupted') 'the next start reports the interrupted update'
  Need ((Fingerprint $a) -eq $fp) 'the next start put every file back'

  # Power cut at the worst moment: the old exe is already moved away and the new one is not in yet.
  # Find the kill point where kb.exe is moved away and its replacement is not in yet (Windows file order decides which).
  $a = $null
  foreach ($k in 1..10) {
    $a = New-App 'apppower'; $fp = Fingerprint $a
    $env:KITBAG_UPDATE_TEST_KILL_AT = "$k"
    $r = Run-Update $a; Remove-Item Env:KITBAG_UPDATE_TEST_KILL_AT
    if (-not (Test-Path "$a\kb.exe")) { Write-Host "kb.exe is missing when the process is killed at operation $k"; break }
  }
  Need (-not (Test-Path "$a\kb.exe")) 'the program is missing, as after a power cut'
  $o = & "$a\.kitbag-update\backup\kb.exe" update --recover 2>&1 | Out-String
  Write-Host $o
  Need ((Fingerprint $a) -eq $fp) 'running the backed-up program restores everything'
  & "$a\kb.exe" guide | Out-Null
  Need ($LASTEXITCODE -eq 0) 'the restored program starts'

  # 5. A read-only folder: reported, nothing changes.
  $a = New-App 'appro'; $fp = Fingerprint $a
  icacls $a /deny "$($env:USERNAME):(OI)(CI)(WD,AD)" | Out-Null
  $r = Run-Update $a
  icacls $a /remove:d $env:USERNAME | Out-Null
  Write-Host $r.Out
  Need ($r.Code -ne 0 -and $r.Out -match 'written to|administrator') 'a folder that cannot be written is reported'
  Need ((Fingerprint $a) -eq $fp) 'a read-only folder: nothing changed'

  # 6. A tool under tools\ (or a second Kitbag) is running: refused with the name.
  $a = New-App 'appbusy'
  Copy-Item "$env:SystemRoot\System32\ping.exe" "$a\tools\ping.exe"
  Copy-Item "$env:SystemRoot\System32\ping.exe" "$a\kitbag2.exe"
  $p1 = Start-Process "$a\tools\ping.exe" -ArgumentList '-n', '60', '127.0.0.1' -PassThru -WindowStyle Hidden
  $p2 = Start-Process "$a\kitbag2.exe" -ArgumentList '-n', '60', '127.0.0.1' -PassThru -WindowStyle Hidden
  Start-Sleep 1
  $fp = Fingerprint $a
  $r = Run-Update $a
  Write-Host $r.Out
  Need ($r.Code -ne 0 -and $r.Out -match 'tools.ping\.exe' -and $r.Out -match 'kitbag2\.exe') 'programs running from the folder are named and block the update'
  Need ((Fingerprint $a) -eq $fp) 'files in use: nothing changed'
  Stop-Process $p1, $p2 -Force; Start-Sleep 1
  $r = Run-Update $a
  Need ($r.Code -eq 0) 'the update works once they are closed'

  # 7. A file held open (like antivirus scanning it): retried, then refused and rolled back.
  $a = New-App 'applock'; $fp = Fingerprint $a
  $h = [IO.File]::Open("$a\tools\old-tool.txt", 'Open', 'Read', 'Read')
  New-Release "$root\good.key" $ver $asset
  # the release must replace that file: add it to the zip content
  $st = Join-Path $root 'stage'; Set-Content "$st\tools\old-tool.txt" 'replaced'
  Remove-Item "$root\serve\$asset*" -Force
  Compress-Archive -Path "$st\*" -DestinationPath "$root\serve\$asset" -Force
  $env:MINISIGN_KEY_FILE = "$root\good.key"; & $Signer sign "$root\serve\$asset" $ver $asset | Out-Null
  $hash = (Get-FileHash "$root\serve\$asset" -Algorithm SHA256).Hash.ToLower()
  [ordered]@{ version = $ver; page = ''; sha256 = $hash; size = (Get-Item "$root\serve\$asset").Length; msi_sha256 = ''; msi_size = 0; notes = ''; published = '2026-12-10' } | ConvertTo-Json | Set-Content "$root\serve\latest.json" -Encoding utf8
  $r = Run-Update $a
  $h.Close()
  Write-Host $r.Out
  Need ($r.Code -ne 0 -and $r.Out -match 'in use|restored') 'a locked file stops the update'
  Need ((Fingerprint $a) -eq $fp) 'a locked file: everything rolled back'
  $r = Run-Update $a
  Need ($r.Code -eq 0) 'the update works once the file is released'

  # 8. Update checks disabled by policy also block installing.
  $a = New-App 'apppolicy'; $fp = Fingerprint $a
  New-Item -Path 'HKCU:\Software\Policies\Kitbag' -Force | Out-Null
  Set-ItemProperty 'HKCU:\Software\Policies\Kitbag' -Name 'DisableUpdateCheck' -Value 1 -Type DWord
  $r = Run-Update $a
  Remove-Item 'HKCU:\Software\Policies\Kitbag' -Recurse -Force
  Write-Host $r.Out
  Need ($r.Code -ne 0 -and $r.Out -match 'organisation') 'policy that disables update checks blocks installing'
  Need ((Fingerprint $a) -eq $fp) 'policy block: nothing changed'
  Write-Host 'ALL UPDATE TESTS PASSED'
}
finally {
  if ($srv) { Stop-Process $srv -Force -ErrorAction SilentlyContinue }
  Get-Process ping -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$root*" } | Stop-Process -Force -ErrorAction SilentlyContinue
}

exit 0
