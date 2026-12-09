import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatHotkey, hotkeyFromEvent } from "../lib/hotkey";
import { describeIndex, useIndexStatus } from "../lib/indexStatus";
import type { ColorFormat, FilesBackend, Settings, ShortcutState, ShortcutStatuses } from "../lib/types";
import { KitMark } from "./KitMark";

const BACKENDS: { id: FilesBackend; label: string }[] = [
  { id: "auto", label: "Auto" },
  { id: "everything", label: "Everything" },
  { id: "kit", label: "Kit index" },
];

const FORMATS: [ColorFormat, string][] = [
  ["hex", "HEX"],
  ["rgb", "RGB"],
  ["hsl", "HSL"],
  ["hsv", "HSV"],
  ["oklch", "OKLCH"],
  ["cmyk", "CMYK"],
  ["css", "CSS var"],
  ["xaml", "XAML"],
];

const DEFAULT_COLOR_HOTKEY = "Super+Shift+KeyC";

const describeShortcut = (s: ShortcutState) =>
  s.state === "active" ? "Active" : s.state === "hook" ? "Active (keyboard hook)" : `Not working: ${s.error}`;

interface Props {
  onClose: () => void;
}

/** Minimal settings view: shortcuts, the colour picker and file search. */
export function SettingsPanel({ onClose }: Props) {
  const [settings, setSettings] = useState<Settings | null>(null);
  /** Which shortcut is being recorded. */
  const [recording, setRecording] = useState<"launcher" | "color" | null>(null);
  const [shortcuts, setShortcuts] = useState<ShortcutStatuses | null>(null);
  const [status, setStatus] = useState<{ ok: boolean; text: string } | null>(null);

  const index = useIndexStatus(true);

  const refreshShortcuts = () => api.shortcutStatus().then(setShortcuts, () => {});

  useEffect(() => {
    api.getSettings().then(setSettings, (e) => setStatus({ ok: false, text: String(e) }));
    refreshShortcuts();
  }, []);

  const saveShortcut = (color: boolean, hotkey: string) =>
    (color ? api.setColorHotkey(hotkey) : api.setHotkey(hotkey)).then(
      (s) => {
        setSettings(s);
        refreshShortcuts();
        const keys = formatHotkey(color ? s.colorHotkey : s.hotkey).join(" + ");
        setStatus({ ok: true, text: `Saved. Press ${keys} to ${color ? "pick a colour" : "open Kit"}.` });
      },
      (err) => {
        refreshShortcuts();
        setStatus({ ok: false, text: String(err) });
      },
    );

  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecording(null);
        return;
      }
      const hotkey = hotkeyFromEvent(e);
      if (!hotkey) return;
      setRecording(null);
      saveShortcut(recording === "color", hotkey);
    };
    // Capture phase so the launcher's own key handling never sees these.
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording]);

  const setDrives = (enabled: boolean) =>
    api.setDriveIndex(enabled).then(setSettings, (e) => setStatus({ ok: false, text: String(e) }));

  const setColor = (format: ColorFormat, autoCopy: boolean) =>
    api.setColorOptions(format, autoCopy).then(setSettings, (e) => setStatus({ ok: false, text: String(e) }));

  const setDock = (dialog: boolean, explorer: boolean, key: string) =>
    api.setDockOptions(dialog, explorer, key).then(
      (s) => {
        setSettings(s);
        setStatus(null);
      },
      (e) => setStatus({ ok: false, text: String(e) }),
    );

  const shortcut = (which: "launcher" | "color", keys: string | undefined) => (
    <div className="kit-settings__control">
      {recording === which ? (
        <span className="kit-settings__recording">Press a shortcut… (Esc to cancel)</span>
      ) : (
        <span className="kit-settings__keys">{keys && formatHotkey(keys).map((k) => <kbd key={k}>{k}</kbd>)}</span>
      )}
      <button
        className="kit-button"
        onClick={() => {
          setStatus(null);
          setRecording(which);
        }}
        disabled={recording !== null || !settings}
      >
        Change
      </button>
    </div>
  );

  const setBackend = (backend: FilesBackend) =>
    api.setFilesBackend(backend).then(setSettings, (e) => setStatus({ ok: false, text: String(e) }));

  const getEverything = () =>
    api
      .runAction("files:everything", { type: "openUrl", url: "https://www.voidtools.com/" })
      .catch((e) => setStatus({ ok: false, text: String(e) }));

  /** Why Kit's own drive index would not be used, if it would not. */
  const drivesUnused =
    index && index.backend !== "Kit"
      ? `Not used while ${index.backend} is active: it already searches your drives.`
      : settings?.filesBackend === "everything"
        ? "Not used with the Everything setting. Choose Auto or Kit index to use it."
        : null;

  return (
    <section className="kit-settings" aria-label="Settings">
      <header className="kit-settings__header">
        <h1>
          <KitMark />
          Settings
        </h1>
        <button className="kit-button" onClick={onClose}>
          Back <kbd>Esc</kbd>
        </button>
      </header>

      <div className="kit-settings__row">
        <div>
          <div className="kit-settings__label">Launcher hotkey</div>
          <div className="kit-settings__hint">Opens and closes Kit from anywhere.</div>
          {shortcuts && <div className="kit-settings__hint">{describeShortcut(shortcuts.launcher)}</div>}
        </div>
        {shortcut("launcher", settings?.hotkey)}
      </div>

      <div className="kit-settings__row">
        <div>
          <div className="kit-settings__label">Colour picker shortcut</div>
          <div className="kit-settings__hint">
            Opens a magnifier at the cursor. Left click opens the colour in Kit; middle click copies it.
          </div>
          {shortcuts && <div className="kit-settings__hint">{describeShortcut(shortcuts.color)}</div>}
          {settings?.colorHotkey === DEFAULT_COLOR_HOTKEY ? (
            <div className="kit-settings__hint">
              PowerToys Color Picker uses these keys too: turn it off there, or choose others.
            </div>
          ) : (
            // Keys another app holds never reach the recorder, hence a button.
            settings && (
              <div className="kit-settings__hint">
                <button type="button" className="kit-link" onClick={() => saveShortcut(true, DEFAULT_COLOR_HOTKEY)}>
                  Use Win + Shift + C
                </button>
              </div>
            )
          )}
        </div>
        {shortcut("color", settings?.colorHotkey)}
      </div>

      <div className="kit-settings__row">
        <div>
          <div className="kit-settings__label">Default colour format</div>
          <div className="kit-settings__hint">Selected in the colour view and used when copying a pick, including by middle click.</div>
        </div>
        <div className="kit-settings__control">
          <select
            className="kit-select"
            aria-label="Default colour format"
            disabled={!settings}
            value={settings?.colorFormat ?? "hex"}
            onChange={(e) => settings && setColor(e.target.value as ColorFormat, settings.colorAutoCopy)}
          >
            {FORMATS.map(([id, label]) => (
              <option key={id} value={id}>
                {label}
              </option>
            ))}
          </select>
          <button
            type="button"
            role="switch"
            aria-checked={settings?.colorAutoCopy ?? false}
            className={`kit-chip${settings?.colorAutoCopy ? " is-on" : ""}`}
            disabled={!settings}
            onClick={() => settings && setColor(settings.colorFormat, !settings.colorAutoCopy)}
          >
            Copy on pick
          </button>
        </div>
      </div>

      <div className="kit-settings__row">
        <div>
          <div className="kit-settings__label">Search bar in file dialogs and Explorer</div>
          <div className="kit-settings__hint">
            A small bar docked to Open and Save dialogs, and to the corner of Explorer windows.
            Press the key below to start typing; Esc goes back.
          </div>
        </div>
        <div className="kit-settings__control">
          <button
            type="button"
            role="switch"
            aria-checked={settings?.dialogBar.enabled ?? false}
            className={`kit-chip${settings?.dialogBar.enabled ? " is-on" : ""}`}
            disabled={!settings}
            onClick={() => settings && setDock(!settings.dialogBar.enabled, settings.explorerBar.enabled, settings.activationKey)}
          >
            Dialogs
          </button>
          <button
            type="button"
            role="switch"
            aria-checked={settings?.explorerBar.enabled ?? false}
            className={`kit-chip${settings?.explorerBar.enabled ? " is-on" : ""}`}
            disabled={!settings}
            onClick={() => settings && setDock(settings.dialogBar.enabled, !settings.explorerBar.enabled, settings.activationKey)}
          >
            Explorer
          </button>
        </div>
      </div>

      <div className="kit-settings__row">
        <div>
          <div className="kit-settings__label">Key that opens the bar</div>
          <div className="kit-settings__hint">
            One symbol, pressed while a dialog or Explorer window has the keyboard (not in a text box). Empty turns it off.
          </div>
        </div>
        <div className="kit-settings__control">
          <input
            className="kit-select"
            aria-label="Key that opens the bar"
            maxLength={1}
            size={2}
            disabled={!settings}
            value={settings?.activationKey ?? ""}
            onChange={(e) =>
              settings && setDock(settings.dialogBar.enabled, settings.explorerBar.enabled, e.target.value)
            }
          />
        </div>
      </div>

      <div className="kit-settings__row">
        <div>
          <div className="kit-settings__label">File search</div>
          <div className="kit-settings__hint">
            Auto uses Everything when it is there, else Kit’s own index.
          </div>
          {index && (
            <div className="kit-settings__hint">
              Now: {index.backend === "Kit" && "Kit index · "}
              {describeIndex(index)}
            </div>
          )}
          {index?.missing === "notInstalled" && (
            <div className="kit-settings__hint">
              Everything not found.{" "}
              <button type="button" className="kit-link" onClick={getEverything}>
                Get it from voidtools.com
              </button>
            </div>
          )}
          {index?.missing === "notRunning" && (
            <div className="kit-settings__hint">Everything is installed but not running.</div>
          )}
        </div>
        <div className="kit-settings__segments" role="radiogroup" aria-label="File search backend">
          {BACKENDS.map((b) => {
            const on = settings?.filesBackend === b.id;
            return (
              <button
                key={b.id}
                type="button"
                role="radio"
                aria-checked={on}
                className={`kit-chip${on ? " is-on" : ""}`}
                disabled={!settings}
                onClick={() => setBackend(b.id)}
              >
                {b.label}
              </button>
            );
          })}
        </div>
      </div>

      <div className="kit-settings__row">
        <div>
          <div className="kit-settings__label">Search whole drives</div>
          <div className="kit-settings__hint">
            {drivesUnused ?? "Indexes every NTFS drive. Needs admin permission once per Windows session."}
          </div>
          {index?.problem && <div className="kit-settings__hint">{index.problem}</div>}
        </div>
        <div className="kit-settings__control">
          {!drivesUnused && settings?.fullDriveIndex && index?.problem && (
            <button className="kit-button" onClick={() => setDrives(true)}>
              Retry
            </button>
          )}
          <button
            className="kit-button"
            disabled={!settings || drivesUnused !== null}
            onClick={() => setDrives(!settings?.fullDriveIndex)}
          >
            {settings?.fullDriveIndex ? "Turn off" : "Turn on"}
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
