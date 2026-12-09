// The small controls of the Settings window (design/settings-app.html).
import { CaretDownIcon, type Icon } from "@phosphor-icons/react";
import type { CSSProperties, ReactNode } from "react";

export function Page({ title, blurb, children }: { title: string; blurb: string; children: ReactNode }) {
  return (
    <div className="panel-page on">
      <div className="page-title">
        <h1>{title}</h1>
        <p>{blurb}</p>
      </div>
      {children}
    </div>
  );
}

export function Group({ title, aside, children }: { title: string; aside?: ReactNode; children: ReactNode }) {
  return (
    <>
      <div className="grp-h">
        {title}
        {aside && (
          <>
            <span className="sp" />
            <span className="aside">{aside}</span>
          </>
        )}
      </div>
      {children}
    </>
  );
}

export const Panel = ({ children, className }: { children: ReactNode; className?: string }) => (
  <div className={`panel${className ? ` ${className}` : ""}`}>{children}</div>
);

interface RowProps {
  label: ReactNode;
  help?: ReactNode;
  /** Shown in the warning colour under the help. */
  problem?: ReactNode;
  icon?: Icon;
  /** Category class (`c-file`, …) for the icon well. */
  cat?: string;
  compact?: boolean;
  className?: string;
  children?: ReactNode;
}

/** Label and one line of plain-language help on the left, one control on the right. */
export function Row({ label, help, problem, icon: Glyph, cat, compact, className, children }: RowProps) {
  return (
    <div className={`set${compact ? " compact" : ""}${className ? ` ${className}` : ""}`}>
      {Glyph && (
        <span className={`well ${cat ?? ""}`}>
          <Glyph />
        </span>
      )}
      <div className="tx">
        <b>{label}</b>
        {help && <em>{help}</em>}
        {problem && <em className="err">{problem}</em>}
      </div>
      {children && <div className="ctl">{children}</div>}
    </div>
  );
}

export function Switch({ on, label, onChange, disabled }: { on: boolean; label: string; onChange: (on: boolean) => void; disabled?: boolean }) {
  return (
    <button className="switch" role="switch" aria-checked={on} aria-label={label} disabled={disabled} onClick={() => onChange(!on)} />
  );
}

export function Seg<T extends string | number>({
  value,
  options,
  label,
  onChange,
  wrap,
}: {
  value: T;
  options: { id: T; label: ReactNode }[];
  label: string;
  onChange: (value: T) => void;
  wrap?: boolean;
}) {
  return (
    <div className={`seg${wrap ? " wrap" : ""}`} role="group" aria-label={label}>
      {options.map((o) => (
        <button key={String(o.id)} aria-pressed={o.id === value} onClick={() => onChange(o.id)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** A native <select> drawn as the mockup's capsule. */
export function Select<T extends string | number>({
  value,
  options,
  label,
  onChange,
}: {
  value: T;
  options: { id: T; label: string }[];
  label: string;
  onChange: (value: T) => void;
}) {
  return (
    <span style={{ position: "relative", display: "inline-flex" }}>
      <select
        className="select"
        aria-label={label}
        value={String(value)}
        onChange={(e) => {
          const next = options.find((o) => String(o.id) === e.target.value);
          if (next) onChange(next.id);
        }}
        style={{ paddingRight: 30 }}
      >
        {options.map((o) => (
          <option key={String(o.id)} value={String(o.id)}>
            {o.label}
          </option>
        ))}
      </select>
      <CaretDownIcon style={{ position: "absolute", right: 11, top: 9, pointerEvents: "none", color: "var(--wisp-fg-subtle)" }} />
    </span>
  );
}

export function Slider({
  value,
  label,
  disabled,
  onChange,
  onDrag,
}: {
  value: number;
  label: string;
  disabled?: boolean;
  onChange: (value: number) => void;
  onDrag?: (on: boolean) => void;
}) {
  return (
    <div className={`slider${disabled ? " off" : ""}`} style={{ "--v": value } as CSSProperties}>
      <div className="track" />
      <div className="fill" />
      <div className="thumb" />
      <input
        type="range"
        min={0}
        max={100}
        value={value}
        disabled={disabled}
        aria-label={label}
        onChange={(e) => onChange(Number(e.target.value))}
        onPointerDown={() => onDrag?.(true)}
        onPointerUp={() => onDrag?.(false)}
        onBlur={() => onDrag?.(false)}
      />
    </div>
  );
}

export function Keys({ keys }: { keys: string[] }) {
  return (
    <span className="keys lg">
      {keys.length ? keys.map((k) => <kbd key={k}>{k}</kbd>) : <span className="off">Off</span>}
    </span>
  );
}
