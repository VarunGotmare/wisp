export interface Hint {
  keys: string[];
  label: string;
}

interface Props {
  status: string;
  /** The first hint is the primary one. Five at most. */
  hints: Hint[];
  /** Prompt shown while waiting for a second Enter on a destructive command. */
  confirm: string | null;
  error: string | null;
}

export function Footer({ status, hints, confirm, error }: Props) {
  if (error || confirm) {
    return (
      <footer className="kit-footer">
        <span className={`kit-footer__message ${error ? "is-error" : "is-confirm"}`}>
          {error ?? confirm}
        </span>
        <span className="kit-footer__spacer" />
        {confirm && !error && (
          <>
            <span className="kit-hint is-primary">
              <kbd>↵</kbd> Confirm
            </span>
            <span className="kit-hint">
              <kbd>Esc</kbd> Cancel
            </span>
          </>
        )}
      </footer>
    );
  }
  return (
    <footer className="kit-footer">
      <span className="kit-footer__status">
        <span className="kit-mark is-small" />
        {status}
      </span>
      <span className="kit-footer__spacer" />
      {hints.slice(0, 5).map((h, i) => (
        <span key={h.label} className={`kit-hint${i === 0 ? " is-primary" : ""}`}>
          <span className="kit-keys">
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
