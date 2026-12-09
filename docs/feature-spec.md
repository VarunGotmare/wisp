# Wisp: feature spec

Wisp is an all-in-one Windows 11 toolkit. Its core is a keyboard launcher (one floating search bar, results below) with Raycast-style power features. Stack: Tauri 2 (Rust) + React + TypeScript.

Researched 2026-12-07. Facts are linked to sources. Recommendations, effort sizes and performance targets are our own judgement.

## Key findings

- **Raycast now ships on Windows** with the launcher, store extensions and quicklinks free, and AI paid ([Raycast for Windows][rc-win]). Wisp needs its own angle. Suggested: lighter, local-first, no account, enforced extension permissions.
- **Raycast 2.0 is also WebView2 + React**, with a native C# shell, a Node backend and a Rust core. Its team rejected Tauri (less native control, too young) and reports 350–450 MB of memory ([deep dive][rc-deep]).
- **PowerToys Command Palette** is Microsoft's successor to PowerToys Run and has its own extension gallery ([CmdPal][cp], [Run][pt-run]).
- **`Alt+Space` is contested.** Flow, PowerToys Run and Raycast all use it ([Flow][fl], [Run][pt-run], [Raycast keys][rc-keys]). Registration fails if another app already holds it ([RegisterHotKey][w-hotkey]).
- **Extensions must not run in Wisp's own webview.** By default every custom Tauri command is callable from every window ([capabilities][t-cap]).

## Priorities at a glance

| Milestone | Goal | Contents |
|---|---|---|
| **M1 Core launcher** | Replace Start menu search | Hotkey, window, app search, fuzzy ranking, calculator, action panel, system commands, web search, settings |
| **M2 Power features** | Raycast-style daily tools | File search, quicklinks, clipboard history, units and currency, switcher, window management, snippets, emoji, and more |
| **M3 Extensions** | Others can add features | TypeScript extension API, permissions, store |
| **Later** | Not planned yet | AI agents, sync, notes, calendar |

**Effort** (one developer, rough): **S** up to 2 days, **M** 3–10 days, **L** over 2 weeks.

**Apps:** **F** Flow Launcher, **P** PowerToys Run / Command Palette, **R** Raycast, **S** Apple Spotlight, **A** Alfred. A missing letter means we did not confirm the feature as built in, not that it is impossible (plugins often cover it).

Main per-app sources: F [README][fl] · P [CmdPal][cp], [Run][pt-run] · R [manual index][rc-index] · S [Apple guide][sp-apple], [Tahoe guide][sp-mr] · A [features][al], [Powerpack][al-pp], [workflows][al-wf].

## M1: core launcher

In build order.

