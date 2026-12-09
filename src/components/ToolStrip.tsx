import { SCOPES } from "../lib/scopes";
import type { Scope } from "../lib/types";
import { SCOPE_ICONS } from "./icons";

/** The flat tab strip of tools. Tab and Alt+letter are handled by the launcher. */
export function ToolStrip({ scope, onChange }: { scope: Scope; onChange: (scope: Scope) => void }) {
  return (
    <div className="wisp-tabs" role="tablist" aria-label="Tools">
      {SCOPES.map((s) => {
        const on = s.id === scope;
        const Glyph = SCOPE_ICONS[s.id];
        return (
          <button
            key={s.id}
            type="button"
            role="tab"
            aria-selected={on}
            aria-keyshortcuts={`Alt+${s.key}`}
            title={`${s.hint} (Alt ${s.key})`}
            tabIndex={-1}
            className={`wisp-tab c-${s.cat}${on ? " is-on" : ""}`}
            // Keep focus in the search field.
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => onChange(s.id)}
          >
            <Glyph size={18} weight={on ? "fill" : "regular"} aria-hidden="true" />
            <span className="wisp-tab__name">{s.label}</span>
            <span className="wisp-tab__key" aria-hidden="true">
              {s.key}
            </span>
          </button>
        );
      })}
    </div>
  );
}
