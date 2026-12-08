/** A destructive action waiting for its confirmation. */
export interface Armed {
  id: string;
  /** When it was armed, in ms. */
  at: number;
}

/** Longer than a double-click, short enough not to be felt. */
export const CONFIRM_DELAY_MS = 500;

/**
 * What an Enter, Alt+digit or click on a row that needs confirming does.
 * `repeat` marks input that is not a fresh action: a held key, or the second
 * click of a double-click.
 */
export function confirmStep(
  armed: Armed | null,
  id: string,
  repeat: boolean,
  now: number,
): "arm" | "run" | "ignore" {
  if (repeat) return "ignore";
  if (armed?.id !== id) return "arm";
  return now - armed.at < CONFIRM_DELAY_MS ? "ignore" : "run";
}
