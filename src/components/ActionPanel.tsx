import { useLayoutEffect, useRef } from "react";
import { drawLens } from "../lib/lens";
import type { ItemAction, ResultItem } from "../lib/types";
import { describe } from "./icons";

interface Props {
  /** The row the actions belong to. */
  item: ResultItem;
  actions: ItemAction[];
  selected: number;
  onHover: (index: number) => void;
  onRun: (index: number) => void;
}

/** The raised Ctrl+K menu over the footer. Keys are handled by the launcher. */
export function ActionPanel({ item, actions, selected, onHover, onRun }: Props) {
  const panelRef = useRef<HTMLDivElement>(null);
  const mapRef = useRef<SVGFEImageElement>(null);

  useLayoutEffect(() => {
    if (panelRef.current && mapRef.current) drawLens(panelRef.current, mapRef.current);
  }, [actions.length]);

  return (
    <div ref={panelRef} className="wisp-actions" role="menu" aria-label={`Actions for ${item.title}`}>
      <svg width="0" height="0" style={{ position: "absolute" }} aria-hidden="true">
        <filter id="wisp-lens" x="0" y="0" width="100%" height="100%" colorInterpolationFilters="sRGB">
          <feImage ref={mapRef} x="0" y="0" preserveAspectRatio="none" result="map" />
          <feDisplacementMap in="SourceGraphic" in2="map" scale="34" xChannelSelector="R" yChannelSelector="G" />
        </filter>
      </svg>
      <div className={`wisp-actions__head c-${describe(item).cat}`}>
        <span className="wisp-sq" />
        <span>{item.title}</span>
      </div>
      {actions.map((a, i) => (
        <button
          key={a.label}
          type="button"
          role="menuitem"
          tabIndex={-1}
          className={`wisp-action${i === selected ? " is-selected" : ""}`}
          onMouseDown={(e) => e.preventDefault()}
          onMouseMove={() => onHover(i)}
          onClick={() => onRun(i)}
        >
          <span>{a.label}</span>
          {i === 0 && <kbd>↵</kbd>}
          {i === 1 && (
            <span className="wisp-keys">
              <kbd>Ctrl</kbd>
              <kbd>↵</kbd>
            </span>
          )}
        </button>
      ))}
    </div>
  );
}
