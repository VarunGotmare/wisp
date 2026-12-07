import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatHotkey, hotkeyFromEvent } from "../lib/hotkey";
import type { Settings } from "../lib/types";

interface Props {
  onClose: () => void;
}

/** Minimal settings view: currently just the global hotkey. */
export function SettingsPanel({ onClose }: Props) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [recording, setRecording] = useState(false);
  const [status, setStatus] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    api.getSettings().then(setSettings, (e) => setStatus({ ok: false, text: String(e) }));
  }, []);

  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecording(false);
        return;
      }
      const hotkey = hotkeyFromEvent(e);
      if (!hotkey) return;
      setRecording(false);
      api.setHotkey(hotkey).then(
        (s) => {
          setSettings(s);
          setStatus({ ok: true, text: `Saved. Press ${formatHotkey(s.hotkey).join(" + ")} to open Kit.` });
        },
        (err) => setStatus({ ok: false, text: String(err) }),
      );
    };
    // Capture phase so the launcher's own key handling never sees these.
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording]);

  return (
    <section className="kit-settings" aria-label="Settings">
      <header className="kit-settings__header">
        <h1>Settings</h1>
        <button className="kit-button kit-button--ghost" onClick={onClose}>
          Back <kbd>Esc</kbd>
        </button>
      </header>

      <div className="kit-settings__row">
        <div>
          <div className="kit-settings__label">Launcher hotkey</div>
          <div className="kit-settings__hint">Opens and closes Kit from anywhere.</div>
        </div>
        <div className="kit-settings__control">
          {recording ? (
            <span className="kit-settings__recording">Press a shortcut… (Esc to cancel)</span>
          ) : (
            <span className="kit-settings__keys">
              {settings && formatHotkey(settings.hotkey).map((k) => <kbd key={k}>{k}</kbd>)}
            </span>
          )}
          <button
            className="kit-button"
            onClick={() => {
              setStatus(null);
              setRecording(true);
            }}
            disabled={recording || !settings}
          >
            Change
          </button>
        </div>
      </div>

      {status && (
        <p className={`kit-settings__status${status.ok ? "" : " kit-settings__status--error"}`}>
          {status.text}
        </p>
      )}
    </section>
  );
}
