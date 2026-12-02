# Signs files with signtool when a certificate is configured, otherwise does nothing.
# Secrets: SIGN_PFX_BASE64 (base64 of a .pfx) and SIGN_PFX_PASSWORD.
# For public releases prefer Azure Trusted Signing or SignPath and replace this script.
param([Parameter(Mandatory = $true)][string[]]$Files)

if (-not $env:SIGN_PFX_BASE64) {
    Write-Host "No signing certificate configured; leaving files unsigned."
    exit 0
}
$tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
    Sort-Object FullName -Descending | Select-Object -First 1
if (-not $tool) { throw "signtool.exe was not found" }

$pfx = Join-Path $env:RUNNER_TEMP 'sign.pfx'
[IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:SIGN_PFX_BASE64))
try {
    foreach ($f in $Files) {
        & $tool.FullName sign /f $pfx /p $env:SIGN_PFX_PASSWORD /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /d "Kitbag" $f
        if ($LASTEXITCODE -ne 0) { throw "signing $f failed" }
        & $tool.FullName verify /pa $f
        if ($LASTEXITCODE -ne 0) { throw "the signature on $f did not verify" }
        Write-Host "Signed $f"
    }
}
finally {
    Remove-Item $pfx -Force -ErrorAction SilentlyContinue
}