| # | Feature | What it does | Apps | How (Tauri / Rust / Win32) | Effort |
|---|---|---|---|---|---|
| 1 | Global hotkey | Summon and dismiss from anywhere | F P R S | [`tauri-plugin-global-shortcut`][t-gs], which uses [`RegisterHotKey`][gh-win]. Default `Alt+Space`; detect failure and ask the user to rebind. `Win` combos are [reserved for the OS][w-hotkey] | S |
| 2 | Launcher window | Borderless floating bar, hides on blur | F P R S | Pre-create hidden; `decorations:false`, `alwaysOnTop`, `skipTaskbar`, `transparent`, `shadow` ([config][t-cfg]). Open on the cursor's monitor. Test focus: [`SetForegroundWindow`][w-fg] can be refused | M |
| 3 | Background app | Tray icon, start at login, one instance | n/a | Tauri tray; [`autostart`][t-auto]; [`single-instance`][t-single] (register it first) | S |
| 4 | App search and launch | Find Win32 and Store apps | F P R S A | Enumerate [`FOLDERID_AppsFolder`][w-known] with the [`windows`][c-windows] crate; Start Menu `.lnk` via [`lnk`][c-lnk]. Launch with [`ShellExecuteExW`][w-shell] or [`IApplicationActivationManager`][w-activate]. Watch changes with [`notify`][c-notify] | M |
| 5 | Result icons | Real app and file icons | F P R S A | [`IShellItemImageFactory`][w-icon]; cache as PNG on disk | S |
| 6 | Fuzzy ranking | Typo-tolerant match that learns | F P R S A | [`nucleo`][c-nucleo] (MPL-2.0; the docs [recommend it over bare `nucleo-matcher`][c-nucleo-m] for interactive lists). Frecency and aliases in [`rusqlite`][c-sqlite] with `bundled` | M |
| 7 | Action panel | `Ctrl+K`: run as admin, open folder, copy path | F P R S A | React overlay. Each result carries a list of actions. Admin = `ShellExecuteExW` with the `runas` verb | M |
| 8 | Calculator | Type `23*47`, `Enter` copies | F P R S A | [`fend-core`][c-fend] (also does units); check its licence first | S |
| 9 | System commands | Lock, sleep, restart, shut down, empty bin | F P R A | [`LockWorkStation`][w-lock], [`SetSuspendState`][w-suspend], [`ExitWindowsEx`][w-exit], [`SHEmptyRecycleBinW`][w-bin]. Confirm destructive ones | S |
| 10 | Windows Settings search | Jump to a settings page | F P R | Static list of [`ms-settings:` URIs][w-settings] | S |
| 11 | Web search fallback | "Search the web for …" and typed URLs | F P R A | URL templates opened with the default browser | S |
| 12 | Settings and theme | Rebind hotkey, light/dark, accent | F P R A | React settings window; CSS variables; separate [capability][t-cap] per window | M |
| 13 | Updates | Signed auto-update | n/a | [`tauri-plugin-updater`][t-upd]; signing cannot be disabled, so create keys early | S |

**M1 exit criteria (proposed targets):** window visible within 50 ms of the hotkey; results within 30 ms of a keystroke; no network calls.

## M2: Raycast-style extras

In priority order.

| # | Feature | What it does | Apps | How (Tauri / Rust / Win32) | Effort |
|---|---|---|---|---|---|
| 1 | File search | Instant file and folder search | F P R S A | Everything if installed ([SDK][ev-sdk], crate [`everything-sdk`][c-ev] 0.0.6), else [Windows Search SQL][w-search]. See notes below | M |
| 2 | Quicklinks and aliases | Saved URLs and paths with `{query}`; per-command alias and hotkey | F P R S A | SQLite + `ShellExecuteExW` ([Raycast quicklinks][rc-ql], [CmdPal bookmarks][cp]) | S |
| 3 | Clipboard history | Search and re-paste text, images, files | P R S A | [`AddClipboardFormatListener`][w-clip]; read with [`clipboard-rs`][c-cliprs] or [`arboard`][c-arboard]. See privacy rules below | M |
| 4 | Units, currency, dates | `5 miles in km`, `20 usd in inr` | P R S (units, not currency, in Run) | `fend-core` for units; [Frankfurter][fx] for rates (no key; cache the table so queries stay local) | S |
| 5 | Window switcher | Jump to an open window | P | [`EnumWindows`][w-enum] + `SetForegroundWindow` | S |
| 6 | Window management | Halves, quarters, maximise, next monitor | R | Remember the foreground window before showing Wisp; size from [`GetMonitorInfoW`][w-monitor] work area; correct for [extended frame bounds][w-dwm]; apply with [`SetWindowPos`][w-pos] | M |
| 7 | Snippets and text expansion | Insert saved text; expand a typed keyword | R A | Insert: clipboard + [`SendInput`][w-input] (S). Expand-as-you-type: [low-level keyboard hook][w-llkb] on its own thread (M–L) | M–L |
| 8 | Emoji and symbols | Search and paste | R | [`emojis`][c-emojis] crate + extra keywords; paste as in snippets | S |
| 9 | Process killer | List by CPU/memory and end | R (store extension) | [`sysinfo`][c-sysinfo] + [`TerminateProcess`][w-kill] | S |
| 10 | Shell and script commands | `> ipconfig`; own PowerShell/Python scripts as commands | F P R A | `std::process::Command`; header comments for metadata, like [Raycast script commands][rc-script]. Cheapest extensibility before M3 | M |
| 11 | Colour picker | Pick a screen pixel, copy HEX/RGB | P (PowerToys module), R (extension) | Overlay + [`GetPixel`][w-pixel]; test multi-monitor DPI ([PowerToys][pt-color], [extension][rc-color]) | M |
| 12 | Developer utilities | Hashes, GUIDs, base64, time and date | F (date) P | Pure Rust ([Run value generator][pt-run]) | S |
| 13 | Preview pane | Peek at a file or image | F S A | React pane, `F1` or `Ctrl+Y` | M |
| 14 | Theming | Custom themes, import/export JSON | F P R A | CSS variables; Mica via [`window-vibrancy`][t-vib] | S |
| 15 | AI chat (optional) | Ask from the search bar, bring your own key | R S | Streaming HTTP from Rust; key in [`keyring`][c-keyring]. Off by default | L |

