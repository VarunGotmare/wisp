// Typed wrappers around the Tauri commands and events.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Action, FilesBackend, IndexStatus, ResultItem, Scope, Settings } from "./types";

export const api = {
  search: (query: string, scope: Scope) => invoke<ResultItem[]>("search", { query, scope }),
  appearance: () => invoke<{ glass: boolean; roundedBackdrop: boolean }>("appearance"),
  runAction: (id: string, action: Action) => invoke<void>("run_action", { id, action }),
  hide: () => invoke<void>("hide_launcher"),
  getSettings: () => invoke<Settings>("get_settings"),
  setHotkey: (hotkey: string) => invoke<Settings>("set_hotkey", { hotkey }),
  setDriveIndex: (enabled: boolean) => invoke<Settings>("set_drive_index", { enabled }),
  setFilesBackend: (backend: FilesBackend) => invoke<Settings>("set_files_backend", { backend }),
  indexStatus: () => invoke<IndexStatus>("index_status"),
  /** Fits the (transparent) window and its blur to the card's height. */
  setHeight: (height: number) => invoke<void>("fit_window", { height }),
};

export type LauncherEvent = "shown" | "hidden" | "open-settings";

export function onLauncher(event: LauncherEvent, handler: () => void): Promise<UnlistenFn> {
  return listen(`launcher://${event}`, handler);
}
