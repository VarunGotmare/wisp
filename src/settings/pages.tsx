// The seven sections of the Settings window. Every control changes the real
// setting at once (the backend saves it and tells every window).
import {
  AppWindowIcon,
  ArrowCircleUpIcon,
  ArrowsClockwiseIcon,
  ArrowElbowDownRightIcon,
  AsteriskIcon,
  CaretLeftIcon,
  CaretRightIcon,
  CopyIcon,
  DatabaseIcon,
  EyedropperIcon,
  FileIcon,
  FilePdfIcon,
  FileTextIcon,
  FolderIcon,
  FolderOpenIcon,
  FolderSimpleIcon,
  GithubLogoIcon,
  LightningIcon,
  MagnifyingGlassIcon,
  MonitorIcon,
  MoonIcon,
  PlusIcon,
  PowerIcon,
  SquaresFourIcon,
  SunDimIcon,
  SunIcon,
  XIcon,
} from "@phosphor-icons/react";
import { open as pickFolder } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import { WispMark } from "../components/WispMark";
import { api } from "../lib/api";
import { percent } from "../lib/brightness";
import { describeIndex, useIndexStatus } from "../lib/indexStatus";
import { SCOPES } from "../lib/scopes";
import { useUpdate } from "../lib/updates";
import type {
  Accent,
  AppInfo,
  ColorFormat,
  ColorInfo,
  FilesBackend,
  Settings,
  ShortcutStatuses,
  Theme,
} from "../lib/types";
import { useMonitors } from "../lib/useMonitors";
import appIcon from "../../design/logo/final/wisp-app-128.png";
import { Group, Keys, Page, Panel, Row, Seg, Select, Slider, Switch } from "./controls";
import { ShortcutRow } from "./shortcut";

export interface Ctx {
  settings: Settings;
  /** Runs a change that answers with the new settings. */
  apply: (change: Promise<Settings>) => void;
  fail: (e: unknown) => void;
  recording: string | null;
  record: (which: string | null) => void;
  shortcuts: ShortcutStatuses | null;
  refreshShortcuts: () => void;
}

/** A shortcut row bound to a slot in the settings. */
function bound(ctx: Ctx, id: string, save: (keys: string) => Promise<Settings>) {
  return {
    recording: ctx.recording === id,
    onRecord: (on: boolean) => ctx.record(on ? id : null),
    onSave: (keys: string) =>
      save(keys).then(
        (s) => {
          ctx.apply(Promise.resolve(s));
          ctx.refreshShortcuts();
        },
        (e) => {
          ctx.fail(e);
          ctx.refreshShortcuts();
        },
      ),
  };
}

const THEMES: { id: Theme; label: React.ReactNode }[] = [
  { id: "system", label: <><MonitorIcon />System</> },
  { id: "light", label: <><SunIcon />Light</> },
  { id: "dark", label: <><MoonIcon />Dark</> },
];

const ACCENTS: { id: Accent; label: string; color: string }[] = [
  { id: "mint", label: "Mint", color: "#6fd69a" },
  { id: "blue", label: "Blue", color: "#5ea9ff" },
  { id: "graphite", label: "Graphite", color: "#d6d6dc" },
];

export function General({ ctx }: { ctx: Ctx }) {
  const { settings: s } = ctx;
  const [autostart, setAutostart] = useState<boolean | null>(null);
  useEffect(() => void api.autostartEnabled().then(setAutostart, () => setAutostart(false)), []);
  return (
    <Page title="General" blurb="How Wisp starts and looks.">
      <Group title="Startup">
        <Panel>
          <Row label="Start Wisp when I sign in" help="Runs quietly in the tray so the launcher hotkey is always ready.">
            <Switch
              on={autostart ?? false}
              disabled={autostart === null}
              label="Start with Windows"
              onChange={(on) => api.setAutostart(on).then(setAutostart, ctx.fail)}
            />
          </Row>
        </Panel>
      </Group>

      <Group title="Appearance">
        <Panel>
          <Row label="Theme" help="System follows the Windows app mode.">
            <Seg value={s.theme} label="Theme" options={THEMES} onChange={(theme) => ctx.apply(api.setAppearance(theme, s.accent))} />
          </Row>
          <Row label="Accent" help="Used for state only: switches, focus, the active tab.">
            <div className="dots" role="group" aria-label="Accent">
              {ACCENTS.map((a) => (
                <button
                  key={a.id}
                  style={{ "--d": a.color } as React.CSSProperties}
                  aria-pressed={s.accent === a.id}
                  aria-label={a.label}
                  title={a.label}
                  onClick={() => ctx.apply(api.setAppearance(s.theme, a.id))}
                />
              ))}
            </div>
          </Row>
        </Panel>
      </Group>

      <Group title="Launcher">
        <Panel>
          <ShortcutRow
            label="Launcher hotkey"
            help="Opens and closes the launcher from anywhere."
            keys={s.hotkey}
            state={ctx.shortcuts?.launcher}
            {...bound(ctx, "launcher", api.setHotkey)}
          />
        </Panel>
      </Group>
    </Page>
  );
}

