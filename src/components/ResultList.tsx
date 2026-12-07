import { useEffect, useRef } from "react";
import type { ResultItem } from "../lib/types";
import { describe } from "./PixelIcon";
import { ResultRow } from "./ResultRow";

export interface Section {
  label: string;
  /** Index of the section's first row in the flat list. */
  start: number;
  items: ResultItem[];
}

/** Groups rows by section, in order of first appearance, with Web last. */
export function toSections(results: ResultItem[], suggestions: boolean): Section[] {
  const groups = new Map<string, ResultItem[]>();
  for (const item of results) {
    if (item.kind === "calc") continue; // drawn as its own block above the list
    const label = suggestions ? "Suggestions" : describe(item).section;
    groups.set(label, [...(groups.get(label) ?? []), item]);
  }
  let start = results.filter((r) => r.kind === "calc").length;
  return [...groups]
    .sort(([a], [b]) => Number(a === "Web") - Number(b === "Web"))
    .map(([label, items]) => {
      const section = { label, start, items };
      start += items.length;
      return section;
    });
}

interface Props {
  sections: Section[];
  selected: number;
  query: string;
  onSelect: (index: number) => void;
  onRun: (index: number) => void;
}

export function ResultList({ sections, selected, query, onSelect, onRun }: Props) {
  const listRef = useRef<HTMLDivElement>(null);

  // Keep the selected row visible when moving by keyboard.
  useEffect(() => {
    const list = listRef.current;
    if (!list) return;
    if (selected === 0) list.scrollTop = 0;
    else list.querySelector(`#kit-result-${selected}`)?.scrollIntoView({ block: "nearest" });
  }, [selected, sections]);

  if (sections.length === 0) return null;
  return (
    <div
      id="kit-results"
      ref={listRef}
      className="kit-list"
      role="listbox"
      aria-activedescendant={`kit-result-${selected}`}
    >
      {sections.map((section) => (
        <ul key={section.label} role="group" aria-label={section.label}>
          <li className="kit-group" role="presentation">
            {section.label}
            <span className="kit-badge">{String(section.items.length).padStart(2, "0")}</span>
          </li>
          {section.items.map((item, i) => (
            <ResultRow
              key={`${item.id}:${item.title}`}
              item={item}
              index={section.start + i}
              selected={section.start + i === selected}
              query={query}
              onHover={onSelect}
              onRun={onRun}
            />
          ))}
        </ul>
      ))}
    </div>
  );
}
