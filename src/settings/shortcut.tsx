// Recording and showing a global shortcut.
import { useEffect, useState } from "react";
import { formatHotkey, hotkeyFromEvent } from "../lib/hotkey";
import type { ShortcutState } from "../lib/types";
import { Keys, Row } from "./controls";
import type { Icon } from "@phosphor-icons/react";

/** While `active`, the next key combination goes to `onKeys` (Esc cancels). */
export function useRecorder(active: boolean, onKeys: (keys: string) => void, onCancel: () => void) {
  useEffect(() => {
    if (!active) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return onCancel();
      const keys = hotkeyFromEvent(e);
      if (keys) onKeys(keys);
    };
    // Capture phase, so nothing else in the page sees these keys.
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [active, onKeys, onCancel]);
}

export const describeShortcut = (s?: ShortcutState) =>
  !s ? "" : s.state === "failed" ? `Not working: ${s.error}` : "";

interface Props {
  label: string;
  help?: string;
  icon?: Icon;
  cat?: string;
  compact?: boolean;
  ghost?: boolean;
  keys: string;
  state?: ShortcutState;
  /** Brightness shortcuts can be turned off. */
  clearable?: boolean;
  /** Is this row the one being recorded? */
  recording: boolean;
  onRecord: (on: boolean) => void;
  onSave: (keys: string) => void;
  extra?: React.ReactNode;
}

export function ShortcutRow({ label, help, icon, cat, compact, ghost, keys, state, clearable, recording, onRecord, onSave, extra }: Props) {
  const [busy, setBusy] = useState(false);
  useRecorder(
    recording,
    (k) => {
      onRecord(false);
      setBusy(true);
      Promise.resolve(onSave(k)).finally(() => setBusy(false));
    },
    () => onRecord(false),
  );
  return (
    <Row
      label={
        <>
          {label}
          {state?.state === "hook" && <span className="badge">Keyboard hook</span>}
          {state?.state === "failed" && <span className="badge warn">Not working</span>}
        </>
      }
      help={help}
      problem={describeShortcut(state)}
      icon={icon}
      cat={cat}
      compact={compact}
    >
      {recording ? <span className="recording">Press a shortcut… (Esc to cancel)</span> : <Keys keys={formatHotkey(keys)} />}
      {extra}
      {clearable && keys && !recording && (
        <button className="btn sm ghost" disabled={busy} onClick={() => onSave("")}>
          Turn off
        </button>
      )}
      <button className={`btn sm${ghost ? " ghost" : ""}`} disabled={busy} onClick={() => onRecord(!recording)}>
        {keys || !clearable ? "Change" : "Set"}
      </button>
    </Row>
  );
}
