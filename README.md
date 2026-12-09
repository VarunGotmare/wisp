# Wisp

An all-in-one toolkit for Windows 11. At its core is a keyboard launcher
in the spirit of Spotlight and Flow Launcher: press **Alt+Space**, type, and
press **Enter**.

Built with Tauri 2 (Rust), React and TypeScript (Vite).

## What it does (milestone 1)

- **Apps**: finds Start Menu shortcuts (machine-wide and per-user) and
  Microsoft Store apps, with their icons. Enter opens the app.
- **Calculator**: type maths (`2+2`, `sqrt(2)*10`, `2^10`, `5!`, `2pi`,
  `log(8, 2)`) and the answer shows inline. Enter copies it.
- **System commands**: Lock, Sleep, Restart, Shut Down, Empty Recycle Bin.
  Restart, Shut Down and Empty Recycle Bin ask first: press Enter again to
  confirm, Esc to cancel.
- **Files**: instant search over file and folder names (see below).
- **Web search**: "Search Google for …" is always the last result.
- **Learns what you use**: apps and commands you launch often rank higher.

### Keys

| Key | Action |
| --- | --- |
| Alt+Space | Show or hide Wisp (you can change this in Settings) |
| Up / Down (or Ctrl+P / Ctrl+N) | Move the selection |
| Enter | Run the selected result |
| Alt+1 … Alt+9 | Run result 1 to 9 |
| Ctrl+K | Actions for the selected file |
| Ctrl+Enter | Open the containing folder |
| Tab / Shift+Tab | Complete a row that takes arguments, otherwise next / previous tool in the tab strip |
| Alt+A / F / P / C, Alt+0 | Open Apps, Files, Commands, Colour, or All |
| `/apps `, `/files `, `/commands ` | Search inside one scope (Backspace removes it) |
| Esc | Cancel a confirmation, clear the query or scope, then hide Wisp |

Wisp also hides when you click somewhere else. It lives in the system tray;
right-click the tray icon for **Show Wisp**, **Settings…** and **Quit Wisp**.

## Tray flyout and Settings

**Left-click the tray icon** for the quick-tools flyout, a small glass card next
to the taskbar (it follows the taskbar to any edge, on the monitor with the
tray, at any scale). It has **Open launcher**, the **colour picker** (the Pick
button, your recent picks as swatches; click one to copy it), tiles for tools
that are coming, and a **Brightness** card with one slider per monitor. **Link
all** turns them into one slider. Click the tray icon again, press Esc or click
elsewhere to close it.

**Settings** is its own window (taskbar entry, resizable): General (start at
sign-in, theme, accent, launcher hotkey), Search & files (backend, excluded
folders), Explorer & dialogs, Colour picker, Brightness, Shortcuts and About.
Open it from the flyout, the tray menu or the launcher (type `wisp settings`).
Every change applies at once and is saved to `settings.json`.

Brightness shortcuts: **Ctrl+Alt+Up / Down** raise and lower every monitor by
10% (change the keys or the step in Settings → Brightness, or turn them off).
Excluded folders (`excludedFolders` in `settings.json`) are folders such as
`D:\Backups`, or `**\name` patterns, that never show up in file results.

## Drag and drop, colour picker

- **Drag out:** drag a file, folder or app row into Explorer, a chat, a browser
  or an editor. A plain drag copies; Shift moves (files only), Alt links. The
  launcher hides after a drop.
- **Drag in:** drop a file on the launcher (already open, or opened mid-drag) to get
  Open, Open containing folder and Copy path. Typing or pasting a path does too.
- **Pick colour:** `Win+Shift+C`, the "Pick colour" command, or the Colour scope
  (`/color`). It works like PowerToys Color Picker: the desktop stays live, the
  pointer becomes a crosshair and a small pill beside it shows the colour code.
  - Left click or Enter: pick and open the colour view.
  - Middle click, Space or Ctrl+C: copy the colour in your default format (HEX
    unless changed) and stay where you were.
  - Esc, Backspace or right click: cancel.

  Arrows nudge a pixel (Shift: 10). Wheel up opens a zoom window over a snapshot
  of the 50×50 pixels around the pointer (1×, 2×, 4×, 8×); move over it to pick
  precisely, wheel down to close. Only the pixels shown are read, and nothing is
  saved. As in PowerToys, clicks over a window running as administrator reach
  that window. PowerToys Color Picker uses the same shortcut: turn it off there,
  or change Wisp's in Settings.
