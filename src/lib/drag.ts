// Dragging results out of the launcher, and files into it.
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api } from "./api";

/** True while our own row is being dragged: it is not a drop into the bar. */
let dragging = false;

export function startDrag(id: string, target: string) {
  dragging = true;
  api
    .startDrag(id, target)
    .catch((e) => console.warn(e))
    // The webview may report the drop just after the drag returns.
    .finally(() => setTimeout(() => (dragging = false), 100));
}

/** Files dragged from other apps onto the launcher. */
export function onFileDrop(onHover: (over: boolean) => void, onDrop: (path: string) => void): Promise<UnlistenFn> {
  return getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (dragging) return;
    if (payload.type === "enter") onHover(payload.paths.length > 0);
    else if (payload.type === "leave") onHover(false);
    else if (payload.type === "drop") {
      onHover(false);
      if (payload.paths[0]) onDrop(payload.paths[0]);
    }
  });
}
