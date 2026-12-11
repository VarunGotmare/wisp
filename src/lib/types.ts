// Mirrors the serialised Rust types in src-tauri/src/providers/mod.rs and
// src-tauri/src/search.rs. Keep in sync.

export type SystemCommand = "lock" | "sleep" | "restart" | "shutdown" | "emptyRecycleBin";

export type Scope = "all" | "apps" | "files" | "commands" | "color";

export type Action =
  | { type: "launch"; target: string }
  | { type: "copy"; text: string }
  | { type: "system"; command: SystemCommand }
  | { type: "openUrl"; url: string }
  | { type: "reveal"; path: string }
  | { type: "runAsAdmin"; path: string }
  | { type: "indexDrives" }
  | { type: "pickColor" }
  /** UI only: opens the colour view. */
  | { type: "showColor"; hex: string }
  /** Opens the tray flyout, where the brightness sliders are. */
  | { type: "showBrightness" }
  /** Opens the Settings window. */
  | { type: "showSettings" }
  /** UI only: switches scope, never sent to the backend. */
  | { type: "scope"; scope: Scope };

export type ResultKind =
  | "app"
  | "calc"
  | "system"
  | "web"
  | "file"
  | "folder"
  | "scope"
  | "color"
  | "picker";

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

export type Theme = "system" | "light" | "dark";
export type Accent = "mint" | "blue" | "graphite";

/** Which index searches files. */
export type FilesBackend = "auto" | "everything" | "wisp";

export interface Settings {
  hotkey: string;
  maxResults: number;
  fullDriveIndex: boolean;
  filesBackend: FilesBackend;
  colorHotkey: string;
  colorFormat: ColorFormat;
  colorAutoCopy: boolean;
  /** Shortcuts for brightness up and down; empty when off. */
  brightnessUpHotkey: string;
  brightnessDownHotkey: string;
  /** Percent of a monitor's range one press moves. */
  brightnessStep: number;
  /** The tray flyout moves all monitors with one slider. */
  brightnessLinked: boolean;
  theme: Theme;
  accent: Accent;
  /** Folders or `**\name` patterns kept out of file results. */
  excludedFolders: string[];
  /** The search bar docked to Open / Save / Browse dialogs. */
  dialogBar: { enabled: boolean };
  /** The search bar docked to File Explorer windows. */
  explorerBar: { enabled: boolean };
  /** Focuses the docked bar from a dialog or Explorer; empty is off. */
  activationKey: string;
  /** Look for a newer Wisp on startup and every 6 hours. */
  autoUpdate: boolean;
}

/** Mirrors `brightness::MonitorInfo`. */
export interface Monitor {
  id: string;
  name: string;
  kind: "internal" | "external";
  value: number;
  min: number;
  max: number;
  /** False when the monitor answers neither DDC/CI nor WMI. */
  supported: boolean;
}

/** HDR on a monitor that supports it; `id` is the brightness monitor id. */
/** Mirrors `awake::AwakeStatus`. */
export interface AwakeStatus {
  on: boolean;
  /** When it stops, ms since the epoch; null while on means until turned off. */
  until: number | null;
}

/** Mirrors `audio::AudioDevice`. */
export interface AudioDevice {
  id: string;
  name: string;
  default: boolean;
}

/** Mirrors `audio::AudioState`. */
export interface AudioState {
  outputs: AudioDevice[];
  inputs: AudioDevice[];
  /** Default output's volume in percent; null without an output. */
  volume: number | null;
  muted: boolean;
}

export interface HdrInfo {
  id: string;
  enabled: boolean;
}

/** What the docked bar sits on. */
export type DockKind = "dialog" | "explorer";

/** Mirrors `launcher::Status`: how a global shortcut is listened for. */
export type ShortcutState =
  | { state: "active" }
  | { state: "hook" }
  | { state: "unset" }
  | { state: "failed"; error: string };

export interface ShortcutStatuses {
  launcher: ShortcutState;
  color: ShortcutState;
  brightnessUp: ShortcutState;
  brightnessDown: ShortcutState;
}

/** Mirrors `power::PowerAction`. */
export type PowerAction = "lock" | "sleep" | "sign-out" | "restart" | "shut-down";

/** Mirrors `updates::UpdateInfo`. */
export interface UpdateInfo {
  version: string;
  notes: string | null;
}

export interface AppInfo {
  version: string;
  installDir: string;
}

export type ColorFormat = "hex" | "rgb" | "hsl" | "hsv" | "oklch" | "cmyk" | "css" | "xaml";

/** Mirrors `color::Info` in src-tauri/src/color.rs. */
export interface ColorInfo {
  hex: string;
  hsl: [number, number, number];
  formats: { id: ColorFormat; label: string; value: string }[];
  contrastWhite: number;
  contrastBlack: number;
  /** Darkest to lightest, the colour itself in the middle. */
  ramp: string[];
}

export interface Picked {
  hex: string;
  copied: string | null;
}

export interface IndexStatus {
  /** Whole drives are searched, not just the user's folders. */
  drives: boolean;
  indexing: boolean;
  files: number;
  problem: string | null;
  /** The index answering now. */
  backend: "Everything" | "Spotlight" | "Wisp";
  /** Why the wanted system engine is not used. */
  missing: "notInstalled" | "notRunning" | null;
}
