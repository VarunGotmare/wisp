import { memo } from "react";
import type { ResultItem } from "../lib/types";
import { ResultIcon } from "./ResultIcon";

interface Props {
  item: ResultItem;
  index: number;
  selected: boolean;
  onHover: (index: number) => void;
  onRun: (index: number) => void;
}

const KIND_LABEL: Record<ResultItem["kind"], string> = {
  app: "Application",
  calc: "Calculator",
  system: "Command",
  web: "Web",
};

export const ResultRow = memo(function ResultRow({ item, index, selected, onHover, onRun }: Props) {
  return (
    <li
      id={`kit-result-${index}`}
      role="option"
      aria-selected={selected}
      className={`kit-row${selected ? " kit-row--selected" : ""}`}
      onMouseMove={() => !selected && onHover(index)}
      onClick={() => onRun(index)}
    >
      <ResultIcon item={item} />
      <div className="kit-row__text">
        <div className="kit-row__title">{item.title}</div>
        <div className="kit-row__subtitle">{item.subtitle}</div>
      </div>
      <span className="kit-row__kind">{KIND_LABEL[item.kind]}</span>
      {index < 9 && <kbd className="kit-row__shortcut">Ctrl {index + 1}</kbd>}
    </li>
  );
});
