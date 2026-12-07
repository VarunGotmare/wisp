import { forwardRef } from "react";

interface Props {
  value: string;
  onChange: (value: string) => void;
}

/** The query input. Keyboard navigation is handled by the launcher. */
export const SearchBar = forwardRef<HTMLInputElement, Props>(function SearchBar(
  { value, onChange },
  ref,
) {
  return (
    <div className="kit-searchbar">
      <svg className="kit-searchbar__icon" viewBox="0 0 24 24" aria-hidden="true">
        <circle cx="11" cy="11" r="7" />
        <path d="m20 20-3.5-3.5" />
      </svg>
      <input
        ref={ref}
        className="kit-searchbar__input"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder="Search apps, calculate, run commands…"
        spellCheck={false}
        autoComplete="off"
        autoFocus
        aria-label="Search"
        aria-controls="kit-results"
      />
    </div>
  );
});