const BACKENDS: { id: FilesBackend; label: string }[] = [
  { id: "auto", label: "Auto" },
  { id: "everything", label: "Everything" },
  { id: "wisp", label: "Wisp index" },
];

/** What Wisp always skips (see `is_noise_dir` in files/matcher.rs). */
const BUILT_IN: [string, string][] = [
  ["C:\\Windows", "System"],
  ["**\\node_modules", ""],
  ["**\\.git", ""],
  ["**\\target", "Build output"],
  ["**\\dist", "Build output"],
];

export function Search({ ctx }: { ctx: Ctx }) {
  const { settings: s } = ctx;
  const index = useIndexStatus(true);
  const [typed, setTyped] = useState("");
  const everythingNote =
    index?.missing === "notInstalled"
      ? "Not installed"
      : index?.missing === "notRunning"
        ? "Installed, but not running"
        : index?.backend === "Everything"
          ? describeIndex(index)
          : "Not in use";
  const drivesUnused =
    index && index.backend !== "Wisp"
      ? `Not used while ${index.backend} is active: it already searches your drives.`
      : s.filesBackend === "everything"
        ? "Not used with the Everything setting. Choose Auto or Wisp index to use it."
        : null;
  const setExcluded = (folders: string[]) => ctx.apply(api.setExcludedFolders(folders));
  const add = (path: string) => {
    const clean = path.trim();
    if (clean) setExcluded([...s.excludedFolders, clean]);
    setTyped("");
  };
  const browse = async () => {
    try {
      const chosen = await pickFolder({ directory: true, multiple: false, title: "Exclude a folder" });
      if (typeof chosen === "string") add(chosen);
    } catch (e) {
      ctx.fail(e);
    }
  };
  return (
    <Page title="Search & files" blurb="Where Wisp looks for files, and what it skips.">
      <Group title="Search backend">
        <Panel>
          <Row label="Use" help="Auto picks Everything when it's running, and Wisp's own index when it isn't.">
            <Seg value={s.filesBackend} label="Backend" options={BACKENDS} onChange={(b) => ctx.apply(api.setFilesBackend(b))} />
          </Row>
          <Row
            compact
            icon={LightningIcon}
            cat="c-file"
            label={
              <>
                Everything {index?.backend === "Everything" && <span className="badge on">In use</span>}
              </>
            }
            help={everythingNote}
          >
            {index?.missing === "notInstalled" ? (
              <button className="btn sm" onClick={() => void api.openEverythingSite()}>
                Get Everything
              </button>
            ) : (
              <span className="status">
                <span className={`dot${index?.backend === "Everything" ? "" : " off"}`} />
                {index?.backend === "Everything" ? "Running" : index?.missing === "notRunning" ? "Not running" : "Idle"}
              </span>
            )}
          </Row>
          <Row
            compact
            icon={DatabaseIcon}
            label={<>Wisp index {index?.backend === "Wisp" && <span className="badge on">In use</span>}</>}
            help={index ? `${index.drives ? "All drives" : "Your folders"} · ${index.files.toLocaleString("en-GB")} files` : "…"}
            problem={index?.problem}
          >
            <span className="status">
              <span className={`dot${index?.indexing ? " warn" : ""}`} />
              {index?.indexing ? "Indexing" : "Ready"}
            </span>
          </Row>
          <Row
            compact
            label="Search whole drives"
            help={drivesUnused ?? "Indexes every NTFS drive. Windows asks for admin permission once per session."}
          >
            <Switch
              on={s.fullDriveIndex}
              disabled={drivesUnused !== null}
              label="Search whole drives"
              onChange={(on) => ctx.apply(api.setDriveIndex(on))}
            />
          </Row>
        </Panel>
      </Group>

      <Group
        title="Excluded folders"
        aside={
          <>
            Kept out of results. <span className="path" style={{ fontSize: 11 }}>**</span> matches any depth.
          </>
        }
      >
        <Panel>
          {BUILT_IN.map(([path, tag]) => (
            <div className="li" key={path}>
              <FolderSimpleIcon />
              <span className="path">
                {path}
                <small>{tag || "Always skipped"}</small>
              </span>
            </div>
          ))}
          {s.excludedFolders.map((path) => (
            <div className="li" key={path}>
              <FolderSimpleIcon />
              <span className="path">{path}</span>
              <button
                className="icon-btn"
                aria-label={`Stop excluding ${path}`}
                onClick={() => setExcluded(s.excludedFolders.filter((p) => p !== path))}
              >
                <XIcon />
              </button>
            </div>
          ))}
          <div className="li add">
            <button className="btn ghost sm" onClick={browse}>
              <PlusIcon />
              Add folder…
            </button>
            <input
              value={typed}
              placeholder="or type a path, or a pattern such as **\vendor"
              aria-label="Folder to exclude"
              onChange={(e) => setTyped(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && add(typed)}
            />
          </div>
        </Panel>
      </Group>
    </Page>
  );
}

export function Explorer({ ctx }: { ctx: Ctx }) {
  const { settings: s } = ctx;
  const [recording, setRecording] = useState(false);
  const setDock = useCallback(
    (dialog: boolean, explorer: boolean, key: string) => ctx.apply(api.setDockOptions(dialog, explorer, key)),
    [ctx],
  );
  const key = s.activationKey;
  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      if (["Shift", "Control", "Alt", "Meta"].includes(e.key)) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return setRecording(false);
      if (e.key === "Backspace" || e.key === "Delete") {
        setRecording(false);
        return setDock(s.dialogBar.enabled, s.explorerBar.enabled, "");
      }
      if (e.key.length === 1 && e.key.trim()) {
        setRecording(false);
        setDock(s.dialogBar.enabled, s.explorerBar.enabled, e.key);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording, s.dialogBar.enabled, s.explorerBar.enabled, setDock]);
  return (
    <Page title="Explorer & dialogs" blurb="A slim Wisp bar that appears in File Explorer and in Open and Save dialogs.">
      <Group title="Preview">
        <div className="demo" aria-hidden="true">
          <div className="tb">
            <CaretLeftIcon />
            <CaretRightIcon />
            <span className="crumbs">
              This PC <CaretRightIcon /> Documents <CaretRightIcon /> Projects
            </span>
          </div>
          <div className="files">
            <div className="f d"><FolderIcon weight="fill" />wisp</div>
            <div className="f d"><FolderIcon weight="fill" />notes</div>
            <div className="f"><FilePdfIcon />invoice.pdf</div>
            <div className="f"><FileTextIcon />readme.md</div>
          </div>
          <div className="kbar">
            <span className="mk"><WispMark /></span>
            <span>Search or run in this folder…</span>
            {key && <kbd>{key}</kbd>}
          </div>
        </div>
      </Group>

      <Group title="Where it appears">
        <Panel>
          <Row icon={FolderOpenIcon} cat="c-app" label="In File Explorer" help="Press the activation key in a folder to bring up the bar there.">
            <Switch on={s.explorerBar.enabled} label="Enable in Explorer" onChange={(on) => setDock(s.dialogBar.enabled, on, key)} />
          </Row>
          <Row icon={AppWindowIcon} cat="c-app" label="In file dialogs" help="Open, Save and Browse windows in any app.">
            <Switch on={s.dialogBar.enabled} label="Enable in file dialogs" onChange={(on) => setDock(on, s.explorerBar.enabled, key)} />
          </Row>
        </Panel>
      </Group>

      <Group title="Activation">
        <Panel>
          <Row
            label="Activation key"
            help="Press it with the file list focused to jump into the bar. Leave it off to use the mouse only."
          >
            {recording ? (
              <span className="recording">Press a key… (Esc to cancel, Backspace for off)</span>
            ) : (
              <span className="keys lg">{key ? <kbd>{key}</kbd> : <span className="off">Off</span>}</span>
            )}
            <button className="btn sm" onClick={() => setRecording(!recording)}>
              Change
            </button>
          </Row>
        </Panel>
      </Group>
    </Page>
  );
}

