// Mirrors the serialised Rust types in src-tauri/src/providers/mod.rs and
// src-tauri/src/search.rs. Keep in sync.

export type SystemCommand = "lock" | "sleep" | "restart" | "shutdown" | "emptyRecycleBin";

export type Action =
  | { type: "launch"; target: string }
  | { type: "copy"; text: string }
  | { type: "system"; command: SystemCommand }
  | { type: "openUrl"; url: string };

export type ResultKind = "app" | "calc" | "system" | "web";

export interface ResultItem {
  id: string;
  title: string;
  subtitle: string;
  kind: ResultKind;
  action: Action;
  /** data: URL of a cached PNG, if the app has one. */
  icon: string | null;
  /** When set, the user must confirm before the action runs. */
  confirm: string | null;
}

export interface Settings {
  hotkey: string;
  maxResults: number;
}
