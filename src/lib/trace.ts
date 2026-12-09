// Open-latency trace (WISP_TRACE=1, see src-tauri/src/trace.rs). Off, nothing
// here talks to the backend after the first check.
import { invoke } from "@tauri-apps/api/core";

let on = false;
const ready = invoke<boolean>("trace_enabled").then(
  (v) => (on = v),
  () => {},
);

export type Surface = "startup" | "launcher" | "dock" | "dock-focus" | "flyout" | "settings";

export function traceMark(surface: Surface, label: string) {
  void ready.then(() => on && invoke("trace_mark", { surface, label }).catch(() => {}));
}

/** Marks the frame after the next one: the first paint that shows the change. */
export function tracePaint(surface: Surface, label = "painted") {
  void ready.then(() => on && paint(surface, label));
}

function paint(surface: Surface, label: string) {
  requestAnimationFrame(() => requestAnimationFrame(() => traceMark(surface, label)));
}

/** Marks whether `el` has the keyboard right now. */
export function traceFocus(surface: Surface, el: HTMLElement | null) {
  void ready.then(() => on && traceMark(surface, `input focused=${el !== null && document.activeElement === el && document.hasFocus()}`));
}

/** A key press got as far as the page (the trace run presses one after opening). */
export function traceKey(surface: Surface) {
  traceMark(surface, "key reached the page");
}