const FORMATS: { id: ColorFormat; label: string }[] = [
  { id: "hex", label: "HEX" },
  { id: "rgb", label: "RGB" },
  { id: "hsl", label: "HSL" },
  { id: "hsv", label: "HSV" },
  { id: "oklch", label: "OKLCH" },
  { id: "cmyk", label: "CMYK" },
  { id: "css", label: "CSS var" },
  { id: "xaml", label: "XAML" },
];

const DEFAULT_COLOR_HOTKEY = "Super+Shift+KeyC";

export function Colour({ ctx }: { ctx: Ctx }) {
  const { settings: s } = ctx;
  const [recent, setRecent] = useState<string[]>([]);
  const [info, setInfo] = useState<ColorInfo | null>(null);
  useEffect(() => void api.colorHistory().then(setRecent, () => {}), []);
  const sample = recent[0] ?? "#6FD69A";
  useEffect(() => void api.colorInfo(sample).then(setInfo, () => {}), [sample]);
  const shown = info?.formats.find((f) => f.id === s.colorFormat)?.value ?? sample;
  return (
    <Page title="Colour picker" blurb="Pick any pixel on screen and copy it in the format you use.">
      <Group title="Pick">
        <Panel>
          <ShortcutRow
            label="Shortcut"
            help="Starts a pick from anywhere. Left click opens the colour in Wisp; middle click copies it."
            keys={s.colorHotkey}
            state={ctx.shortcuts?.color}
            extra={
              s.colorHotkey !== DEFAULT_COLOR_HOTKEY ? (
                <button className="btn sm ghost" onClick={() => ctx.apply(api.setColorHotkey(DEFAULT_COLOR_HOTKEY))}>
                  Use Win ⇧ C
                </button>
              ) : null
            }
            {...bound(ctx, "color", api.setColorHotkey)}
          />
          {s.colorHotkey === DEFAULT_COLOR_HOTKEY && (
            <div className="set compact">
              <div className="tx">
                <em>PowerToys Color Picker uses these keys too: turn it off there, or choose others.</em>
              </div>
            </div>
          )}
          <Row label="Copy on pick" help="Put the colour on the clipboard as soon as it is picked.">
            <Switch on={s.colorAutoCopy} label="Copy on pick" onChange={(on) => ctx.apply(api.setColorOptions(s.colorFormat, on))} />
          </Row>
        </Panel>
      </Group>

      <Group title="Format">
        <Panel>
          <Row label="Default format" help="What gets copied. The launcher's colour view shows all of them.">
            <Seg
              wrap
              value={s.colorFormat}
              label="Format"
              options={FORMATS}
              onChange={(f) => ctx.apply(api.setColorOptions(f, s.colorAutoCopy))}
            />
          </Row>
          <div className="extra">
            <div className="cprev">
              <span className="big" style={{ background: sample }} />
              <div>
                <div className="val">{shown}</div>
                <div className="sub">Copied like this{recent[0] ? " · your latest pick" : " · sample colour"}</div>
              </div>
            </div>
          </div>
          <Row label="Recent picks" help={`${recent.length} kept for the flyout and the colour view.`}>
            <button
              className="btn sm ghost"
              disabled={recent.length === 0}
              onClick={() => void api.clearColorHistory().then(setRecent, ctx.fail)}
            >
              Clear now
            </button>
          </Row>
        </Panel>
      </Group>
    </Page>
  );
}

