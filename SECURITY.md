# Security

Kitbag runs locally and sends nothing anywhere except the things you ask it to do
(for example the public IP lookup and the speed test).

## Reporting a vulnerability

Please open a private report through GitHub: **Security → Report a vulnerability**
on this repository. If that is not available, open an issue that says you have a
security problem, without the details, and I will get in touch.

## Crash reports

Crash reports are plain text files stored next to the program (`kitbag-crashes`).
They contain the version, Windows version, the error and a short log. Your user name
is removed from paths. Nothing is uploaded; you choose whether to share one.

## Checking a download

Each release includes `SHA256SUMS.txt`. In PowerShell:

    Get-FileHash .\kitbag-<version>-windows-x64.zip -Algorithm SHA256
