# Wisp Setup: installer design notes

Mockup: [installer.html](installer.html) (every window is clickable; `?still=1` freezes motion, `?theme=light` for light).
Capture: [docs/screenshots/installer-concepts.png](../docs/screenshots/installer-concepts.png).

## Shape

- One borderless window, **720×460**, not resizable, centred, radius 22. Inside: 8px inset, panels radius 14, icon wells 7, buttons and fields are capsules.
- Title bar is 44px. The pixel knife and "Wisp Setup" sit on the left, the rest is a drag region, and minimise and close are on the right. Close turns red on hover and is disabled while files are copied.
- The look comes straight from `src/styles/tokens.css`: the glass card, rim, grain, Inter and JetBrains Mono, Phosphor regular icons and tool category colours on the icon wells. Mint (`--wisp-accent`) only marks the main action, the progress bar and the success tick. Nothing glows.
- Glass in the real window: Mica or Acrylic behind a transparent WebView. If transparency is off, use `--wisp-bg-card-solid`. Follow the Windows light/dark setting like Wisp does.

## Flow

```
Welcome ──Install──────────────┐
   └─Options ─Install──────────┤
                               ▼
                    UAC prompt (once) → Installing → Done → Launch Wisp
Uninstall.exe → Remove Wisp? → UAC → Removing (screen 3 copy) → "Wisp is gone" → close
```

1. **Welcome:** the pixel logo builds in, then the pitch and Install. Install uses the defaults. Options and the MIT licence link sit in the footer.
2. **Options:** install location (Program Files by default, Change opens a folder picker), Start with Windows (on), desktop shortcut (off) and the launch hotkey with a Free / In use badge.
3. **Installing:** the logo plays a slow scan, with the progress bar, the current step, a time estimate and a tip that changes every 3.2s. Steps are Checking for an older Wisp → Copying files → Adding Start menu entry → Registering the hotkey → Finishing up.
4. **Done:** a tick draws itself, then "Press Alt + Space to start" in big keys, and a cheat sheet for Alt+Space, Tab and Ctrl+K. Launch Wisp opens the app and closes setup.
5. **Uninstall:** same window with the logo muted and an "Also delete my data" toggle (off). Uninstall is the red pill and Keep Wisp is ghost. Removing reuses screen 3.
- **Error (not drawn):** screen 3 with the bar turned `--wisp-danger`. Show one plain line ("Wisp couldn't be installed: the folder is in use"), with Try again and Open log.
- **Already installed (not drawn):** Welcome with the version shown, and Install renamed to **Update** or **Reinstall**.

## Motion

| What | How | Timing |
|---|---|---|
| Window open | Fades in from 96% scale | 260ms, ease-out |
| Screen change | Content rises 8px and fades in, 50ms stagger per block | 420ms |
| Logo build (Welcome) | The knife's rows slide in from the left, top to bottom, once | 22ms per row |
| Ambient | A faint mint wash and pixel-dot field behind the logo breathe | 6s loop |
| Installing logo | Each row dims and returns, top to bottom, like a read head | 2.4s loop |
| Progress | Fill eases to each new value, and a soft highlight slides along it | 350ms, 1.8s loop |
| Tips | Cross-fade with a 4px lift, and the active dot stretches into a pill | every 3.2s |
| Done | Ring draws, then the tick, then the Alt and Space keys tap in turn | 600 + 350ms, 2.8s loop |

With `prefers-reduced-motion`, nothing loops or staggers, and screens swap instantly.

## What the setup app needs from NSIS

The existing per-machine Tauri NSIS installer (`bundle.windows.nsis`, with `installer-hooks.nsh` removing old Kit installs) runs unchanged and hidden underneath.

- **Run it:** `wisp_x.y.z_x64-setup.exe /S /D=C:\Program Files\Wisp`. `/D=` must come last, with no quotes, even if the path has spaces. Check Tauri's `installer.nsi` for its extra switches (`/P` passive, `/NS` no shortcuts) before relying on them.
- **Elevation:** the setup app runs as the user (`asInvoker`). It starts NSIS with `ShellExecuteEx` and the `runas` verb, so the UAC prompt appears when Install is pressed. Wisp itself is then launched from the unelevated setup app, never from the elevated installer.
- **Result:** the exit code of the NSIS process (0 = done; anything else = error screen). Tauri's NSIS log goes in the "Open log" link.
- **Progress source:** silent NSIS sends no progress, so build it from two signals:
  1. **Milestones:** the installer hooks (`NSIS_HOOK_PREINSTALL`, `NSIS_HOOK_POSTINSTALL`) write one line each to a status file the setup app watches, such as `%TEMP%\wisp-setup\<run-id>.status`, with the path passed on the command line or in an environment variable. These drive the step label.
  2. **Bytes:** between those milestones, the app polls the install folder size every 200ms against the payload size baked into setup at build time. This drives the bar, which is capped at 95% until the process exits.
- **Options mapping:** the location becomes `/D=`. For the desktop shortcut, use Tauri's shortcut switch, or have a post-install hook remove the shortcut. Start with Windows is Wisp's own setting: setup writes it into Wisp's first-run settings, or passes a first-launch flag. It isn't an NSIS job.
- **Hotkey check:** setup tries `RegisterHotKey(Alt+Space)` and releases it right away. Success shows **Free**. Failure shows **In use** with a hint (PowerToys Run and Flow use it too) that it can be changed in Settings.
- **Uninstall:** run `uninstall.exe /S` from the install folder the same way, then delete `%APPDATA%\<wisp id>` yourself if "Also delete my data" is on.
- **Packaging:** ship one `Wisp-Setup.exe` that carries the NSIS installer as a resource and extracts it to `%TEMP%` before running. Uninstall should open this same UI: register the setup app as the uninstaller, or have the NSIS uninstaller relaunch it.
