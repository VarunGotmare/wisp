# Wisp launch site: copy

Copy for the one-page launch site. Drop-in text, in page order. Facts come from
`README.md`, `docs/perf.md` and the code at `75168b1`. Screenshot names refer to
`docs/screenshots/`.

**Open items for the owner are listed at the very end. Read those before
publishing.**

---

## Page title and meta description

**Title (under 60 characters):**
Wisp: a free keyboard launcher and toolkit for Windows 11

**Meta description (under 160 characters):**
Wisp is a free, open-source launcher and toolkit for Windows 11. Find apps and files, do maths, pick colours and set brightness, all from the keyboard.

---

## Hero

**Headline:**
A Swiss knife for Windows.

**Alternatives:**
1. Light touch. Sharp tools.
2. Press Alt+Space. Get on with it.
3. Find it. Launch it. Pick it.

**Subline:**
Wisp is a free, open-source launcher and toolkit for Windows 11. Apps, files, maths, colours and screen brightness, all one keypress away.

**Primary button:** Download for Windows (links straight to `https://github.com/VarunGotmare/wisp/releases/download/v0.2.0/Wisp_0.2.0_x64-setup.exe`)
**Secondary button:** View on GitHub
**Small print under the buttons:** v0.2.0 · Windows 11 · x64 · Free, MIT · All releases (links to `/releases`)

**Hero image:** `idle-dark.png` (the empty launcher). Use `idle-light.png` for light mode.

---

## Why strip

Four short blocks, one line each.

- **Free.** No price, no account, no catch.
- **Open source.** The code is public on GitHub. Read it, build it, fix it.
- **Fast.** The launcher is on screen about 7 ms after you press the key.
- **Yours.** Wisp makes no network connections of its own. Your files, your searches and your settings stay on your PC.

---

## Feature sections

Each section: headline, body, screenshot.

### 1. Type. Hit Enter. Done.
Press Alt+Space and start typing. Wisp finds your apps, files and commands as you type. It also learns what you open most and puts it first.
**Screenshot:** `files-dark.png` (light: `files-light.png`)

### 2. A calculator that lives in the search bar
Type `2^10`, `sqrt(2)*10` or `log(8, 2)` and the answer appears right there. Press Enter to copy it.
**Screenshot:** `calculator-dark.png`

