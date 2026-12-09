import { memo, useRef, type PointerEvent } from "react";
import { startDrag } from "../lib/drag";
import type { ResultItem } from "../lib/types";
import { Highlight } from "./Highlight";
import { describe, ResultIcon } from "./icons";

interface Props {
  item: ResultItem;
  index: number;
  selected: boolean;
  query: string;
  onHover: (index: number) => void;
  onRun: (index: number) => void;
}

/** Pixels the pointer travels before a press becomes a drag. */
const DRAG_THRESHOLD = 6;

/** What a row hands to other apps when dragged, if anything. */
function dragTarget(item: ResultItem): string | null {
  const draggable = item.kind === "app" || item.kind === "file" || item.kind === "folder";
  return draggable && item.action.type === "launch" ? item.action.target : null;
}

export function enterLabel(item: ResultItem): string {
  switch (item.kind) {
    case "app":
    case "file":
    case "folder":
      return "Open";
    case "calc":
      return "Copy";
    case "system":
      return item.action.type === "indexDrives" ? "Enable" : "Run";
    case "web":
      return "Search";
    case "scope":
      return "Select";
    case "color":
      return "View";
    case "picker":
      return "Pick";
  }
}

export const ResultRow = memo(function ResultRow({ item, index, selected, query, onHover, onRun }: Props) {
  const { code } = describe(item);
  const press = useRef<{ x: number; y: number } | null>(null);
  const dragged = useRef(false);

  const onPointerDown = (e: PointerEvent) => {
    dragged.current = false;
    press.current = e.button === 0 && dragTarget(item) ? { x: e.clientX, y: e.clientY } : null;
  };
  const onPointerMove = (e: PointerEvent) => {
    const from = press.current;
    if (!from || !(e.buttons & 1)) return;
    if (Math.hypot(e.clientX - from.x, e.clientY - from.y) < DRAG_THRESHOLD) return;
    press.current = null;
    dragged.current = true;
    startDrag(item.id, dragTarget(item)!);
  };

  return (
    <li
      id={`wisp-result-${index}`}
      role="option"
      aria-selected={selected}
      className={`wisp-row${selected ? " is-selected" : ""}`}
      onMouseMove={() => !selected && onHover(index)}
      // The later clicks of a double-click are not new actions.
      onClick={(e) => e.detail > 1 || dragged.current || onRun(index)}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerLeave={(e) => {
        // A fast flick can leave the row before any move reaches it.
        if (e.buttons & 1) onPointerMove(e);
        press.current = null;
      }}
    >
      <ResultIcon item={item} selected={selected} />
      <div className="wisp-row__text">
        <span className="wisp-row__title">
          <Highlight text={item.title} query={query} />
        </span>
        <span className="wisp-row__sub">{item.subtitle}</span>
      </div>
      <span className="wisp-row__meta">
        {selected ? (
          <>
            <span className="wisp-row__hint">{enterLabel(item)}</span>
            <kbd>↵</kbd>
          </>
        ) : (
          <>
            {item.kind === "web" ? (
              <span className="wisp-row__ext">Browser</span>
            ) : (
              index < 9 && <span>Alt {index + 1}</span>
            )}
            <span className="wisp-row__code">{code}</span>
          </>
        )}
      </span>
    </li>
  );
});
