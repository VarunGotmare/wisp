# Open-latency and performance

Goal: every Wisp surface is on screen in the frame of its trigger, like Listary:
no blank window, no fade from empty, no waiting for a page to load.

## How it is measured

`WISP_TRACE=1` (release builds also need `--trace` on the first instance; off by default; off, every trace call is one atomic load) makes
Wisp log the time from each surface's trigger to each later step, to
`%TEMP%\wisp-trace.log` (or `WISP_TRACE_FILE`) and stderr. The page reports its own
steps back (event received, painted, input focused, a key reaching it).

| Surface | Trigger (t = 0) | Steps |
|---|---|---|
| Launcher | hotkey press (`RegisterHotKey` or the keyboard hook) | window shown, keyboard handed over, page got the event, painted, input focused, a key typed right after arrives |
| Tray flyout | click on the tray icon (`wisp.exe --flyout` in the runs below) | same |
| Settings | tray menu / flyout gear / launcher command (`wisp.exe --settings`) | same |
| Docked bar | the window event Windows raised (`EVENT_SYSTEM_FOREGROUND`, or the target's `SHOW`/`UNCLOAKED`; stamped by Windows, so the hook queue is counted) | bar placed and shown, page got the event, painted; file dialog: file list found |
| Bar focus | `Alt+Space` while the bar's window has the keyboard | `SetForegroundWindow` returned, page got the event, input focused, key arrives |

`scripts/measure-open.ps1` drives all of it (real key presses, an Explorer
window, a WinForms file dialog) against any `wisp.exe` and prints median and
worst per step, plus idle memory of Wisp and its WebView2 processes:

```
pwsh scripts/measure-open.ps1 -Exe src-tauri\target\release\wisp.exe -Runs 12
```

Stop any running Wisp first (one instance at a time). Numbers below: release
build (LTO), Windows 11, one 60 Hz display, 12 runs each (10 for the baseline),
medians in ms.

## Before and after

"On screen" is when the window was shown (`ShowWindow` / `SetWindowPos`
returned); DWM presents it on the next refresh. "Ready" is when the keyboard
belongs to the window and the page has been told. "Painted" is the page's first
`requestAnimationFrame` frame after it was told.

| Surface | Step | Before | After |
|---|---|---|---|
| Launcher (hotkey) | on screen | 22.6 | **7.5** |
| | ready to type (keyboard handed over) | 22.6 | 20.6 |
| | page told | 24.8 | 21.7 |
| | painted | 30.8 | 22.5 |
| Tray flyout | on screen | 20.2 | **6.3** |
| | keyboard handed over | 20.2 | 18.7 |
| | painted | 29.3 (first open 55.9) | 20.1 |
| | content visible | rises in from 0 opacity over 320 ms, five blocks staggered by 28 ms (about 460 ms to settle) | complete in the first frame |
| Settings | on screen | 107 (window built on every open) | **3.5** (built hidden after start-up, kept) |
| | page painted | 204 | 18.9 |
| Docked bar, Explorer | window event → bar placed | about 1 | about 1 (already event-driven; unchanged) |
| Docked bar, file dialog | dialog appears → bar | never attached in my runs (polled every 150 ms) | about 150 (as soon as the dialog's file list exists, event-driven) |
| Bar focus (`Alt+Space`) | `SetForegroundWindow` returned | 11.4 (blocked on a hop to the UI thread) | 2.0 |
| | input focused | 14.7 | 14.6 (WebView2's own focus move, about 12 ms) |
| | list rows ready | not measured | 36 |
| Start-up | setup finished (hotkey bound, launcher window styled) | 615 | 429 |
| Idle memory | processes / private / working set | 9 / 343 MB / 576 MB | 8 / 345 MB / 524 MB (with Settings kept ready) |
| Memory after Settings was used | private / working set | 399 / 621 MB | 328 / 571 MB |
| `wisp.exe` | size | 10,255,872 | 10,291,200 |

Not in the trace: Windows' own show animation (fade and zoom of a newly shown
window), which is now switched off for all four windows, so the card appears at
full strength instead of fading in over a couple of hundred milliseconds. There
is no good way to time it from inside the process; it is the visible half of
"feels instant".

## What was slow, and what changed

1. **`WebviewWindow::show()` took 20 ms.** tao rewrites the window's style
   bits, forces a frame recalculation (and with it a synchronous webview
   resize) and only then calls `ShowWindow`. All of that is redundant for
   windows whose style never changes. Windows are now shown with one
   `SetWindowPos(SWP_SHOWWINDOW | SWP_NOACTIVATE)` that also carries the new
   position (the old `set_position` was queued and could land after the window
   appeared, on a different monitor). The keyboard is handed over afterwards:
   the window is on screen about 7 ms in, and the slow part (WebView2 taking
   the focus, about 12 ms) happens with the card already visible. The page
   is told before that step, and the page's field keeps the DOM focus while
   hidden, so the caret is there the moment Windows grants the focus (typing
   right after the hotkey is verified in the run: 12 of 12 keys arrive).
   `win/present.rs`.
2. **Windows' show/hide transitions** (`DWMWA_TRANSITIONS_FORCEDISABLED`) are
   off for the launcher, flyout, Settings and the bar.
3. **Hidden WebView2 pages are no longer throttled or treated as occluded**
   (`CalculateNativeWinOcclusion` off, background and renderer throttling
   off), so a hidden page is current and paints at once when shown. An idle
   page costs nothing. `win::BROWSER_ARGS`, mirrored in `tauri.conf.json` (all
   windows must pass identical arguments).
4. **Settings is built hidden shortly after start-up** and only shown and
   hidden afterwards (before: a new webview and a page load on every open,
   about 200 ms). Closing puts it away; the page resets itself behind the
   scenes (`settings://hidden`).
5. **The flyout no longer animates in from empty**: no remount per open, no
   opacity-0 start, no stagger.
6. **File dialogs get the bar when their file list appears**: a thread-scoped
   `EVENT_OBJECT_CREATE/SHOW` hook watches the candidate while it is being built
   (the timer, now 40 ms instead of 150 ms, is only the fallback).
7. **The bar takes the focus without a UI-thread round trip**
   (`SetForegroundWindow` from the bar thread; the field already holds the DOM
   focus).
8. **Start-up**: the flyout and the bar's windows are built in the background
   after `setup`, so the hotkey and the launcher no longer wait for two more
   webviews. The remaining ~350 ms before `setup` runs is WebView2's own
   environment start for the first window.
9. **Idle memory**: `--renderer-process-limit=1` puts all pages in one
   renderer process (two processes and about 55 MB less), which pays for
   keeping Settings ready.
10. **Search**: icons are encoded once and served from memory (a keystroke used
    to read and base64 every result's icon file again); a search that a newer
    keystroke has replaced gives up between providers instead of running to the
    end; the fuzzy matcher is built at `opt-level = 3`; the file-index status
    is polled only while it is indexing (it used to poll every 1.5 s whenever
    the Files scope was open).

## What I did not change, and why

- **The launcher's open is bounded by two OS costs**: `SetWindowPos` (about
  7 ms, DWM and our backdrop) and WebView2's synchronous focus move (about
  12 ms). The second can only be moved after the window is visible, not
  removed.
- **Bar list rows (about 36 ms after the hotkey)**: dominated by enumerating
  open Explorer windows through COM (about 20 ms). Caching it would show stale
  folders when the user navigates inside a window, so it stays live.
- **Time to first open after boot** is WebView2's environment start (about
  350 ms before `setup`), which cannot be skipped.
- **Code splitting**: Settings already is its own page and bundle; the
  launcher's bundle is 50 KB plus React, and loading the colour view lazily
  would only add a delay the first time it is used.
- **The keyboard-hook and tray-click legs** are measured from Wisp's handler
  (the OS delivers them in well under a millisecond); the tray click itself is
  simulated with `wisp.exe --flyout`.
- `GetTickCount` (the event stamp the bar's numbers rely on) has about 10–16 ms
  resolution, so the bar's "placed" figures are ±8 ms.
- Polling still present, and why: the elevated indexer reads the USN journal
  every 750 ms (only while it runs, only with drive indexing on); the keyboard
  hook is re-installed every 10 s while a shortcut uses it (so Windows cannot
  drop it unnoticed); and short bounded loops during a drag or a brightness
  write. Nothing in the pages polls any more when idle. Replacing the journal
  read with a blocking wait is the one worthwhile follow-up.
