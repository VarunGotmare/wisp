import { MagnifyingGlassIcon } from "@phosphor-icons/react";
import { forwardRef } from "react";
import { SCOPES } from "../lib/scopes";
import type { Scope } from "../lib/types";
import { SCOPE_ICONS } from "./icons";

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

  const TokenIcon = token && SCOPE_ICONS[token.id];

  return (
    <div className="wisp-search">
      <span className="wisp-search__icon">
        <MagnifyingGlassIcon size={20} aria-hidden="true" />
      </span>
      {token && (
        <span className={`wisp-scope c-${token.cat}`}>
          {TokenIcon && <TokenIcon size={18} weight="fill" aria-hidden="true" />}
          <span className="wisp-scope__name">{token.label}</span>
        </span>
      )}
      <input
        ref={ref}
        className="wisp-search__input"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={
          scope === "color"
            ? "Type a colour: #6fd69a, rgb(), hsl(), a name"
            : token
              ? `Search ${token.id}`
              : "Search apps, files and commands"
        }
        spellCheck={false}
        autoComplete="off"
        autoFocus
        aria-label="Search"
        aria-controls="wisp-results"
      />
      {scope === "color" ? null : value ? (
        <span className="wisp-search__count">{count}</span>
      ) : (
        <span className="wisp-search__hint">
          <kbd>/</kbd>Scope
        </span>
      )}
    </div>
  );
});