const STEPS = [5, 10, 20].map((n) => ({ id: n, label: `${n}%` }));

export function Brightness({ ctx }: { ctx: Ctx }) {
  const { settings: s } = ctx;
  const { monitors, error, setOne, drag, reload } = useMonitors();
  return (
    <Page title="Brightness" blurb="Control external monitors from Wisp, without their buttons.">
      <Group title="Monitors" aside="Detected over DDC/CI, or the built-in panel">
        <Panel>
          {monitors === null && <Row compact label="Looking for monitors…" />}
          {monitors?.length === 0 && <Row compact label="No monitors found" />}
          {monitors?.map((m) => (
            <Row
              key={m.id}
              className={`mon-set${m.supported ? "" : " off"}`}
              icon={MonitorIcon}
              cat={m.supported ? "c-bright" : ""}
              label={
                <>
                  {m.name}
                  {!m.supported && <span className="badge warn">DDC/CI off</span>}
                </>
              }
              help={
                m.supported
                  ? m.kind === "internal"
                    ? "Built-in panel"
                    : "External monitor · DDC/CI"
                  : "Turn DDC/CI on in the monitor's own menu to control it from here."
              }
            >
              {m.supported ? (
                <>
                  <Slider value={percent(m)} label={`${m.name} brightness`} onChange={(v) => setOne(m, v)} onDrag={(on) => drag(m.id, on)} />
                  <span className="pct">{percent(m)}%</span>
                </>
              ) : (
                <button className="btn sm ghost" onClick={reload}>
                  Rescan
                </button>
              )}
            </Row>
          ))}
          {error && <Row compact label="Could not read the monitors" problem={error} />}
        </Panel>
      </Group>

      <Group title="Behaviour">
        <Panel>
          <Row label="Link all monitors" help="One slider in the flyout moves them together. You can still turn it off there.">
            <Switch on={s.brightnessLinked} label="Link all monitors" onChange={(on) => ctx.apply(api.setBrightnessOptions(on, s.brightnessStep))} />
          </Row>
          <ShortcutRow
            label="Brighter"
            help="Raises every monitor by the step below."
            keys={s.brightnessUpHotkey}
            state={ctx.shortcuts?.brightnessUp}
            clearable
            {...bound(ctx, "bright-up", (k) => api.setBrightnessHotkey(true, k))}
          />
          <ShortcutRow
            label="Dimmer"
            keys={s.brightnessDownHotkey}
            state={ctx.shortcuts?.brightnessDown}
            clearable
            {...bound(ctx, "bright-down", (k) => api.setBrightnessHotkey(false, k))}
          />
          <Row label="Step" help="How far one press of those shortcuts moves.">
            <Select
              value={s.brightnessStep}
              label="Step"
              options={STEPS.some((o) => o.id === s.brightnessStep) ? STEPS : [...STEPS, { id: s.brightnessStep, label: `${s.brightnessStep}%` }]}
              onChange={(n) => ctx.apply(api.setBrightnessOptions(s.brightnessLinked, n))}
            />
          </Row>
        </Panel>
      </Group>
    </Page>
  );
}

