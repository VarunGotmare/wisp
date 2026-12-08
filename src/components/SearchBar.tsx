import { forwardRef } from "react";
import { SCOPES } from "../lib/scopes";
import type { Scope } from "../lib/types";
import { PixelIcon } from "./PixelIcon";

interface Props {
  value: string;
  scope: Scope;
  /** Rows on screen, shown beside a typed query. */
  count: number;
  onChange: (value: string) => void;
}

/** The query field with its scope token. Keys are handled by the launcher. */
export const SearchBar = forwardRef<HTMLInputElement, Props>(function SearchBar(
  { value, scope, count, onChange },
  ref,
) {
  const token = scope === "all" ? null : SCOPES.find((s) => s.id === scope)!;

  return (
    <div className="kit-search">
      <span className="kit-search__icon">
        <PixelIcon glyph="search" />
      </span>
      {token && (
        <span className={`kit-scope c-${token.cat}`}>
          <span className="kit-sq" />
          {token.label}
        </span>
      )}
      <input
        ref={ref}
        className="kit-search__input"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={token ? `Search ${token.id}` : "Search apps, files and commands"}
        spellCheck={false}
        autoComplete="off"
        autoFocus
        aria-label="Search"
        aria-controls="kit-results"
      />
      {value ? (
        <span className="kit-search__count">{count}</span>
      ) : (
        <span className="kit-search__hint">
          <kbd>/</kbd>Scope
        </span>
      )}
    </div>
  );
});