- **Shortcuts Windows refuses:** when `RegisterHotKey` fails (`Win+Shift+C` is
  often already taken), Wisp listens with a low-level keyboard hook instead, as
  PowerToys does, and Settings says **Active (keyboard hook)**. The hook only
  compares key presses with Wisp's shortcuts; nothing is stored, logged or sent.
  One limit: while a window running as administrator has focus, Windows hides
  its keys from an unelevated Wisp, so a hooked shortcut does nothing there.
  Only shortcuts with Ctrl, Alt or Win (or an F-key) are hooked, never system
  chords such as Alt+Tab or Alt+F4, and not Ctrl+Alt on AltGr layouts.
- **Colour view:** also opens when you type `#hex`, `rgb()`, `hsl()`, `hsv()`,
  `oklch()` or `cmyk()`; colour names get a result row. Enter copies the selected
  format, Alt+arrows adjust hue and lightness (Alt+Shift+←→: saturation),
  Ctrl+Enter picks again. The last 20 picks are kept in `colors.json`.

## Search bar in file dialogs and Explorer

Like Listary, Wisp docks a small search bar to every Open / Save / Browse dialog (centred under it) and to the
bottom-right corner of File Explorer windows. Type a few letters, then pick a folder to send the dialog or
Explorer window there, or a file to put its name in the dialog (Shift+Enter opens it at once; in Explorer a file
opens). Folders of open Explorer windows are offered first (Quick Switch).

- `/` while a dialog or Explorer has the keyboard (and focus is not in a text box) focuses the bar and eats the
  `/`; so does the launcher hotkey. Esc gives the keyboard back.
- `Ctrl+1` to `Ctrl+9` pick a row; `Ctrl+D` stars a folder; the buttons show favourites, recent folders and tools.
- Settings: `dialogBar.enabled`, `explorerBar.enabled` and `activationKey` in `settings.json` (also in Wisp's
  settings screen). Empty `activationKey` turns the `/` shortcut off.
- It follows the window with out-of-process window event hooks (no DLL injected) and does nothing while no
  dialog or Explorer window is in front. Elevated windows are left alone unless Wisp is elevated too.
- Not covered: the old tree-style "Browse for folder" box, and windows of other shells.

## File search

