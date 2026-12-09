// Temporary brightness sliders, reached by typing "brightness" until the tray
// flyout exists. All monitor access is in src-tauri/src/brightness.
import { SunIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import { api, onBrightnessChanged } from "../lib/api";
import type { Monitor } from "../lib/types";

const percent = (m: Monitor) => Math.round(((m.value - m.min) / Math.max(1, m.max - m.min)) * 100);

interface Props {
  onClose: () => void;
}

export function BrightnessView({ onClose }: Props) {
  const [monitors, setMonitors] = useState<Monitor[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Ids being dragged: the backend's echo must not move their thumb. */
  const dragging = useRef(new Set<string>());

  useEffect(() => {
    api.brightnessList().then(setMonitors, (e) => setError(String(e)));
    const sub = onBrightnessChanged((next) =>
      setMonitors((old) =>
        next.map((m) => {
          const mine = dragging.current.has(m.id) && old?.find((o) => o.id === m.id);
          return mine || m;
        }),
      ),
    );
    return () => void sub.then((unlisten) => unlisten());
  }, []);

  const change = (m: Monitor, value: number) => {
    setMonitors((all) => all?.map((o) => (o.id === m.id ? { ...o, value } : o)) ?? null);
    api.brightnessSet(m.id, value).catch((e) => setError(String(e)));
  };

  const drag = (id: string, on: boolean) => (on ? dragging.current.add(id) : dragging.current.delete(id));
  const usable = monitors?.filter((m) => m.supported) ?? [];
  const all = usable.length
    ? Math.round(usable.reduce((sum, m) => sum + percent(m), 0) / usable.length)
    : 0;

  return (
    <section className="kit-settings">
      <header className="kit-settings__header">
        <h1>
          <SunIcon size={16} /> Brightness
        </h1>
        <button className="kit-button" onClick={onClose}>
          Back
        </button>
      </header>

      {monitors === null && !error && <p className="kit-settings__status">Looking for monitors…</p>}
      {monitors?.length === 0 && <p className="kit-settings__status">No monitors found.</p>}

      {usable.length > 1 && (
        <div className="kit-settings__row">
          <div className="kit-settings__label">All monitors</div>
          <Slider
            label="All monitors"
            min={0}
            max={100}
            value={all}
            onChange={(v) => {
              setMonitors((list) =>
                list?.map((m) =>
                  m.supported ? { ...m, value: m.min + Math.round(((m.max - m.min) * v) / 100) } : m,
                ) ?? null,
              );
              api.brightnessSetAll(v).catch((e) => setError(String(e)));
            }}
          />
        </div>
      )}

      {monitors?.map((m) => (
        <div className="kit-settings__row" key={m.id}>
          <div>
            <div className="kit-settings__label">{m.name}</div>
            <div className="kit-settings__hint">
              {m.supported
                ? m.kind === "internal"
                  ? "Built-in panel"
                  : "External · DDC/CI"
                : "No brightness control: turn on DDC/CI in the monitor's menu"}
            </div>
          </div>
          <Slider
            label={m.name}
            min={m.min}
            max={m.max}
            value={m.value}
            disabled={!m.supported}
            display={m.supported ? `${percent(m)}%` : "n/a"}
            onChange={(v) => change(m, v)}
            onDrag={(on) => drag(m.id, on)}
          />
        </div>
      ))}

      {error && <p className="kit-settings__status kit-settings__status--error">{error}</p>}
    </section>
  );
}

interface SliderProps {
  label: string;
  min: number;
  max: number;
  value: number;
  disabled?: boolean;
  display?: string;
  onChange: (value: number) => void;
  onDrag?: (on: boolean) => void;
}

function Slider({ label, min, max, value, disabled, display, onChange, onDrag }: SliderProps) {
  return (
    <div className="kit-settings__control">
      <input
        type="range"
        className="kit-range"
        aria-label={`${label} brightness`}
        min={min}
        max={max}
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(Number(e.target.value))}
        onPointerDown={() => onDrag?.(true)}
        onPointerUp={() => onDrag?.(false)}
        onBlur={() => onDrag?.(false)}
      />
      <span className="kit-range__value">{display ?? `${value}%`}</span>
    </div>
  );
}
