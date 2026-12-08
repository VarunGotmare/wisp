// Mirrors the serialised Rust types in src-tauri/src/providers/mod.rs and
// src-tauri/src/search.rs. Keep in sync.

export type SystemCommand = "lock" | "sleep" | "restart" | "shutdown" | "emptyRecycleBin";

export type Scope = "all" | "apps" | "files" | "commands";

export type Action =
  | { type: "launch"; target: string }
  | { type: "copy"; text: string }
  | { type: "system"; command: SystemCommand }
  | { type: "openUrl"; url: string }
  | { type: "reveal"; path: string }
  | { type: "runAsAdmin"; path: string }
  | { type: "indexDrives" }
  /** UI only: switches scope, never sent to the backend. */
  | { type: "scope"; scope: Scope };

export type ResultKind = "app" | "calc" | "system" | "web" | "file" | "folder" | "scope";

/** An extra action for a row: Ctrl+Enter runs the first, Ctrl+K lists all. */
export interface ItemAction {
  label: string;
  action: Action;
}

export interface ResultItem {
  id: string;
  title: string;
  subtitle: string;
  kind: ResultKind;
  action: Action;
  actions: ItemAction[];
  /** data: URL of a cached PNG, if the app has one. */
  icon: string | null;
  /** When set, the user must confirm before the action runs. */
  confirm: string | null;
  /** Set when the row takes arguments: Tab writes this into the field. */
  completion?: string;
}

/** Which index searches files. */
export type FilesBackend = "auto" | "everything" | "kit";

export interface Settings {
  hotkey: string;
  maxResults: number;
  fullDriveIndex: boolean;
  filesBackend: FilesBackend;
}

export interface IndexStatus {
  /** Whole drives are searched, not just the user's folders. */
  drives: boolean;
  indexing: boolean;
  files: number;
  problem: string | null;
  /** The index answering now. */
  backend: "Everything" | "Spotlight" | "Kit";
  /** Why the wanted system engine is not used. */
  missing: "notInstalled" | "notRunning" | null;
}
