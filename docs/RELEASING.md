# Releasing Wisp

Two downloads come out of a release:

- **`WispSetup_<version>_x64.exe`**: Wisp Setup (`setup/`), the glass installer
  window. This is what the site links to. It carries the NSIS installer inside
  and runs it silently (and elevated) underneath.
- **`Wisp_<version>_x64-setup.exe`** plus its `.sig` and `latest.json`: the
  signed NSIS installer the auto-updater downloads. Installed copies keep
  updating through this, never through Wisp Setup.

Wisp updates itself from GitHub Releases. On startup (after 30 seconds) and every
6 hours it reads

    https://github.com/VarunGotmare/wisp/releases/latest/download/latest.json

and, when that names a newer version, shows **Update to vX** in the tray flyout
and in Settings > About. Installing downloads the NSIS installer, checks its
signature against the public key in `src-tauri/tauri.conf.json`
(`plugins.updater.pubkey`), runs it in passive mode and restarts Wisp.

## The signing key

- Private key: `~/.tauri/wisp-updater.key` (no password).
  Never commit it, paste it anywhere or put it in the repo.
- Public key: `~/.tauri/wisp-updater.key.pub`, copied into
  `tauri.conf.json`.
- If the private key is lost, installed copies can't take updates signed with a
  new key: users have to install the next version by hand once.

## Steps

1. Bump the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`,
   `setup/src-tauri/tauri.conf.json`, `setup/src-tauri/Cargo.toml` and
   `package.json`, then refresh the lockfiles:

   ```powershell
   npm install
   cd src-tauri; cargo check; cd ..
   cd setup/src-tauri; cargo check; cd ../..
   ```

2. Build Wisp and Wisp Setup in one go:

   ```powershell
   npm run build:setup
   ```

   This builds Wisp's signed NSIS installer first (`tauri build --bundles nsis`),
   then the setup app with that installer baked in, and checks every version
   above matches. `TAURI_SIGNING_PRIVATE_KEY` must point at the key file (or
   hold its contents); if it isn't set, the script uses
   `~/.tauri/wisp-updater.key` with an empty password. Without a key the build
   fails at the end, because `bundle.createUpdaterArtifacts` is on.
   `npm run build:setup -- --skip-app` rebuilds only the setup app around an
   installer that is already there.

3. Check the bundle folder `src-tauri/target/release/bundle/` has
   `nsis/Wisp_<version>_x64-setup.exe`, `nsis/Wisp_<version>_x64-setup.exe.sig`
   and `setup/WispSetup_<version>_x64.exe`.

4. Write `latest.json` into the bundle folder:

   ```powershell
   node scripts/release-manifest.mjs --notes "What changed, in a line or two"
   ```

5. Commit, tag `v<version>` and push the tag.

6. Create the GitHub release for that tag and upload:
   - `WispSetup_<version>_x64.exe` (what people download)
   - `Wisp_<version>_x64-setup.exe` (what the updater downloads)
   - `Wisp_<version>_x64-setup.exe.sig` (optional, handy for checking)
   - `latest.json`

   The release must be marked **latest** (not a pre-release), since the updater
   reads `releases/latest/download/latest.json`.

7. Point the download links on the site (`site/index.html`,
   `docs/site-copy.md`) at `WispSetup_<version>_x64.exe`, in a separate commit.

## How Wisp Setup drives the installer

- It runs as the signed-in user. Install unpacks the NSIS installer to a new
  randomly named folder in `%TEMP%`, starts it with UAC (`runas`) as
  `/S /WISPSTATUS="<file>" [/WISPNODESKTOP] /D=<folder>` (`/D=` last, unquoted),
  waits for it and deletes the folder.
- `src-tauri/windows/installer-hooks.nsh` writes `copy` and `done` to the status
  file and removes the desktop shortcut for `/WISPNODESKTOP`. Without those
  switches (the updater, a manual run) the hooks do nothing new.
- The bar follows those lines and the size of the new `wisp.exe` against the
  size baked in at build time.
- Start with Windows is written by setup itself, as the user, to the same Run
  value Wisp's own setting uses. Launch Wisp starts it through Explorer, so it
  never gets the installer's admin rights.
- `WispSetup.exe --uninstall` opens the Uninstall screen. Apps & Settings still
  uses the NSIS uninstaller.

## Checking a release

From an older installed Wisp: open Settings > About and click **Check for
updates**. It should offer the new version; installing it runs the installer
without questions (Windows asks for admin, since Wisp installs to Program
Files) and Wisp comes back on the new version.