### 3. Find any file, fast
Type a few letters from the name or the folder. `wisp rd` finds `wisp\README.md`. Wisp uses its own NTFS index, or [Everything](https://www.voidtools.com/) if you already run it. Files you opened recently and often rank higher.
**Screenshot:** `files-dark.png` (reuse, or crop the results list)

### 4. Drag files out. Drop files in.
Drag a file, folder or app from the results straight into Explorer, a chat or an editor. Drop a file onto Wisp to open it, show its folder or copy its path.
**Screenshot:** none exists yet. See open items.

### 5. A search bar inside every Open and Save dialog
Wisp adds a small search bar to Open, Save and Browse dialogs, and to File Explorer. Press `/`, type a few letters, and jump to a folder. Folders you already have open in Explorer come first.
**Screenshot:** `settings-explorer-dark.png` shows the bar in its preview. A real capture of a dialog would be better. See open items.

### 6. A colour picker for the whole screen
Press Win+Shift+C and click anywhere. Scroll up to zoom in for a precise pick. Middle click copies the colour as HEX and keeps you where you were.
**Screenshot:** `picker-zoom-dark.png` (the pill: `picker-pill-dark.png`)

### 7. Every colour format, one click away
Left click opens the colour view: HEX, RGB, HSL, HSV, OKLCH, CMYK, a CSS variable and XAML. It also shows contrast against white and black, so you know if the text is readable.
**Screenshot:** `color-view-dark.png` (light: `color-view-light.png`)

### 8. Brightness for every monitor
Set the brightness of your laptop screen and your external monitors from one place. Drag a slider, or press Ctrl+Alt+Up and Ctrl+Alt+Down. Link the sliders to move them all together.
**Screenshot:** `app-flyout-dark.png` (the Brightness card), or `settings-brightness-dark.png`

### 9. Quick tools in the tray
Click the tray icon for a small panel next to the taskbar. Pick a colour, check your recent picks, change the brightness or open the launcher. More tools are on the way.
**Screenshot:** `tray-flyout-dark.png` (light: `tray-flyout-light.png`)

### 10. Looks like it belongs on Windows 11
Soft glass, rounded corners, and a theme that follows your Windows light or dark setting. The settings are in a real window, and every change applies at once.
**Screenshot:** `app-settings-general-dark.png` and `app-settings-general-light.png` side by side

---

## Keyboard shortcuts strip

Heading: **Your hands never leave the keyboard.**

| Keys | What it does |
| --- | --- |
| Alt+Space | Open or close Wisp |
| Alt+1 … Alt+9 | Run result 1 to 9 |
| Ctrl+K | Actions for the selected file |
| Ctrl+Enter | Open the containing folder |
| Tab | Move to the next tool |
| Alt+A / F / P / C | Jump to Apps, Files, Commands or Colour |
| / | Jump into the search bar in a dialog or Explorer |
| Win+Shift+C | Pick a colour from the screen |
| Ctrl+Alt+Up / Down | Raise or lower brightness |

Line under the table: *Every shortcut can be changed in Settings. If PowerToys Colour Picker is also running, turn one of the two off, because both use Win+Shift+C.*

---

## Speed section

**Headline:** On screen before you finish pressing the key.

**Body:**
Wisp keeps its windows ready in the background, so nothing has to load when you ask for it. We measured how long each one takes to appear after the trigger.

| Window | Time to appear | Before tuning |
| --- | --- | --- |
| Launcher (hotkey) | **7.5 ms** | 22.6 ms |
| Tray panel (tray click) | **6.3 ms** | 20.2 ms |
| Settings | **3.5 ms** | 107 ms |

**Under the table:**
Typing straight after the hotkey works too: in our test, 12 of 12 keystrokes arrived. Windows then takes about 20 ms to hand the keyboard over to the window, and that part is out of our hands.

**Small print (keep it, it keeps the numbers honest):**
Median of 12 runs. Release build, Windows 11, one 60 Hz display. "Time to appear" is when Wisp asked Windows to show the window. Windows draws it on the next screen refresh. The full method and results are in [docs/perf.md](https://github.com/VarunGotmare/wisp/blob/main/docs/perf.md).

---

## FAQ

**Is Wisp really free?**
Yes. Wisp is free to download and use, and the source code is public on GitHub under the MIT licence. There is no account and no paid plan.

**Windows warned me about the installer. Is that normal?**
Yes, for now. The installer isn't code-signed yet, so Windows SmartScreen may show a warning the first time you run it. Click More info, then Run anyway. The source code is public, so you can read it or build Wisp yourself.

**Does it work on Windows 10?**
Wisp is built and tested for Windows 11 only. It may start on Windows 10, but we don't support it and haven't tested it.

**Why does Wisp ask for admin rights?**
It doesn't, unless you ask for it. Wisp itself never runs as administrator. Installing needs admin, because Wisp goes into Program Files. The only other time is the optional "whole drives" file search. If you turn it on, Windows shows one permission (UAC) prompt per session. That lets a small helper read the file list of your NTFS drives, which is what makes drive-wide search instant. The helper is the same program in a second mode. It only reads, it talks to Wisp through a private channel that only your account can open, and it quits ten minutes after Wisp does. Say no, and Wisp keeps searching your main folders. One thing to know: this kind of index lists file names even in folders your account can't open.

**Do I need Everything?**
No. If Everything is installed, Wisp will use it for whole-drive search without an admin prompt. If it isn't, Wisp uses its own index. Wisp never installs Everything for you.

**What about privacy? Does Wisp collect data?**
No. Wisp has no telemetry, no analytics and no tracking. It doesn't include any code that sends your data anywhere, and it makes no network connections of its own. "Search Google for…" simply opens your browser. Your settings, launch counts and recent colours are saved as files on your PC. The colour picker only reads the pixels it shows you, and saves nothing but the colours you pick.

**Is there a Mac version?**
Not yet. Wisp is built for Windows 11 and has only been run on Windows.

---

## Footer

**Tagline:** Wisp. A Swiss knife for Windows.

**Links:**
- Download: https://github.com/VarunGotmare/wisp/releases/download/v0.2.0/Wisp_0.2.0_x64-setup.exe
- All releases: https://github.com/VarunGotmare/wisp/releases
- Source: https://github.com/VarunGotmare/wisp
- Report a bug: https://github.com/VarunGotmare/wisp/issues
- Docs: https://github.com/VarunGotmare/wisp#readme

**Line:** Made for Windows 11. Free and open source under the MIT licence.
**Version line:** Wisp 0.2.0

---

## Open items for the owner

1. ~~No LICENSE file in the repo.~~ Resolved: the repo is MIT licensed and the page says so.
2. ~~No release to download yet.~~ Resolved: the Download button links straight to the v0.2.0 NSIS installer (`Wisp_0.2.0_x64-setup.exe`). The installer is not code-signed yet, so the FAQ explains the SmartScreen warning. Update the version and file name in the page when a new release ships.
3. **Windows 10.** `README.md` says "Windows 10 or 11", but the project brief says Windows 11 only and the look depends on Windows 11 effects. I wrote "Windows 11 only, not tested on 10". Tell me if you want it softer or firmer, and fix the README line to match.
4. **Privacy claim is checked against the code at `75168b1`.** `Cargo.toml` has no HTTP client, updater or analytics crate. The page's content security policy allows only local content. The only outbound action is opening your browser for web search. Re-check before each release, and the "Up to date" label seen in a Settings screenshot is not in the current code, so I left updates out of the copy.
5. **Missing screenshots:** drag-and-drop, and the bar inside a real Open/Save dialog. The docs only have the Settings preview of the bar.
6. **No PowerToys comparison.** "Like PowerToys but more optimized" is a claim `docs/perf.md` doesn't back with any PowerToys measurement, so the page doesn't make it. I used the real open times instead. If you want that comparison on the page, it needs a measured test first.
7. **Memory use is left out on purpose.** `docs/perf.md` shows about 345 MB private memory at idle (8 processes, mostly WebView2). It isn't flattering and it isn't needed for the "fast" story. Your call.
8. **Raycast and Flow Launcher.** The page doesn't name them, to avoid comparison claims. The feature spec compares them, but only on features.
