import { MagnifyingGlassIcon } from "@phosphor-icons/react";
import { SCOPES } from "../lib/scopes";
import type { Scope } from "../lib/types";

const W = 750;
const H = 288;
const RINGS = [44, 68, 96, 128, 164, 204];

interface Props {
  query: string;
  scope: Scope;
  /** Replaces the spelling hint, e.g. while files are still being indexed. */
  note?: string;
  onClear: () => void;
  onWiden: () => void;
}

export function EmptyState({ query, scope, note, onClear, onWiden }: Props) {
  const label = SCOPES.find((s) => s.id === scope)!.label.toLowerCase();
  return (
    <div className="wisp-empty">
      <svg className="wisp-rings" viewBox={`0 0 ${W} ${H}`} aria-hidden="true">
        {RINGS.map((r, i) => (
          <circle key={r} cx={W / 2} cy="74" r={r} opacity={0.17 - i * 0.024} />
        ))}
      </svg>
      <div className="wisp-empty__body">
        <span className="wisp-empty__icon">
          <MagnifyingGlassIcon size={24} aria-hidden="true" />
        </span>
        <span className="wisp-empty__title">
          Nothing {scope === "all" ? "" : `in ${label} `}matches “{query}”
        </span>
        <span className="wisp-empty__text">
          {note ?? "Check the spelling"}, or{" "}
          <button type="button" className="wisp-link" onClick={onWiden}>
            search everywhere
          </button>
          .
        </span>
        <button type="button" className="wisp-button" onClick={onClear}>
          Clear search <kbd>Esc</kbd>
        </button>
      </div>
    </div>
  );
}
