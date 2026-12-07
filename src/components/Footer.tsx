import type { ResultItem } from "../lib/types";

interface Props {
  selected: ResultItem | undefined;
  /** Prompt shown while waiting for a second Enter on a destructive command. */
  confirm: string | null;
  error: string | null;
}

const ENTER_LABEL: Record<ResultItem["kind"], string> = {
  app: "Open",
  calc: "Copy",
  system: "Run",
  web: "Search",
};

export function Footer({ selected, confirm, error }: Props) {
  let message: React.ReactNode;
  if (error) {
    message = <span className="kit-footer__error">{error}</span>;
  } else if (confirm) {
    message = (
      <span className="kit-footer__confirm">
        {confirm} <kbd>Enter</kbd> to confirm, <kbd>Esc</kbd> to cancel
      </span>
    );
  } else {
    message = <span className="kit-footer__brand">Kit</span>;
  }

  return (
    <footer className="kit-footer">
      {message}
      {selected && !confirm && !error && (
        <span className="kit-footer__hints">
          <span>
            {ENTER_LABEL[selected.kind]} <kbd>Enter</kbd>
          </span>
          <span>
            Navigate <kbd>↑</kbd>
            <kbd>↓</kbd>
          </span>
          <span>
            Close <kbd>Esc</kbd>
          </span>
        </span>
      )}
    </footer>
  );
}
