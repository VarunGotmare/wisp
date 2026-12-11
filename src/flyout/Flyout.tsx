// The tray flyout: what a left click on Wisp's tray icon opens (layout A in
// design/tray-flyout.html). Nothing here polls; everything refreshes when the
// window is shown, and monitors arrive as events.
import {
  CheckCircleIcon,
  ClipboardTextIcon,
  CoffeeIcon,
  EyedropperIcon,
  GearSixIcon,
  LinkSimpleBreakIcon,
  LinkSimpleIcon,
  MagnifyingGlassIcon,
  MonitorIcon,
  PlusIcon,
  PowerIcon,
  SunDimIcon,
  SunIcon,
} from "@phosphor-icons/react";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { WispMark } from "../components/WispMark";
import { api } from "../lib/api";
import { averagePercent, percent } from "../lib/brightness";
import { formatHotkey } from "../lib/hotkey";
import { tracePaint, traceMark } from "../lib/trace";
import { useMonitors } from "../lib/useMonitors";
import { useSettings } from "../lib/useSettings";
import type { ColorInfo, IndexStatus, Monitor } from "../lib/types";

const SWATCHES = 7;

export default function Flyout() {
  const [settings] = useSettings();
  const { monitors, error, setOne, setAll, drag, reload } = useMonitors();
  const [problem, setProblem] = useState<string | null>(null);
  const [recent, setRecent] = useState<string[]>([]);
  const [chosen, setChosen] = useState<string | null>(null);
  const [info, setInfo] = useState<ColorInfo | null>(null);
  /** What the last click on a swatch put on the clipboard. */
  const [copied, setCopied] = useState<string | null>(null);
  const [index, setIndex] = useState<IndexStatus | null>(null);
  const [version, setVersion] = useState("");
  const shell = useRef<HTMLDivElement>(null);
  /** HDR on/off by monitor id, only for monitors that support it. */
  const [hdr, setHdr] = useState<Record<string, boolean>>({});

  const toggleHdr = (id: string, on: boolean) => {
    setHdr((h) => ({ ...h, [id]: on }));
    api.hdrSet(id, on).then(
      () => setProblem(null),
      (e) => {
        setHdr((h) => ({ ...h, [id]: !on }));
        setProblem(String(e));
      },
    );
  };

  const refresh = useCallback(() => {
    api.colorHistory().then((list) => {
      setRecent(list.slice(0, SWATCHES));
      setChosen(null);
      setCopied(null);
    }, () => {});
    api.indexStatus().then(setIndex, () => {});
    reload();
    api.hdrList().then(
      (list) => setHdr(Object.fromEntries(list.map((h) => [h.id, h.enabled]))),
      () => setHdr({}),
    );
  }, [reload]);

  useEffect(() => {
    refresh();
    api.appInfo().then((i) => setVersion(i.version), () => {});
    const shown = listen("flyout://shown", () => {
      traceMark("flyout", "page got the event");
      tracePaint("flyout");
      refresh();
    });
    return () => void shown.then((unlisten) => unlisten());
  }, [refresh]);

  // Esc closes it; so does clicking elsewhere (the window handles that).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") api.flyoutHide();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // The window is exactly the card: its native backdrop is clipped to the same
  // rounded rectangle.
  useLayoutEffect(() => {
    const el = shell.current;
    if (!el) return;
    const ro = new ResizeObserver(() => void api.flyoutFit(el.getBoundingClientRect().height).catch(() => {}));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const shownHex = chosen ?? recent[0] ?? null;
  useEffect(() => {
    if (!shownHex) return setInfo(null);
    let stale = false;
    api.colorInfo(shownHex).then((i) => !stale && setInfo(i), () => {});
    return () => {
      stale = true;
    };
  }, [shownHex]);

  const copy = (hex: string) => {
    setChosen(hex);
    api.copyColorText(hex).then(setCopied, () => setCopied(null));
  };

  const usable = monitors?.filter((m) => m.supported) ?? [];
  const canLink = usable.length > 1;
  const linked = canLink && (settings?.brightnessLinked ?? false);
  const setLinked = (on: boolean) =>
    settings &&
    api.setBrightnessOptions(on, settings.brightnessStep).then(
      () => setProblem(null),
      (e) => setProblem(String(e)),
    );

  const launcherKeys = settings ? formatHotkey(settings.hotkey) : [];
  const pickKeys = settings ? formatHotkey(settings.colorHotkey) : [];
  const rgb = info?.formats.find((f) => f.id === "rgb")?.value;

  return (
    <div ref={shell} className="flyout glass" aria-label="Wisp quick tools">
      <div className="fo-body">
      <div className="fo-head">
        <span className="mark">
          <WispMark />
        </span>
        <span className="name">Wisp</span>
        <span className="meta">
          <span className={`dot${index?.problem || index?.indexing ? " busy" : ""}`} />
          {index?.problem ? "Index problem" : index?.indexing ? "Indexing" : "Index ready"}
        </span>
        <span className="sp" />
        <button className="icon-btn" title="Settings" aria-label="Settings" onClick={() => api.openSettings()}>
          <GearSixIcon />
        </button>
      </div>

      <button className="open-pill" onClick={() => api.openLauncher()}>
        <MagnifyingGlassIcon />
        <span>Open launcher</span>
        <span className="keys" style={{ flex: "none" }}>
          {launcherKeys.map((k) => (
            <kbd key={k}>{k}</kbd>
          ))}
        </span>
      </button>

      <div className="card" aria-label="Colour picker">
        <div className="card-h">
          <span className="well c-color">
            <EyedropperIcon />
          </span>
          <span className="t">Colour picker</span>
          <span className="sp" />
          <span className="keys">
            {pickKeys.map((k) => (
              <kbd key={k}>{k}</kbd>
            ))}
          </span>
          <button className="btn primary sm" onClick={() => api.pickColor()}>
            <EyedropperIcon />
            Pick
          </button>
        </div>
        <div className="swatches" role="group" aria-label="Recent picks">
          {Array.from({ length: SWATCHES }, (_, i) => {
            const hex = recent[i];
            return hex ? (
              <button
                key={hex}
                className="sw"
                style={{ "--s": hex } as React.CSSProperties}
                aria-pressed={hex === shownHex}
                aria-label={`Copy ${hex}`}
                title={`Copy ${hex}`}
                onClick={() => copy(hex)}
              />
            ) : (
              <span key={`empty-${i}`} className="sw empty" aria-hidden="true" />
            );
          })}
        </div>
        {shownHex ? (
          <div className="pick-line">
            <span className="hex">{shownHex}</span>
            <span className="alt">{rgb ?? ""}</span>
            {copied && (
              <span className="copied">
                <CheckCircleIcon weight="fill" />
                Copied
              </span>
            )}
          </div>
        ) : (
          <div className="hint-line">Pick a colour from the screen; your recent picks show up here.</div>
        )}
      </div>

      <div className="tiles3" aria-label="More tools">
        <button className="tile soon c-clip" disabled>
          <ClipboardTextIcon />
          <b>Clipboard</b>
          <span className="badge">Soon</span>
        </button>
        <button className="tile soon" disabled>
          <CoffeeIcon />
          <b>Keep awake</b>
          <span className="badge">Soon</span>
        </button>
        <button className="tile add" disabled>
          <PlusIcon />
          <b>More tools</b>
        </button>
      </div>

      <div className="card" aria-label="Brightness">
        <div className="card-h">
          <span className="well c-bright">
            <SunIcon />
          </span>
          <span className="t">Brightness</span>
          <span className="sp" />
          {canLink && (
            <span className={`link${linked ? " on" : ""}`}>
              {linked ? <LinkSimpleIcon /> : <LinkSimpleBreakIcon />}
              Link all
              <button
                className="switch sm"
                role="switch"
                aria-checked={linked}
                aria-label="Link all monitors"
                onClick={() => setLinked(!linked)}
              />
            </span>
          )}
        </div>
        <div className="mons">
          {monitors === null && <div className="hint-line">Looking for monitors…</div>}
          {monitors?.length === 0 && <div className="hint-line">No monitors found.</div>}
          {(problem ?? error) && <div className="hint-line err">{problem ?? error}</div>}
          {/* Both layouts stay mounted; Link all folds one away and unfolds the other. */}
          <Fold open={!linked}>
            {monitors?.map((m, i) => (
              <Monitor
                key={m.id}
                name={m.name}
                note={noteFor(m, i)}
                value={percent(m)}
                disabled={!m.supported}
                hdr={hdr[m.id]}
                onHdr={(on) => toggleHdr(m.id, on)}
                onChange={(v) => setOne(m, v)}
                onDrag={(on) => drag(m.id, on)}
              />
            ))}
          </Fold>
          {canLink && (
            <Fold open={linked}>
              <Monitor
                name="All monitors"
                note={`${usable.length} linked`}
                value={averagePercent(monitors ?? [])}
                onChange={setAll}
              />
            </Fold>
          )}
        </div>
      </div>

      <div className="fo-foot">
        <button className="btn ghost" onClick={() => api.openSettings()}>
          <GearSixIcon />
          Settings
        </button>
        <span className="sp" />
        <span className="ver">{version && `Wisp ${version}`}</span>
        <button className="icon-btn" title="Quit Wisp" aria-label="Quit Wisp" onClick={() => api.quit()}>
          <PowerIcon />
        </button>
      </div>
      </div>
    </div>
  );
}

const noteFor = (m: Monitor, i: number) =>
  !m.supported ? "No control" : m.kind === "internal" ? "Built-in" : i === 0 ? "Primary" : "External";

/** Collapses to nothing (height and opacity ease) and stays out of the tab order. */
function Fold({ open, children }: { open: boolean; children: React.ReactNode }) {
  return (
    <div className="fold" data-open={open} inert={!open}>
      <div className="fold-inner">{children}</div>
    </div>
  );
}

interface MonitorProps {
  name: string;
  note: string;
  value: number;
  disabled?: boolean;
  onChange: (pct: number) => void;
  onDrag?: (on: boolean) => void;
  /** HDR on or off; leave out when the monitor has no HDR. */
  hdr?: boolean;
  onHdr?: (on: boolean) => void;
}

/** One "Quick settings" slider: sun, thin track with a round thumb, value. */
function Monitor({ name, note, value, disabled, hdr, onHdr, onChange, onDrag }: MonitorProps) {
  // While dragging, the fill and thumb follow the pointer with no easing.
  const [dragging, setDragging] = useState(false);
  const hold = (on: boolean) => {
    setDragging(on);
    onDrag?.(on);
  };
  return (
    <div className="mon">
      <div className="mon-h">
        <MonitorIcon />
        <b>{name}</b>
        <em>{note}</em>
        {hdr !== undefined && (
          <span className={`hdr${hdr ? " on" : ""}`}>
            HDR
            <button
              className="switch sm"
              role="switch"
              aria-checked={hdr}
              aria-label={`${name} HDR`}
              onClick={() => onHdr?.(!hdr)}
            />
          </span>
        )}
      </div>
      <div className="qs-row">
        <SunDimIcon className="qs-sun" />
        <div className={`qs${dragging ? " dragging" : ""}`} style={{ "--v": value } as React.CSSProperties}>
          <div className="fill" />
          <div className="thumb" />
          <input
            type="range"
            min={0}
            max={100}
            value={value}
            disabled={disabled}
            aria-label={`${name} brightness`}
            onChange={(e) => onChange(Number(e.target.value))}
            onPointerDown={() => hold(true)}
            onPointerUp={() => hold(false)}
            onPointerCancel={() => hold(false)}
            onBlur={() => hold(false)}
          />
        </div>
        <span className="pct">{disabled ? "n/a" : `${value}%`}</span>
      </div>
    </div>
  );
}
