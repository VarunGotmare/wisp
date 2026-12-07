import { SCOPES } from "../lib/scopes";
import type { Scope } from "../lib/types";
import { PixelIcon } from "./PixelIcon";

const W = 748;
const H = 288;
const GRID = 4;

/** Dithered pixel rings around the glyph well (same maths as the mockup). */
const RINGS = [44, 68, 96, 128, 164, 204].map((r, i) => {
  const seen = new Set<string>();
  const dots: [number, number][] = [];
  const steps = Math.ceil((2 * Math.PI * r) / GRID);
  for (let s = 0; s < steps; s++) {
    const a = (s / steps) * Math.PI * 2;
    const x = Math.round((W / 2 + r * Math.cos(a)) / GRID);
    const y = Math.round((74 + r * Math.sin(a)) / GRID);
    if (seen.has(`${x},${y}`)) continue;
    seen.add(`${x},${y}`);
    if (i > 1 && (x + y) % 2) continue;
    if (i > 3 && (x * 3 + y) % 5 === 0) continue;
    dots.push([x * GRID, y * GRID]);
  }
  return { opacity: 0.22 - i * 0.032, delay: i * 0.3, dots };
});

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
    <div className="kit-empty">
      <svg className="kit-rings" viewBox={`0 0 ${W} ${H}`} shapeRendering="crispEdges" aria-hidden="true">
        {RINGS.map((ring) => (
          <g key={ring.delay} fill="currentColor" opacity={ring.opacity}>
            <g style={{ animationDelay: `${ring.delay}s` }}>
              {ring.dots.map(([x, y]) => (
                <rect key={`${x},${y}`} x={x} y={y} width="3" height="3" />
              ))}
            </g>
          </g>
        ))}
      </svg>
      <div className="kit-empty__body">
        <span className="kit-empty__icon">
          <PixelIcon glyph="search" />
        </span>
        <span className="kit-empty__title">
          Nothing {scope === "all" ? "" : `in ${label} `}matches “{query}”
        </span>
        <span className="kit-empty__text">
          {note ?? "Check the spelling"}, or{" "}
          <button type="button" className="kit-link" onClick={onWiden}>
            search everywhere
          </button>
          .
        </span>
        <button type="button" className="kit-button" onClick={onClear}>
          Clear search <kbd>Esc</kbd>
        </button>
      </div>
    </div>
  );
}
