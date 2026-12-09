// Pure helpers of the docked bar, kept apart from React so they can be tested.
import type { ResultItem } from "./types";

/** The path a row stands for, if it is a file or folder. */
export function rowPath(item: ResultItem): string | null {
  return item.action.type === "launch" ? item.action.target : null;
}

/** Ctrl+1 to Ctrl+9 pick the row at that number; anything else is no pick. */
export function quickPickIndex(e: {
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  code: string;
  key: string;
}): number | null {
  if (!e.ctrlKey || e.altKey || e.shiftKey) return null;
  // Synthetic input (remote tools, other launchers) can come without a scan code.
  const m = /^(?:Digit|Numpad)([1-9])$/.exec(e.code) ?? /^([1-9])$/.exec(e.key);
  return m ? Number(m[1]) - 1 : null;
}

/** Moves a selection through `count` rows, wrapping round. */
export function step(selected: number, delta: number, count: number): number {
  return count === 0 ? 0 : (selected + delta + count) % count;
}

/** Shortens a long path in the middle so both ends stay readable. */
export function middleEllipsis(path: string, max: number): string {
  if (path.length <= max) return path;
  const keep = max - 1;
  const head = Math.ceil(keep * 0.4);
  return `${path.slice(0, head)}…${path.slice(path.length - (keep - head))}`;
}