If [Everything](https://www.voidtools.com/) is installed (1.4, or 1.5 alpha), Wisp
searches with it: whole drives, no admin prompt. Wisp talks to it over its window
message IPC, so there is no DLL to ship. The IPC window belongs to the Everything
client, not its service, so if the client is closed Wisp starts it once in the
background (`Everything.exe -startup`). Otherwise Wisp uses its own filename
index, the way Listary does. It does not use Windows Search, and it never
installs Everything; `/files` and Settings show a one-line hint instead.

**Settings → File search** (or `"filesBackend"` in `settings.json`) chooses:

| Value | Searches with |
| --- | --- |
| `auto` (default) | Everything when running, else Wisp's index |
| `everything` | Everything; without it, your folders only. Wisp's elevated indexer never starts |
| `wisp` | Wisp's index only (`kit`, the old name, still works) |

Wisp sends Everything a few queries at once (your profile folder, all drives,
abbreviations, and `ppt`-style words as extensions), each capped at 500 newest
candidates and excluding the skipped folders below, then applies its own ranking.
After 300 ms it keeps what has arrived and adds matches from its own index. If
nothing arrives twice in a row, Everything is left alone for 10 seconds.

On macOS the same setting uses Spotlight (`mdfind`). This is untested: Wisp has
only been built and run on Windows.

The rules below apply to either:

- Keywords match word starts and abbreviations, across the name and the folders
  above it, and all must match: `wisp rd` finds `wisp\README.md`, `ppt q3` finds
  `Q3 deck.pptx`. Recently changed and often opened files rank higher.
- Skipped by default: `Windows`, `$Recycle.Bin`, `node_modules`, `.git`,
  `AppData\Local`, `AppData\LocalLow`, cache folders under `AppData`, build output
  and package stores (`target`, `dist`, `.next`, `__pycache__`, `.venv`,
  `.cargo\registry`, `.rustup\toolchains`), and protected system files. Files
  under `Program Files`, `ProgramData` and `AppData` rank below your own.
- Out of the box Wisp walks Desktop, Documents, Downloads, Pictures, Videos,
  Music and OneDrive, and watches them for changes. No admin needed.
- **Whole drives** is opt-in (Settings, or the row in `/files`). Wisp then
  starts `wisp.exe --indexer` through one UAC prompt. It lists each fixed NTFS
  drive's Master File Table and follows the USN change journal. Declining, or a
  non-NTFS drive, leaves the folder walk in place.

### Why an elevated helper, not a service

Wisp itself never runs as admin. The helper is the same program in a second
mode: nothing to install and nothing left registered. Wisp only elevates itself
when it is installed under `Program Files` (both installers do that), so an
unelevated program cannot swap what the UAC prompt runs. The cost is one UAC
prompt per Windows session.
The helper stays up while Wisp runs and exits ten minutes after Wisp goes away.

It only reads. Records go to Wisp over a named pipe that only your user (and
SYSTEM) can open and that refuses remote clients; the index and snapshot are
built and written by unelevated Wisp. Wisp only talks to a pipe owned by
Administrators or SYSTEM, so another program cannot pose as the helper.

Reading the Master File Table ignores folder permissions. The helper leaves out
other accounts' profile folders and Recycle Bins, but **file names elsewhere on
fixed drives are listed even where you could not open the folder**. While the
helper runs, other programs running as you could ask it for the same listing.

A development build is not under `Program Files`: to try whole-drive search
with a debug build, set `WISP_DEV_ELEVATE=1`. Release builds ignore it.

In development the running helper keeps `wisp.exe` locked: turn whole-drive
search off before rebuilding.

## Requirements

- Windows 11 (not tested on Windows 10) with the WebView2 runtime (built in)
- [Rust](https://rustup.rs) (stable, MSVC toolchain)
- Visual Studio Build Tools with the **Desktop development with C++** workload
- Node.js 20 or newer (npm comes with it)

## Run in development

```sh
npm install
npm run tauri dev
```

The first build compiles all Rust dependencies and takes a few minutes. The
window starts hidden: press **Alt+Space** or left-click the tray icon.

## Build an installer

```sh
npm run tauri build
```

Installers are written to `src-tauri/target/release/bundle/` (`nsis/` and
`msi/`). Both install for all users into `Program Files`, so installing needs
admin. Uninstall an older per-user copy (in `%LOCALAPPDATA%\Wisp`) first.

### Coming from Kit (before 0.2.0)

Wisp was called Kit until 0.2.0. The NSIS installer stops a running `kit.exe`
and runs Kit's uninstaller silently before it installs Wisp (a Kit that was
installed per machine, in `Program Files\Kit`), so you do not end up with both.
The MSI does not do this: uninstall Kit first if you use it.

The first time Wisp starts it copies `settings.json`, `dock.json` (favourite
and recent folders), `colors.json` (colour history) and `usage.json` (launch
counts) from `%APPDATA%pp.kit.launcher\` to `%APPDATA%pp.wisp.launcher\`,
only if Wisp has none of them yet. Kit's folder is left in place. A "start when
I sign in" entry that Kit made (the `Kit` value under the Run key) is replaced
by Wisp's, so only one of them starts. The old `kit` file-search value and
`kit settings` still work. Debug builds also read the old `KIT_*` environment
variables; release builds only read `WISP_*`.

## Checks

```sh
npm run typecheck                      # frontend types
npm test                               # confirm-before-run rules
cd src-tauri
cargo test                             # unit tests
cargo clippy --all-targets             # lints
cargo test -- --ignored --nocapture    # scans this PC's real apps and icons
# With Everything running: query it
cargo test queries_running_everything -- --ignored --nocapture
# From an elevated terminal: index the real C: drive, print count and time
cargo test --release indexes_real_c_drive -- --ignored --nocapture
```

## Where data lives

| File | Folder |
| --- | --- |
| `settings.json` (hotkeys, theme, file search, brightness, …) | `%APPDATA%\app.wisp.launcher\` |
| `usage.json` (launch counts) | `%APPDATA%\app.wisp.launcher\` |
| `files-index.bin` (drive index snapshot) | `%LOCALAPPDATA%\app.wisp.launcher\` |
| `icons\*.png` (icon cache) | `%LOCALAPPDATA%\app.wisp.launcher\` |

Delete the icon folder to rebuild the icon cache. The app index refreshes
when Wisp opens if it is more than 10 minutes old.

## Project layout

```
src/                       React UI
  App.tsx                  state, keyboard handling, window sizing
  components/              SearchBar, ToolStrip, ResultList, ResultRow,
                           EmptyState, Footer, …
  flyout/, settings/       the tray flyout and the Settings window: their own
                           pages (`flyout.html`, `settings.html`) and styles
  lib/api.ts               typed wrappers for Tauri commands and events
  lib/types.ts             mirrors the Rust result types
  styles/tokens.css        colours, sizes, fonts (--wisp-* variables)
  styles/app.css           component styles, built only on the tokens
  styles/surfaces.css      controls shared by the flyout and Settings
src-tauri/src/
  lib.rs                   app setup and Tauri commands
  launcher.rs              window show/hide/placement, hotkeys, tray
  flyout.rs                the tray flyout window and where it opens
  settings_win.rs          the Settings window (created when opened)
  search.rs                runs providers, ranks and merges results
  fuzzy.rs                 nucleo fuzzy matcher wrapper
  usage.rs                 launch-frequency store and ranking boost
  settings.rs              settings file
  providers/               apps, calc, system, files, web (the Provider trait)
  files/                   file search: Everything / Spotlight backends, matcher,
                           MFT/USN reader, elevated helper and pipe protocol,
                           folder-walk fallback
  win/                     Windows code: launching, Store apps, icons, glass
```

### Look

The design lives in `design/` (liquid glass); the app's `src/styles/tokens.css`
is a copy of `design/tokens.css`, so edit the design file first. Wisp follows the
Windows light/dark setting live. CSS cannot blur the desktop from WebView2, so
the blur is native: a composition backdrop behind the webview, clipped to the
card's 22px corners (`win/backdrop.rs`). If that cannot be created Wisp falls
back to system acrylic with Windows' 8px corners. There is no outer shadow. With
Windows transparency effects off, or on battery saver, the card turns solid.
Fonts (Inter, JetBrains Mono, SIL OFL 1.1) are bundled from Fontsource; licence
texts are in `public/licenses/`.

In a debug build, `WISP_DEV_SHOW=1` shows the window at startup, without taking
focus, and keeps it open for visual checks. `WISP_DEV_FLYOUT=1` does the same for
the tray flyout, and `WISP_DEV_SETTINGS=<section>` (e.g. `brightness`) opens
Settings at startup. `WISP_DEV_FILES=<folder>` indexes
only `<folder>\files`, with no usage history or drive indexing, for screenshots
with sample data.

### Adding a provider

1. Create `src-tauri/src/providers/<name>.rs` and implement `Provider`:
   `query()` returns scored `Candidate`s, each with an `Action`.
2. If it needs a new kind of action, add a variant to `Action` and handle it
   in `run_action` in `lib.rs` (and in `src/lib/types.ts`).
3. Register it in the provider list in `lib.rs`.

## License

MIT. See [LICENSE](LICENSE).
