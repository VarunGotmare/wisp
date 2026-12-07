import type { ItemAction } from "../lib/types";

interface Props {
  title: string;
  actions: ItemAction[];
  selected: number;
  onHover: (index: number) => void;
  onRun: (index: number) => void;
}

/** The raised Ctrl+K menu over the footer. Keys are handled by the launcher. */
export function ActionPanel({ title, actions, selected, onHover, onRun }: Props) {
  return (
    <div className="kit-actions" role="menu" aria-label={`Actions for ${title}`}>
      <div className="kit-actions__head">{title}</div>
      {actions.map((a, i) => (
        <button
          key={a.label}
          type="button"
          role="menuitem"
          tabIndex={-1}
          className={`kit-action${i === selected ? " is-selected" : ""}`}
          onMouseDown={(e) => e.preventDefault()}
          onMouseMove={() => onHover(i)}
          onClick={() => onRun(i)}
        >
          <span>{a.label}</span>
          {i === 0 && <kbd>↵</kbd>}
          {i === 1 && (
            <span className="kit-keys">
              <kbd>Ctrl</kbd>
              <kbd>↵</kbd>
            </span>
          )}
        </button>
      ))}
    </div>
  );
}
