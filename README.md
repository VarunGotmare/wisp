# Kit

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
- **Web search**: "Search Google for …" is always the last result.
- **Learns what you use**: apps and commands you launch often rank higher.

### Keys

| Key | Action |
| --- | --- |
| Alt+Space | Show or hide Kit (you can change this in Settings) |
| Up / Down | Move the selection |
| Enter | Run the selected result |
| Ctrl+1 … Ctrl+9 | Run result 1 to 9 |
| Esc | Cancel a confirmation, leave Settings, or hide Kit |

Kit also hides when you click somewhere else. It lives in the system tray;
right-click the tray icon for **Show Kit**, **Settings…** and **Quit Kit**.

## Requirements

- Windows 10 or 11 with the WebView2 runtime (built into Windows 11)
- [Rust](https://rustup.rs) (stable, MSVC toolchain)
- Visual Studio Build Tools with the **Desktop development with C++** workload
- Node.js 20 or newer (npm comes with it)

## Run in development

```sh
npm install
npm run tauri dev
```

The first build compiles all Rust dependencies and takes a few minutes. The
window starts hidden: press **Alt+Space** or click the tray icon.

## Build an installer

```sh
npm run tauri build
```

Installers are written to `src-tauri/target/release/bundle/` (`nsis/` and
`msi/`).

## Checks

```sh
npm run typecheck                      # frontend types
cd src-tauri
cargo test                             # unit tests
cargo clippy --all-targets             # lints
cargo test -- --ignored --nocapture    # scans this PC's real apps and icons
```

## Where data lives

| File | Folder |
| --- | --- |
| `settings.json` (hotkey, result count) | `%APPDATA%\app.kit.launcher\` |
| `usage.json` (launch counts) | `%APPDATA%\app.kit.launcher\` |
| `icons\*.png` (icon cache) | `%LOCALAPPDATA%\app.kit.launcher\` |

Delete the icon folder to rebuild the icon cache. The app index refreshes
when Kit opens if it is more than 10 minutes old.

## Project layout

```
src/                       React UI
  App.tsx                  state, keyboard handling, window sizing
  components/              SearchBar, ResultList, ResultRow, ResultIcon,
                           Footer, SettingsPanel
  lib/api.ts               typed wrappers for Tauri commands and events
  lib/types.ts             mirrors the Rust result types
  styles/tokens.css        colours, sizes, fonts (--kit-* variables)
  styles/app.css           component styles, built only on the tokens
src-tauri/src/
  lib.rs                   app setup and Tauri commands
  launcher.rs              window show/hide/placement, hotkey, tray
  search.rs                runs providers, ranks and merges results
  fuzzy.rs                 nucleo fuzzy matcher wrapper
  usage.rs                 launch-frequency store and ranking boost
  settings.rs              settings file
  providers/               apps, calc, system, web (the Provider trait)
  win/                     Windows shell code: launching, Store apps, icons
```

### Restyling

All colours, radii and sizes are CSS variables in `src/styles/tokens.css`.
To apply a new design, replace that file (or import `design/tokens.css` from
it) and keep the `--kit-*` names. Component class names follow
`kit-<component>__<part>`.

### Adding a provider

1. Create `src-tauri/src/providers/<name>.rs` and implement `Provider`:
   `query()` returns scored `Candidate`s, each with an `Action`.
2. If it needs a new kind of action, add a variant to `Action` and handle it
   in `run_action` in `lib.rs` (and in `src/lib/types.ts`).
3. Register it in the provider list in `lib.rs`.
