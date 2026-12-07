import { SCOPES } from "../lib/scopes";
import type { Scope } from "../lib/types";

export function FilterChips({ scope, onChange }: { scope: Scope; onChange: (scope: Scope) => void }) {
  return (
    <div className="kit-chips" role="radiogroup" aria-label="Search in">
      <span className="kit-chips__label">In</span>
      {SCOPES.map((s) => {
        const on = s.id === scope;
        return (
          <button
            key={s.id}
            type="button"
            role="radio"
            aria-checked={on}
            tabIndex={-1}
            className={`kit-chip c-${s.cat}${on ? " is-on" : ""}`}
            // Keep focus in the search field.
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => onChange(on ? "all" : s.id)}
          >
            {s.id !== "all" && <span className="kit-sq" />}
            {s.label}
            {on && s.id !== "all" && <span className="kit-chip__x">✕</span>}
          </button>
        );
      })}
    </div>
  );
}
