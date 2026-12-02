# Security

Kitbag runs locally and contacts the internet only when you ask it to (the public IP lookup and
the update check). IT can turn both off with policy, see [docs/IT-ADMIN.md](docs/IT-ADMIN.md).

## Reporting a vulnerability

Please open a private report through GitHub: **Security → Report a vulnerability**
on this repository. If that is not available, open an issue that says you have a
security problem, without the details, and I will get in touch.

## Crash reports

Crash reports are plain text files stored next to the program (`kitbag-crashes`).
They contain the version, Windows version, the error and a short log. Your user name
is removed from paths. Nothing is uploaded; you choose whether to share one.

## Supply chain

Every change is built and tested on a real Windows machine. Dependencies are audited with
`cargo audit` on each change and weekly, and releases ship third-party licence notices and a
CycloneDX SBOM. Releases are signed when a signing certificate is configured for the project;
until then Windows SmartScreen may warn on first run.

## Checking a download

Each release includes `SHA256SUMS.txt` (for the zip and the MSI). In PowerShell:

    Get-FileHash .\kitbag-<version>-windows-x64.zip -Algorithm SHA256
