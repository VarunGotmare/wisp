// The colour view: swatch, editor, contrast, formats and pick history. All the
// colour maths is in src-tauri/src/color.rs.
import { EyedropperIcon } from "@phosphor-icons/react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { ColorFormat, ColorInfo, Picked } from "../lib/types";
import { Footer } from "./Footer";

/** Shown before anything has been picked. */
const FALLBACK = "#6FD69A";

type Channel = "Hue" | "Saturation" | "Lightness";
const CHANNELS: { name: Channel; index: 0 | 1 | 2; step: number }[] = [
  { name: "Hue", index: 0, step: 5 },
  { name: "Saturation", index: 1, step: 0.05 },
  { name: "Lightness", index: 2, step: 0.05 },
];

/** WCAG 2 grade for normal-size text. */
function grade(ratio: number) {
  if (ratio >= 7) return "AAA";
  if (ratio >= 4.5) return "AA";
  return ratio >= 3 ? "AA large" : "Fail";
}

interface Props {
  /** The colour typed in the search field, if any. */
  typed: ColorInfo | null;
  /** Something is typed that is not a colour. */
  invalid: boolean;
  picked: Picked | null;
  /** Clears the field so the editor or history takes over from typed text. */
  onTyped: () => void;
}

export function ColorView({ typed, invalid, picked, onTyped }: Props) {
  const [chosen, setChosen] = useState<ColorInfo | null>(null);
  const [history, setHistory] = useState<string[]>([]);
  const [selected, setSelected] = useState(0);
  const [format, setFormat] = useState<ColorFormat>("hex");
  const [toast, setToast] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const info = typed ?? chosen;
  const fail = (e: unknown) => setError(String(e));

  const show = useCallback((hex: string) => {
    api.colorInfo(hex).then((i) => i && setChosen(i), fail);
  }, []);

  useEffect(() => {
    api.getSettings().then((s) => {
      setFormat(s.colorFormat);
      // Rows are in the order of this list.
      setSelected(["hex", "rgb", "hsl", "hsv", "oklch", "cmyk", "css", "xaml"].indexOf(s.colorFormat));
    }, fail);
  }, []);

  useEffect(() => {
    api.colorHistory().then((list) => {
      setHistory(list);
      show(picked?.hex ?? list[0] ?? FALLBACK);
    }, fail);
    if (!picked?.copied) return;
    setToast(`Copied ${picked.copied}`);
    const timer = setTimeout(() => setToast(null), 2200);
    return () => clearTimeout(timer);
  }, [picked, show]);

  const choose = (hex: string) => {
    onTyped();
    show(hex);
  };

  const nudge = useCallback(
    (index: 0 | 1 | 2, delta: number) => {
      if (!info) return;
      const hsl: [number, number, number] = [...info.hsl];
      hsl[index] += delta;
      api.colorFromHsl(...hsl).then((next) => {
        onTyped();
        setChosen(next);
      }, fail);
    },
    [info, onTyped],
  );

  const copy = useCallback(
    (i: number) => {
      const entry = info?.formats[i];
      if (info && entry) api.copyColor(info.hex, entry.id).catch(fail);
    },
    [info],
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const count = info?.formats.length ?? 0;
      if (!count) return;
      const arrow = { ArrowUp: -1, ArrowDown: 1, ArrowLeft: -1, ArrowRight: 1 }[e.key];
      if (e.altKey && arrow) {
        // Alt: up/down lightness, left/right hue, with Shift saturation.
        if (e.key === "ArrowUp" || e.key === "ArrowDown") nudge(2, -arrow * 0.05);
        else if (e.shiftKey) nudge(1, arrow * 0.05);
        else nudge(0, arrow * 5);
      } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
        setSelected((s) => (s + arrow! + count) % count);
      } else if (e.key === "Enter") {
        if (!e.repeat) {
          if (e.ctrlKey) api.pickColor().catch(fail);
          else copy(selected);
        }
      } else if (e.altKey && /^Digit[1-8]$/.test(e.code)) {
        if (!e.repeat) copy(Number(e.code.slice(5)) - 1);
      } else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [info, selected, nudge, copy]);

  if (!info) return null;
  const onSwatch = info.contrastBlack >= info.contrastWhite ? "#000000" : "#ffffff";
  const shown = [`${Math.round(info.hsl[0])}°`, `${Math.round(info.hsl[1] * 100)}%`, `${Math.round(info.hsl[2] * 100)}%`];

  return (
    <>
      <section className="wisp-color" aria-label="Colour">
        <div className="wisp-color__side">
          <div className="wisp-color__swatch" style={{ background: info.hex, color: onSwatch }}>
            {info.hex}
            <small>{invalid ? "Not a colour yet" : typed ? "Typed" : ""}</small>
          </div>

          <div className="wisp-color__ramp" aria-label="Shades and tints">
            {info.ramp.map((hex, i) => (
              <button
                key={`${hex}-${i}`}
                type="button"
                tabIndex={-1}
                title={hex}
                aria-label={hex}
                className={i === 4 ? "is-current" : undefined}
                style={{ background: hex }}
                onClick={() => choose(hex)}
              />
            ))}
          </div>

          <div className="wisp-color__panel">
            {CHANNELS.map((c) => (
              <div key={c.name} className="wisp-color__nudge">
                <span>{c.name}</span>
                <button type="button" tabIndex={-1} className="wisp-color__step" aria-label={`Less ${c.name}`} onClick={() => nudge(c.index, -c.step)}>
                  −
                </button>
                <output>{shown[c.index]}</output>
                <button type="button" tabIndex={-1} className="wisp-color__step" aria-label={`More ${c.name}`} onClick={() => nudge(c.index, c.step)}>
                  +
                </button>
              </div>
            ))}
          </div>

          <div className="wisp-color__panel">
            {(
              [
                ["On white", "#ffffff", info.contrastWhite],
                ["On black", "#000000", info.contrastBlack],
              ] as const
            ).map(([label, background, ratio]) => (
              <div key={label} className="wisp-color__contrast">
                <span className="wisp-color__sample" style={{ background, color: info.hex }}>
                  Aa
                </span>
                <span>{label}</span>
                <b>{ratio.toFixed(2)}:1</b>
                <span className={`wisp-color__grade${ratio >= 4.5 ? " is-pass" : ""}`}>{grade(ratio)}</span>
              </div>
            ))}
          </div>
        </div>

        <ul className="wisp-color__formats" role="listbox" aria-label="Formats">
          {info.formats.map((f, i) => (
            <li
              key={f.id}
              role="option"
              aria-selected={i === selected}
              className={`wisp-format${i === selected ? " is-selected" : ""}`}
              onMouseMove={() => i !== selected && setSelected(i)}
              onClick={(e) => e.detail > 1 || copy(i)}
            >
              <span className="wisp-format__label">{f.label}</span>
              <span className="wisp-format__value">{f.value}</span>
              {f.id === format && <span className="wisp-badge">Default</span>}
              <kbd>↵</kbd>
            </li>
          ))}
        </ul>

        <div className="wisp-color__history">
          <span>History</span>
          {history.map((hex) => (
            <button
              key={hex}
              type="button"
              tabIndex={-1}
              title={hex}
              aria-label={hex}
              className={`wisp-color__chip${hex === info.hex ? " is-current" : ""}`}
              style={{ background: hex }}
              onClick={() => choose(hex)}
            />
          ))}
          {!history.length && <span>Nothing picked yet</span>}
          <span className="wisp-footer__spacer" />
          {history.length > 0 && (
            <button type="button" tabIndex={-1} className="wisp-color__action" onClick={() => api.clearColorHistory().then(setHistory, fail)}>
              Clear
            </button>
          )}
          <button type="button" tabIndex={-1} className="wisp-button wisp-color__pick" onClick={() => api.pickColor().catch(fail)}>
            <EyedropperIcon size={14} aria-hidden="true" />
            Pick
          </button>
        </div>

        {toast && (
          <div className="wisp-toast" role="status">
            {toast}
          </div>
        )}
      </section>
      <Footer
        status={`Colour ${info.hex}`}
        hints={[
          { keys: ["↵"], label: "Copy" },
          { keys: ["↑", "↓"], label: "Format" },
          { keys: ["Alt", "←→↑↓"], label: "Adjust" },
          { keys: ["Ctrl", "↵"], label: "Pick" },
          { keys: ["Esc"], label: "Back" },
        ]}
        confirm={null}
        error={error}
      />
    </>
  );
}