**Other things seen, deferred:** virtual desktop commands ([`winvd`][c-winvd] needs Windows 11 24H2 and a recent build), registry and services search ([CmdPal][cp]), dictionary (S, A), focus mode, notes, translate, games launcher, MCP and agents ([Raycast index][rc-index]), game mode that mutes the hotkey ([Flow][fl], cheap to add).

### File search notes
- Everything must be running, and the SDK talks to it over IPC ([SDK][ev-sdk]).
- NTFS indexing needs the Everything service or admin rights. **Everything Lite has no IPC**, so the SDK and `es.exe` fail with it ([FAQ][ev-faq]).
- Everything 1.5 has a new SDK over named pipes; older SDKs still work with it ([1.5 SDK thread][ev-15]).
- Recommendation: do not bundle Everything. Detect it, otherwise use Windows Search and show a one-line hint. Check the SDK zip's licence before shipping its DLL ([app licence][ev-lic] does not name the SDK).

### Clipboard and paste rules
- Skip items marked `ExcludeClipboardContentFromMonitorProcessing` or `CanIncludeInClipboardHistory = 0` ([clipboard formats][w-formats]). This is how apps keep secrets out of history.
- Encrypt history at rest, set a retention limit, allow per-app exclusions and "clear all". Spotlight defaults to 8 hours ([Tahoe guide][sp-mr]).
- `SendInput` cannot type into apps running at higher integrity (admin), and the block is silent ([SendInput][w-input]).
- A slow keyboard hook is removed by Windows without notice ([LowLevelKeyboardProc][w-llkb]). Keep the callback tiny.

## M3: extensions

### How others do it

| | Raycast | Flow Launcher | Command Palette |
|---|---|---|---|
| Language | TypeScript + React | C#, F#, Python, JS/TS, executable | .NET |
| Manifest | `package.json` superset: commands, modes, arguments, preferences, platforms ([manifest][rc-man]) | `plugin.json`: ID, action keyword, language, entry file ([plugin.json][fl-man]) | `.appxmanifest` app extension ([overview][cp-ext]) |
| Runtime | One Node process, a V8 isolate per extension ([security][rc-sec]) | .NET DLLs; scripts over [JSON-RPC][fl-rpc], with a long-lived [V2 variant][fl-v2] | Own process, out-of-process COM / WinRT |
| UI | Declarative components that the host draws ([how it works][rc-how]) | Result lists (title, subtitle, icon) | List, detail, form, markdown, grid pages |
| Permissions | No extra sandbox for files or network ([security][rc-sec]) | None described in the docs we read | None described in the docs we read |
| Store | PR to a public monorepo, reviewed ([publish][rc-pub]) | PR to a manifest repo, VirusTotal scan ([manifest repo][fl-store]) | Built-in gallery ([CmdPal][cp]) |

### Recommended architecture for Wisp

**TypeScript extensions, Raycast-style authoring, each running extension in its own Deno process.**

```
React UI (webview)  <-- Tauri IPC -->  Rust core  <-- JSON-RPC over stdio -->  Deno process (one per active extension)
```

