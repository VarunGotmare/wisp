import type { ResultItem } from "../lib/types";

interface Props {
  item: ResultItem;
  query: string;
  selected: boolean;
  onHover: () => void;
  onRun: () => void;
}

/** The answer block shown above the list when the query is maths. */
export function CalculatorResult({ item, query, selected, onHover, onRun }: Props) {
  return (
    <div
      id="kit-result-0"
      role="option"
      aria-selected={selected}
      className={`kit-calc${selected ? " is-selected" : ""}`}
      onMouseMove={onHover}
      onClick={onRun}
    >
      <span className="kit-calc__side">
        <span className="kit-calc__expr">
          {query.trim().replace(/^=\s*/, "").replace(/\*/g, "×")}
        </span>
        <span className="kit-calc__label">Expression</span>
      </span>
      <span className="kit-calc__arrow">→</span>
      <span className="kit-calc__side">
        <span className="kit-calc__value">{item.title}</span>
        <span className="kit-calc__label c-calc">
          <span className="kit-sq" />
          Result
        </span>
      </span>
    </div>
  );
}
