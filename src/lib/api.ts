// Typed wrappers around the Tauri commands and events.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import type { Action, IndexStatus, ResultItem, Scope, Settings } from "./types";

export const WINDOW_WIDTH = 750;

export const api = {
  search: (query: string, scope: Scope) => invoke<ResultItem[]>("search", { query, scope }),
  glassEnabled: () => invoke<boolean>("glass_enabled"),
  runAction: (id: string, action: Action) => invoke<void>("run_action", { id, action }),
  hide: () => invoke<void>("hide_launcher"),
  getSettings: () => invoke<Settings>("get_settings"),
  setHotkey: (hotkey: string) => invoke<Settings>("set_hotkey", { hotkey }),
  setDriveIndex: (enabled: boolean) => invoke<Settings>("set_drive_index", { enabled }),
  indexStatus: () => invoke<IndexStatus>("index_status"),
  /** Fits the (transparent) window to the rendered content height. */
  setHeight: (height: number) =>
    getCurrentWindow().setSize(new LogicalSize(WINDOW_WIDTH, Math.ceil(height))),
};

export type LauncherEvent = "shown" | "hidden" | "open-settings";

export function onLauncher(event: LauncherEvent, handler: () => void): Promise<UnlistenFn> {
  return listen(`launcher://${event}`, handler);
}