- **UI is data.** The extension uses React with a custom reconciler and emits a tree of `List`, `Grid`, `Detail`, `Form`, `ActionPanel`. Wisp draws it with its own components. Extensions never touch the webview or Tauri IPC. This follows [Raycast's model][rc-how].
- **Permissions are enforced.** The manifest declares them; Rust turns them into Deno flags such as `--allow-net=api.github.com` ([Deno security][deno-sec]). Show them at install.
- **Host APIs over RPC:** clipboard, paste, open, storage, preferences, toast. Rust checks the manifest on every call.
- **Lifecycle:** start on first use, keep warm briefly, then kill. A crash only affects that extension. Ship Deno as a [sidecar][t-side] or download it on first use.
- **Store:** a public Git repo of extensions, PR review, CI build, hash-pinned downloads. Start with "load from folder" for development.
- **Treat `run` and `ffi` as full trust.** Deno says both escape the sandbox, and that permissions alone are not enough for hostile code ([Deno security][deno-sec]). Review still matters.

Manifest sketch (`wisp.json`):

```json
{
  "id": "github-search",
  "title": "GitHub Search",
  "version": "1.0.0",
  "apiVersion": 1,
  "icon": "icon.png",
  "commands": [
    { "name": "repos", "title": "Search Repositories", "mode": "view",
      "keywords": ["gh"], "arguments": [{ "name": "query", "type": "text" }] }
  ],
  "preferences": [{ "name": "token", "type": "password", "required": true }],
  "permissions": { "net": ["api.github.com"], "clipboard": ["write"] }
}
```

**Why not the alternatives**

| Option | Problem |
|---|---|
| Node host | Its permission model says it gives [no guarantees against malicious code][node-perm] |
| One Deno process with a worker per extension | Per-worker permissions are [unstable][deno-workers] |
| iframes or workers in the webview | Large attack surface next to Tauri IPC; [Isolation][t-iso] guards IPC but is not a plugin sandbox |
| Embedded QuickJS ([`rquickjs`][c-rquickjs]) | No Node or web APIs, so few npm packages work; MSVC support marked experimental |
| Any-language executables (Flow style) | Easy, but no permissions. M2 script commands already cover this |

**Unproven, spike first:** memory and cold-start time of a Deno process per extension, and how well a React reconciler runs there. If too heavy, fall back to one process with isolates and weaker permissions. Do not promise Raycast extension compatibility.

## UI conventions to copy

### Window
- **Collapsed:** only the search bar when the query is empty, expanding as you type ([Raycast compact mode][rc-search]). Setting for always-expanded.
- **Size:** start at about 680 px wide, 60 px search bar, 8 rows of 48 px, thin footer. For reference, Flow defaults to 580 wide, 58 px rows, 5 results ([Settings.cs][fl-set]).
- **Position:** horizontally centred, upper third, on the monitor with the cursor (Flow's [default screen][fl-set]).
- **Look:** dark and minimal by default, rounded Windows 11 corners. Prefer solid or Mica. Acrylic and blur have [documented resize and drag slowness][t-vib], and this window resizes often.
- **State:** hide on focus loss; on reopen, keep the last query selected so typing replaces it (Flow's [default][fl-set]).

### Keyboard

| Key | Action | Precedent |
|---|---|---|
| `Alt+Space` | Show / hide | [Flow][fl], [Raycast][rc-keys] |
| `↑` `↓`, `Ctrl+N` / `Ctrl+P` | Move selection | [Raycast][rc-keys] |
| `Enter` | Primary action | all |
| `Ctrl+Enter` | Secondary action | [Raycast][rc-keys], [CmdPal][cp] |
| `Ctrl+Shift+Enter` | Run as administrator | [Run][pt-run], [CmdPal][cp] |
| `Ctrl+K` | Action panel, type to filter it | [Raycast][rc-actions], [CmdPal][cp] |
| `Tab` | Go into the selected item: argument or filter field if it has one, else its actions | [Spotlight][sp-apple] (actions), [Tahoe][sp-mr] (filters) |
| `Alt+1`…`Alt+9` | Run the Nth visible result | [CmdPal][cp] |
| `Esc` | Close panel, then clear query, then hide | [Raycast][rc-search] |
| `Shift+Esc` | Back to root | [Raycast][rc-keys] |
| `↑` on empty query | Previous queries | [Spotlight][sp-apple] |

`Tab` differs by app: Raycast opens AI, Flow and Run move through results. Pick ours once and keep it.

### Results
- **Row:** 24–32 px icon, title, grey subtitle, right-aligned type or alias tag, `Alt+N` hint.
- **Empty query sections:** Pinned, then Recent.
- **Typed query sections:** Top hit, Apps, Commands, Calculator or conversion (on top when it parses), Files, Fallbacks.
- **Footer:** current context on the left; primary action and `Ctrl+K` hint on the right.
- **Ranking:** exact alias, alias prefix, title fuzzy score, subtitle and keywords, with a frecency boost. Offer "reset ranking" per item ([Raycast search bar][rc-search]).
- **Prefixes:** `=` calculator, `>` shell, `??` web, `$` settings, matching [PowerToys][cp] habits. Also work without prefix where unambiguous.
- **Slow providers** (files, extensions) stream in below and must not move the selected row.

## Check before building

1. Does `Alt+Space` register and take focus reliably from a Tauri window, including over full-screen and admin apps? Sources do not settle this.
2. Does `AppsFolder` enumeration return every app with a usable ID and icon?
3. Hidden-WebView2 memory and show latency against the 50 ms target.
4. Mica versus solid on a transparent undecorated window (`shadow` adds a 1 px border, per [config][t-cfg]).
5. Licences of `fend-core`, the Everything SDK, and MPL-2.0 obligations for `nucleo`.
6. Deno process cost (M3 spike above).

## Gaps in this research

- Raycast's manual contradicts itself on some shortcuts (summon key, favourites).
- Spotlight facts come from Apple's current guide (which covers a newer macOS than Tahoe) and press coverage.
- Many crate and API choices were checked on their documentation pages only. Nothing here was built or benchmarked.

<!-- Sources -->
[fl]: https://raw.githubusercontent.com/Flow-Launcher/Flow.Launcher/dev/README.md
[fl-set]: https://raw.githubusercontent.com/Flow-Launcher/Flow.Launcher/dev/Flow.Launcher.Infrastructure/UserSettings/Settings.cs
[fl-man]: https://raw.githubusercontent.com/Flow-Launcher/docs/main/plugin.json.md
[fl-rpc]: https://raw.githubusercontent.com/Flow-Launcher/docs/main/json-rpc.md
[fl-v2]: https://raw.githubusercontent.com/Flow-Launcher/Flow.Launcher/dev/Flow.Launcher.Core/Plugin/JsonRPCPluginV2.cs
[fl-store]: https://raw.githubusercontent.com/Flow-Launcher/Flow.Launcher.PluginsManifest/main/README.md
[cp]: https://learn.microsoft.com/en-us/windows/powertoys/command-palette/overview
[cp-ext]: https://learn.microsoft.com/en-us/windows/powertoys/command-palette/extensibility-overview
[pt-run]: https://learn.microsoft.com/en-us/windows/powertoys/run
[pt-color]: https://learn.microsoft.com/en-us/windows/powertoys/color-picker
[rc-win]: https://www.raycast.com/windows
[rc-deep]: https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast
[rc-index]: https://manual.raycast.com/llms.txt
[rc-keys]: https://manual.raycast.com/keyboard-shortcuts.md
[rc-actions]: https://manual.raycast.com/action-panel.md
[rc-search]: https://manual.raycast.com/search-bar.md
[rc-ql]: https://manual.raycast.com/quicklinks.md
[rc-script]: https://manual.raycast.com/script-commands.md
[rc-color]: https://www.raycast.com/thomas/color-picker
[rc-man]: https://developers.raycast.com/information/manifest
[rc-sec]: https://developers.raycast.com/information/security
[rc-how]: https://www.raycast.com/blog/how-raycast-api-extensions-work
[rc-pub]: https://developers.raycast.com/basics/publish-an-extension
[sp-apple]: https://support.apple.com/guide/mac-help/search-with-spotlight-mchlp1008/mac
[sp-mr]: https://www.macrumors.com/how-to/do-more-with-spotlight-in-macos-tahoe/
[al]: https://www.alfredapp.com/help/features/
[al-pp]: https://www.alfredapp.com/help/powerpack/
[al-wf]: https://www.alfredapp.com/help/workflows/
[t-gs]: https://v2.tauri.app/plugin/global-shortcut/
[gh-win]: https://raw.githubusercontent.com/tauri-apps/global-hotkey/dev/src/platform_impl/windows/mod.rs
[t-auto]: https://v2.tauri.app/plugin/autostart/
[t-single]: https://v2.tauri.app/plugin/single-instance/
[t-upd]: https://v2.tauri.app/plugin/updater/
[t-cfg]: https://v2.tauri.app/reference/config/
[t-cap]: https://v2.tauri.app/security/capabilities/
[t-side]: https://v2.tauri.app/develop/sidecar/
[t-iso]: https://v2.tauri.app/concept/inter-process-communication/isolation/
[t-vib]: https://github.com/tauri-apps/window-vibrancy
[w-hotkey]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey
[w-fg]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow
[w-known]: https://learn.microsoft.com/en-us/windows/win32/shell/knownfolderid
[w-shell]: https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shellexecuteexw
[w-activate]: https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-iapplicationactivationmanager
[w-icon]: https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ishellitemimagefactory
[w-lock]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-lockworkstation
[w-suspend]: https://learn.microsoft.com/en-us/windows/win32/api/powrprof/nf-powrprof-setsuspendstate
[w-exit]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-exitwindowsex
[w-bin]: https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shemptyrecyclebinw
[w-settings]: https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-settings-app
[w-search]: https://learn.microsoft.com/en-us/windows/win32/search/-search-sql-windowssearch-entry
[w-clip]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-addclipboardformatlistener
[w-formats]: https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats
[w-enum]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumwindows
[w-monitor]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getmonitorinfow
[w-dwm]: https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute
[w-pos]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowpos
[w-input]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
[w-llkb]: https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc
[w-kill]: https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-terminateprocess
[w-pixel]: https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-getpixel
[ev-sdk]: https://www.voidtools.com/support/everything/sdk/
[ev-faq]: https://www.voidtools.com/faq/
[ev-15]: https://www.voidtools.com/forum/viewtopic.php?t=15853
[ev-lic]: https://www.voidtools.com/License.txt
[c-windows]: https://docs.rs/crate/windows/latest
[c-lnk]: https://docs.rs/crate/lnk/latest
[c-notify]: https://docs.rs/crate/notify/latest
[c-nucleo]: https://github.com/helix-editor/nucleo
[c-nucleo-m]: https://docs.rs/nucleo-matcher/latest/nucleo_matcher/
[c-sqlite]: https://docs.rs/crate/rusqlite/latest
[c-fend]: https://docs.rs/crate/fend-core/latest
[c-ev]: https://docs.rs/everything-sdk/latest/everything_sdk/
[c-cliprs]: https://docs.rs/crate/clipboard-rs/latest
[c-arboard]: https://docs.rs/crate/arboard/latest
[c-emojis]: https://docs.rs/crate/emojis/latest
[c-sysinfo]: https://docs.rs/crate/sysinfo/latest
[c-keyring]: https://docs.rs/crate/keyring/latest
[c-winvd]: https://docs.rs/crate/winvd/latest
[c-rquickjs]: https://docs.rs/crate/rquickjs/latest
[fx]: https://frankfurter.dev/
[deno-sec]: https://docs.deno.com/runtime/fundamentals/security/
[deno-workers]: https://docs.deno.com/runtime/reference/web_platform_apis/#specifying-worker-permissions
[node-perm]: https://nodejs.org/api/permissions.html
