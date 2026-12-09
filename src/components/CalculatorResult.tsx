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
      id="wisp-result-0"
      role="option"
      aria-selected={selected}
      className={`wisp-calc${selected ? " is-selected" : ""}`}
      onMouseMove={onHover}
      onClick={onRun}
    >
      <span className="wisp-calc__side">
        <span className="wisp-calc__expr">
          {query.trim().replace(/^=\s*/, "").replace(/\*/g, "×")}
        </span>
        <span className="wisp-calc__label">Expression</span>
      </span>
      <span className="wisp-calc__arrow">→</span>
      <span className="wisp-calc__side">
        <span className="wisp-calc__value">{item.title}</span>
        <span className="wisp-calc__label c-calc">
          <span className="wisp-sq" />
          Result
        </span>
      </span>
    </div>
  );
}
