import { WispMark } from "./WispMark";

export interface Hint {
  keys: string[];
  label: string;
}

interface Props {
  status: string;
  /** The first hint is the primary one. Five at most. */
  hints: Hint[];
  /** Hint whose keys are lit, e.g. while its panel is open. */
  activeLabel?: string;
  /** Prompt shown while waiting for a second Enter on a destructive command. */
  confirm: string | null;
  error: string | null;
}

export function Footer({ status, hints, activeLabel, confirm, error }: Props) {
  if (error || confirm) {
    return (
      <footer className="wisp-footer">
        <span className={`wisp-footer__message ${error ? "is-error" : "is-confirm"}`}>
          {error ?? confirm}
        </span>
        <span className="wisp-footer__spacer" />
        {confirm && !error && (
          <>
            <span className="wisp-hint is-primary">
              <kbd>↵</kbd>Confirm
            </span>
            <span className="wisp-hint">
              <kbd>Esc</kbd>Cancel
            </span>
          </>
        )}
      </footer>
    );
  }
  return (
    <footer className="wisp-footer">
      <span className="wisp-footer__status">
        <WispMark className="wisp-footer__mark" />
        {status}
      </span>
      <span className="wisp-footer__spacer" />
      {hints.slice(0, 5).map((h, i) => (
        <span key={h.label} className={`wisp-hint${i === 0 ? " is-primary" : ""}${h.label === activeLabel ? " is-active" : ""}`}>
          <span className="wisp-keys">
            {h.keys.map((k) => (
              <kbd key={k}>{k}</kbd>
            ))}
          </span>
          {h.label}
        </span>
      ))}
    </footer>
  );
}
