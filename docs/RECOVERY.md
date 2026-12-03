# Updating Kitbag: recovery and signing key

## If an update was interrupted

An update replaces files in this order: it unpacks the new version into `.kitbag-update\new`, writes a journal (`.kitbag-update\journal.json`), moves each old file into `.kitbag-update\backup`, then moves the new file into place. Power loss or a killed process in the middle leaves the journal behind. **Nothing needs doing in most cases:** the next time you start `kitbag.exe` or `kb.exe`, Kitbag reads the journal, puts every old file back (new files go to `.kitbag-update\rejected`), tells you what happened, and removes the leftovers on the following start.

If the program itself is missing (the cut came exactly between "old file moved away" and "new file moved in"), use the backup copy:

1. Open the Kitbag folder and the hidden folder `.kitbag-update\backup`.
2. Run `kb.exe update --recover` **from the backup folder** (or double-click `kitbag.exe` there). It works out the real folder and restores everything.
3. Or copy by hand: copy every file from `.kitbag-update\backup` back to the folder above it (same relative paths), and delete files listed in `journal.json` as added. Your settings, reports, `fixes\` and policy files are never moved, so they are not in the backup.
4. Start Kitbag. When it reports normally, the `.kitbag-update` folder can be deleted.

`kb.exe update --recover` is also safe to run at any time; with nothing to recover it says so.

For MSI installs, an interrupted install is handled by Windows Installer itself (it rolls back); the verified installer was kept only in an administrator-only folder under `%ProgramData%\Kitbag` and is removed afterwards. If one remains, it is safe to delete.

## Release signing key (one-time setup for the maintainer)

Kitbag installs only files signed with a minisign key whose public half is in `crates/core/update-key.pub` (currently the placeholder `UNSET`, so in-app updating is off until this is done). The private key never goes into the repository or the app.

1. Install [minisign](https://jedisct1.github.io/minisign/) (or `cargo install minisign`) on your own computer.
2. Generate a key pair (choose a strong password when asked; keep both outputs safe):
   `minisign -G -p kitbag-update.pub -s kitbag-update.key`
3. Replace the contents of `crates/core/update-key.pub` with the text of `kitbag-update.pub` (the two lines: `untrusted comment: ...` and the base64 key). Commit and push.
4. In the GitHub repository open **Settings > Secrets and variables > Actions > New repository secret** and add:
   - `MINISIGN_KEY`: the full text of `kitbag-update.key`.
   - `MINISIGN_PASSWORD`: the password you chose (leave the secret out only if you generated the key without one).
5. Store `kitbag-update.key` and the password in a password manager as a backup. If the key is lost, nobody can ship an update that existing copies accept, and everyone must install a new release by hand once.
6. The next release build signs the zip and MSI, verifies the signatures against `update-key.pub`, and fails if they do not match. Builds fail if the public key is set but the secret is missing.

Never paste the private key into an issue, chat or the repository. Rotating the key means shipping a release (signed with the old key) that contains the new public key.
