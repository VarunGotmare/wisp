import { forwardRef, useCallback, useLayoutEffect, useState, type RefObject } from "react";
import { SCOPES } from "../lib/scopes";
import type { Scope } from "../lib/types";

interface Props {
  value: string;
  scope: Scope;
  onChange: (value: string) => void;
}

/** The query field with its scope token and block caret. Keys are handled by the launcher. */
export const SearchBar = forwardRef<HTMLInputElement, Props>(function SearchBar(
  { value, scope, onChange },
  ref,
) {
  // Caret position in characters; the field is monospace, so `ch` places it.
  const [caret, setCaret] = useState<number | null>(0);
  const [scroll, setScroll] = useState(0);
  const sync = useCallback((el: HTMLInputElement) => {
    setCaret(el.selectionStart === el.selectionEnd ? el.selectionEnd : null);
    setScroll(el.scrollLeft);
  }, []);

  useLayoutEffect(() => {
    const el = (ref as RefObject<HTMLInputElement | null>).current;
    if (el) sync(el);
  }, [value, scope, ref, sync]);

  const token = scope === "all" ? null : SCOPES.find((s) => s.id === scope)!;

  return (
    <div className="kit-search">
      <span className="kit-mark" aria-hidden="true" />
      {token && (
        <span className={`kit-scope c-${token.cat}`}>
          <span className="kit-sq" />
          <span>/{token.id}</span>
        </span>
      )}
      <div className="kit-search__field">
        <input
          ref={ref}
          className="kit-search__input"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onSelect={(e) => sync(e.currentTarget)}
          onKeyUp={(e) => sync(e.currentTarget)}
          onScroll={(e) => sync(e.currentTarget)}
          placeholder={token ? `search ${token.id}` : "search apps, files, commands"}
          spellCheck={false}
          autoComplete="off"
          autoFocus
          aria-label="Search"
          aria-controls="kit-results"
        />
        {caret !== null && (
          <span
            // Re-keyed so the blink restarts solid after every move.
            key={caret}
            className={`kit-caret${caret < value.length ? " is-thin" : ""}`}
            style={{ left: `calc(${caret}ch - ${scroll}px)` }}
            aria-hidden="true"
          />
        )}
      </div>
      {!value && (
        <span className="kit-search__hint">
          <kbd>/</kbd> scope
        </span>
      )}
    </div>
  );
});