const LAUNCHER_KEYS = SCOPES.map((sc) => ({
  ...sc,
  icon: { all: AsteriskIcon, apps: SquaresFourIcon, files: FileIcon, commands: PowerIcon, color: EyedropperIcon }[sc.id],
}));

export function Shortcuts({ ctx }: { ctx: Ctx }) {
  const { settings: s } = ctx;
  return (
    <Page title="Shortcuts" blurb="Everything you can press, in one place.">
      <Group title="Anywhere">
        <Panel>
          <ShortcutRow compact ghost icon={MagnifyingGlassIcon} label="Open the launcher" keys={s.hotkey} state={ctx.shortcuts?.launcher} {...bound(ctx, "launcher", api.setHotkey)} />
          <ShortcutRow compact ghost icon={EyedropperIcon} cat="c-color" label="Pick a colour" keys={s.colorHotkey} state={ctx.shortcuts?.color} {...bound(ctx, "color", api.setColorHotkey)} />
          <ShortcutRow compact ghost icon={SunIcon} cat="c-bright" label="Brighter" keys={s.brightnessUpHotkey} state={ctx.shortcuts?.brightnessUp} clearable {...bound(ctx, "bright-up", (k) => api.setBrightnessHotkey(true, k))} />
          <ShortcutRow compact ghost icon={SunDimIcon} cat="c-bright" label="Dimmer" keys={s.brightnessDownHotkey} state={ctx.shortcuts?.brightnessDown} clearable {...bound(ctx, "bright-down", (k) => api.setBrightnessHotkey(false, k))} />
        </Panel>
      </Group>

      <Group title="In the launcher" aside="Alt plus a letter opens a tool">
        <Panel>
          {LAUNCHER_KEYS.map((sc) => (
            <Row key={sc.id} compact icon={sc.icon} cat={`c-${sc.cat}`} label={sc.label}>
              <Keys keys={["Alt", sc.key]} />
            </Row>
          ))}
          <Row compact icon={ArrowElbowDownRightIcon} label="Tab" help="Completes a command that takes an argument; otherwise moves to the next tool.">
            <Keys keys={["Tab"]} />
            <span className="fixed">Fixed</span>
          </Row>
        </Panel>
      </Group>
    </Page>
  );
}

