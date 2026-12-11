/** The durations the Keep awake tile offers, in minutes; null is until turned off. */
export const AWAKE_DURATIONS: { minutes: number | null; label: string }[] = [
  { minutes: 30, label: "30 min" },
  { minutes: 60, label: "1 h" },
  { minutes: 120, label: "2 h" },
  { minutes: null, label: "Until off" },
];

/** Time left until `until` (ms since the epoch), rounded up to the minute: "42 min", "1 h 5", "2 h". */
export function timeLeft(until: number, now: number): string {
  const mins = Math.max(1, Math.ceil((until - now) / 60000));
  if (mins < 60) return `${mins} min`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m ? `${h} h ${m}` : `${h} h`;
}
