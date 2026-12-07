import type { ResultItem } from "../lib/types";

/** App icon if cached, otherwise a glyph for the result kind. */
export function ResultIcon({ item }: { item: ResultItem }) {
  if (item.icon) {
    return <img className="kit-icon" src={item.icon} alt="" draggable={false} />;
  }
  return (
    <span className={`kit-icon kit-icon--glyph kit-icon--${item.kind}`} aria-hidden="true">
      {glyph(item)}
    </span>
  );
}

function glyph(item: ResultItem) {
  switch (item.kind) {
    case "calc":
      return (
        <svg viewBox="0 0 24 24">
          <path d="M6 9h12M6 15h12" />
        </svg>
      );
    case "system":
      return (
        <svg viewBox="0 0 24 24">
          <path d="M12 3v8" />
          <path d="M6.3 7.3a8 8 0 1 0 11.4 0" />
        </svg>
      );
    case "web":
      return (
        <svg viewBox="0 0 24 24">
          <circle cx="12" cy="12" r="9" />
          <path d="M3 12h18M12 3c2.5 2.7 3.8 5.7 3.8 9s-1.3 6.3-3.8 9c-2.5-2.7-3.8-5.7-3.8-9S9.5 5.7 12 3z" />
        </svg>
      );
    case "app":
      return <span className="kit-icon__letter">{item.title.charAt(0).toUpperCase()}</span>;
  }
}