export function About({ ctx }: { ctx: Ctx }) {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [armed, setArmed] = useState(false);
  const [copied, setCopied] = useState(false);
  const index = useIndexStatus(true);
  const update = useUpdate();
  /** null before the first manual check, then what it found. */
  const [checked, setChecked] = useState<"checking" | "latest" | null>(null);
  useEffect(() => void api.appInfo().then(setInfo, () => {}), []);
  const checkNow = () => {
    setChecked("checking");
    update.setProblem(null);
    api.updateCheck().then(
      (u) => {
        update.setAvailable(u);
        setChecked(u ? null : "latest");
      },
      (e) => {
        setChecked(null);
        update.setProblem(String(e));
      },
    );
  };
  const updateHelp = update.available
    ? `Wisp ${update.available.version} is ready to install. Wisp restarts when it's done.`
    : checked === "latest"
      ? "You have the latest version."
      : checked === "checking"
        ? "Checking…"
        : "Looks for a new release on GitHub.";
  const diagnostics = () =>
    [
      `Wisp ${info?.version ?? "?"}`,
      `Files backend: ${ctx.settings.filesBackend} (answering: ${index?.backend ?? "?"}, ${index?.files ?? "?"} entries)`,
      `Whole-drive index: ${ctx.settings.fullDriveIndex ? "on" : "off"}`,
      `Launcher shortcut: ${ctx.shortcuts ? JSON.stringify(ctx.shortcuts.launcher) : "?"}`,
      `Colour shortcut: ${ctx.shortcuts ? JSON.stringify(ctx.shortcuts.color) : "?"}`,
    ].join("\n");
  return (
    <Page title="About" blurb="Wisp is a small launcher and toolkit for Windows 11.">
      <Group title="Wisp">
        <Panel className="about">
          <span className="app">
            <img src={appIcon} alt="" />
          </span>
          <div style={{ flex: 1 }}>
            <h2>Wisp</h2>
            <p>
              Version {info?.version ?? "…"} · Installed in <span className="path" style={{ fontSize: 12 }}>{info?.installDir}</span>
            </p>
            <div className="btns">
              <button className="btn" onClick={() => void api.openRepository()}>
                <GithubLogoIcon />
                GitHub
              </button>
            </div>
          </div>
        </Panel>
      </Group>

      <Group title="Updates">
        <Panel>
          <Row compact label={update.available ? "Update available" : "Check for updates"} help={updateHelp} problem={update.problem ?? undefined}>
            {update.available ? (
              <button className="btn sm primary" disabled={update.installing} onClick={update.install}>
                <ArrowCircleUpIcon />
                {update.installing ? "Updating…" : `Update to v${update.available.version}`}
              </button>
            ) : (
              <button className="btn sm" disabled={checked === "checking"} onClick={checkNow}>
                <ArrowsClockwiseIcon />
                Check for updates
              </button>
            )}
          </Row>
          <Row compact label="Check automatically" help="On startup and every 6 hours.">
            <Switch
              on={ctx.settings.autoUpdate}
              label="Check for updates automatically"
              onChange={(on) => ctx.apply(api.setAutoUpdate(on))}
            />
          </Row>
        </Panel>
      </Group>

      <Group title="Support">
        <Panel>
          <Row compact label="Copy diagnostics" help="Version, backend and shortcut state. No file names.">
            <button
              className="btn sm"
              onClick={() =>
                void api.copyText(diagnostics()).then(() => {
                  setCopied(true);
                  setTimeout(() => setCopied(false), 1800);
                }, ctx.fail)
              }
            >
              <CopyIcon />
              {copied ? "Copied" : "Copy"}
            </button>
          </Row>
          <Row compact label="Reset all settings" help="Puts every option back to its default. Your recent picks are kept.">
            {armed ? (
              <>
                <button className="btn sm ghost" onClick={() => setArmed(false)}>
                  Cancel
                </button>
                <button
                  className="btn sm danger"
                  onClick={() => {
                    setArmed(false);
                    ctx.apply(api.resetSettings());
                    ctx.refreshShortcuts();
                  }}
                >
                  Reset now
                </button>
              </>
            ) : (
              <button className="btn sm danger" onClick={() => setArmed(true)}>
                Reset…
              </button>
            )}
          </Row>
        </Panel>
      </Group>

      <Group title="Made with">
        <Panel className="credits">
          <b>Tauri</b> and React · <b>Everything</b> by voidtools · <b>Phosphor</b> icons (MIT) · <b>Inter</b> and{" "}
          <b>JetBrains Mono</b> (SIL OFL)
        </Panel>
      </Group>
    </Page>
  );
}
