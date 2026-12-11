# Releasing Wisp

Wisp updates itself from GitHub Releases. On startup (after 30 seconds) and every
6 hours it reads

    https://github.com/VarunGotmare/wisp/releases/latest/download/latest.json

and, when that names a newer version, shows **Update to vX** in the tray flyout
and in Settings > About. Installing downloads the NSIS installer, checks its
signature against the public key in `src-tauri/tauri.conf.json`
(`plugins.updater.pubkey`), runs it in passive mode and restarts Wisp.

## The signing key

- Private key: `C:/Users/varun/.tauri/wisp-updater.key` (no password).
  Never commit it, paste it anywhere or put it in the repo.
- Public key: `C:/Users/varun/.tauri/wisp-updater.key.pub`, copied into
  `tauri.conf.json`.
- If the private key is lost, installed copies can't take updates signed with a
  new key: users have to install the next version by hand once.

## Steps

1. Bump the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and
   `package.json`, then refresh the lockfiles:

   ```powershell
   npm install
   cd src-tauri; cargo check; cd ..
   ```

2. Build with the signing key. `TAURI_SIGNING_PRIVATE_KEY` must point at the key
   file (or hold its contents); the password is empty.

   ```powershell
   $env:TAURI_SIGNING_PRIVATE_KEY = "C:/Users/varun/.tauri/wisp-updater.key"
   $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
   npx tauri build
   ```

   Without the key the build fails at the end, because
   `bundle.createUpdaterArtifacts` is on.

3. Check the bundle folder `src-tauri/target/release/bundle/` has
   `nsis/Wisp_<version>_x64-setup.exe` and `nsis/Wisp_<version>_x64-setup.exe.sig`.

4. Write `latest.json` into the bundle folder:

   ```powershell
   node scripts/release-manifest.mjs --notes "What changed, in a line or two"
   ```

5. Commit, tag `v<version>` and push the tag.

6. Create the GitHub release for that tag and upload:
   - `Wisp_<version>_x64-setup.exe`
   - `Wisp_<version>_x64-setup.exe.sig` (optional, handy for checking)
   - `latest.json`

   The release must be marked **latest** (not a pre-release), since the updater
   reads `releases/latest/download/latest.json`.

7. Update the download links on the site (`site/index.html`,
   `docs/site-copy.md`) in a separate commit.

## Checking a release

From an older installed Wisp: open Settings > About and click **Check for
updates**. It should offer the new version; installing it runs the installer
without questions (Windows asks for admin, since Wisp installs to Program
Files) and Wisp comes back on the new version.
