import { useEffect, useRef } from "react";
import type { ResultItem } from "../lib/types";
import { ResultRow } from "./ResultRow";

interface Props {
  results: ResultItem[];
  selected: number;
  onSelect: (index: number) => void;
  onRun: (index: number) => void;
}

export function ResultList({ results, selected, onSelect, onRun }: Props) {
  const listRef = useRef<HTMLUListElement>(null);

  // Keep the selected row visible when moving with the keyboard.
  useEffect(() => {
    listRef.current
      ?.querySelector<HTMLElement>(`#kit-result-${selected}`)
      ?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  if (results.length === 0) return null;
  return (
    <ul
      id="kit-results"
      ref={listRef}
      className="kit-results"
      role="listbox"
      aria-activedescendant={`kit-result-${selected}`}
    >
      {results.map((item, i) => (
        <ResultRow
          key={`${item.id}:${item.title}`}
          item={item}
          index={i}
          selected={i === selected}
          onHover={onSelect}
          onRun={onRun}
        />
      ))}
    </ul>
  );
}
