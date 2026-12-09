// Monitor values are in each monitor's own range; sliders show percent.
import type { Monitor } from "./types";

export const percent = (m: Monitor) =>
  Math.min(100, Math.max(0, Math.round(((m.value - m.min) / Math.max(1, m.max - m.min)) * 100)));

export const atPercent = (m: Monitor, pct: number) => m.min + Math.round(((m.max - m.min) * pct) / 100);

/** Mean of the monitors that can be set; 0 when none can. */
export function averagePercent(monitors: Monitor[]): number {
  const usable = monitors.filter((m) => m.supported);
  return usable.length ? Math.round(usable.reduce((sum, m) => sum + percent(m), 0) / usable.length) : 0;
}
