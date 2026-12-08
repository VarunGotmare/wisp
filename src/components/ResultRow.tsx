import { memo } from "react";
import type { ResultItem } from "../lib/types";
import { Highlight } from "./Highlight";
import { describe, ResultIcon } from "./PixelIcon";

interface Props {
  item: ResultItem;
  index: number;
  selected: boolean;
  query: string;
  onHover: (index: number) => void;
  onRun: (index: number) => void;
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
  }
}

export const ResultRow = memo(function ResultRow({ item, index, selected, query, onHover, onRun }: Props) {
  const { code } = describe(item);
  return (
    <li
      id={`kit-result-${index}`}
      role="option"
      aria-selected={selected}
      className={`kit-row${selected ? " is-selected" : ""}`}
      onMouseMove={() => !selected && onHover(index)}
      // The later clicks of a double-click are not new actions.
      onClick={(e) => e.detail > 1 || onRun(index)}
    >
      <ResultIcon item={item} />
      <div className="kit-row__text">
        <span className="kit-row__title">
          <Highlight text={item.title} query={query} />
        </span>
        <span className="kit-row__sub">{item.subtitle}</span>
      </div>
      <span className="kit-row__meta">
        {selected ? (
          <>
            <span className="kit-row__hint">{enterLabel(item)}</span>
            <kbd>↵</kbd>
          </>
        ) : (
          <>
            {item.kind === "web" ? (
              <span className="kit-row__ext">Browser</span>
            ) : (
              index < 9 && <span>Alt {index + 1}</span>
            )}
            <span className="kit-row__code">{code}</span>
          </>
        )}
      </span>
    </li>
  );
});
