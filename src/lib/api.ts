// Typed wrappers around the Tauri commands and events.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  Accent,
  Action,
  AppInfo,
  AudioState,
  AwakeStatus,
  ColorFormat,
  DockKind,
  ColorInfo,
  FilesBackend,
  IndexStatus,
  HdrInfo,
  Monitor,
  Picked,
  ResultItem,
  Scope,
  Settings,
  PowerAction,
  ShortcutStatuses,
  Theme,
  UpdateInfo,
} from "./types";

/** Shows direction overrides, which can make `x.exe` read as `x.pdf`. */
const visible = (text: string) => text.replace(/[\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, "\ufffd");

export const api = {
  search: (query: string, scope: Scope) =>
    invoke<ResultItem[]>("search", { query, scope }).then((items) =>
      items.map((i) => ({ ...i, title: visible(i.title), subtitle: visible(i.subtitle) })),
    ),
  appearance: () => invoke<{ glass: boolean; roundedBackdrop: boolean }>("appearance"),
  runAction: (id: string, action: Action) => invoke<void>("run_action", { id, action }),
  hide: () => invoke<void>("hide_launcher"),
  focus: () => invoke<void>("focus_launcher"),
  getSettings: () => invoke<Settings>("get_settings"),
  setHotkey: (hotkey: string) => invoke<Settings>("set_hotkey", { hotkey }),
  setDriveIndex: (enabled: boolean) => invoke<Settings>("set_drive_index", { enabled }),
  setFilesBackend: (backend: FilesBackend) => invoke<Settings>("set_files_backend", { backend }),
  /** Drags a file, folder or app out; resolves true if it was dropped somewhere. */
  startDrag: (id: string, target: string) => invoke<boolean>("start_drag", { id, target }),
  pickColor: () => invoke<void>("start_color_pick"),
  colorInfo: (input: string) => invoke<ColorInfo | null>("color_info", { input }),
  colorFromHsl: (h: number, s: number, l: number) => invoke<ColorInfo>("color_from_hsl", { h, s, l }),
  colorHistory: () => invoke<string[]>("color_history"),
  clearColorHistory: () => invoke<string[]>("clear_color_history"),
  copyColor: (hex: string, format: ColorFormat) => invoke<void>("copy_color", { hex, format }),
  setColorOptions: (format: ColorFormat, autoCopy: boolean) =>
    invoke<Settings>("set_color_options", { format, autoCopy }),
  setColorHotkey: (hotkey: string) => invoke<Settings>("set_color_hotkey", { hotkey }),
  shortcutStatus: () => invoke<ShortcutStatuses>("shortcut_status"),
  brightnessList: () => invoke<Monitor[]>("brightness_list"),
  /** `value` is in the monitor's own range; the backend sends only the latest. */
  brightnessSet: (id: string, value: number) => invoke<void>("brightness_set", { id, value }),
  /** `value` is a percentage of each monitor's range. */
  brightnessSetAll: (value: number) => invoke<void>("brightness_set_all", { value }),
  /** HDR state of the monitors that support it, by brightness monitor id. */
  hdrList: () => invoke<HdrInfo[]>("hdr_list"),
  hdrSet: (id: string, on: boolean) => invoke<void>("hdr_set", { id, on }),
  awakeStatus: () => invoke<AwakeStatus>("awake_status"),
  /** Keeps the PC awake for 30, 60 or 120 minutes, or until turned off (null). */
  awakeStart: (minutes: number | null) => invoke<AwakeStatus>("awake_start", { minutes }),
  awakeStop: () => invoke<AwakeStatus>("awake_stop"),
  audioState: () => invoke<AudioState>("audio_state"),
  audioSetDefault: (id: string, input: boolean) => invoke<void>("audio_set_default", { id, input }),
  audioSetVolume: (value: number) => invoke<void>("audio_set_volume", { value }),
  audioSetMute: (muted: boolean) => invoke<void>("audio_set_mute", { muted }),
  setBrightnessHotkey: (up: boolean, hotkey: string) =>
    invoke<Settings>("set_brightness_hotkey", { up, hotkey }),
  setBrightnessOptions: (linked: boolean, step: number) =>
    invoke<Settings>("set_brightness_options", { linked, step }),
  setAppearance: (theme: Theme, accent: Accent) => invoke<Settings>("set_appearance", { theme, accent }),
  setExcludedFolders: (folders: string[]) => invoke<Settings>("set_excluded_folders", { folders }),
  autostartEnabled: () => invoke<boolean>("autostart_enabled"),
  setAutostart: (enabled: boolean) => invoke<boolean>("set_autostart", { enabled }),
  resetSettings: () => invoke<Settings>("reset_settings"),
  openLauncher: () => invoke<void>("open_launcher"),
  openSettings: (section?: string) => invoke<void>("open_settings", { section: section ?? null }),
  quit: () => invoke<void>("quit_app"),
  powerAction: (action: PowerAction) => invoke<void>("power_action", { action }),
  /** The newer version the last check found, or null. */
  updateStatus: () => invoke<UpdateInfo | null>("update_status"),
  updateCheck: () => invoke<UpdateInfo | null>("update_check"),
  setAutoUpdate: (enabled: boolean) => invoke<Settings>("set_auto_update", { enabled }),
  /** Copies a colour in the default format; resolves to the text copied. */
  copyColorText: (hex: string) => invoke<string>("copy_color_text", { hex }),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  openRepository: () => invoke<void>("open_repository"),
  openEverythingSite: () => invoke<void>("open_everything_site"),
  appInfo: () => invoke<AppInfo>("app_info"),
  flyoutFit: (height: number) => invoke<void>("flyout_fit", { height }),
  flyoutHide: () => invoke<void>("flyout_hide"),
  indexStatus: () => invoke<IndexStatus>("index_status"),
  dockSearch: (query: string) => invoke<ResultItem[]>("dock_search", { query }),
  dockList: (which: "favourites" | "recent") => invoke<ResultItem[]>("dock_list", { which }),
  dockToggleFavourite: (path: string) => invoke<boolean>("dock_toggle_favourite", { path }),
  /** Sends the dialog or Explorer window to a folder; `direct` opens a file at once. */
  dockOpen: (path: string, direct: boolean) => invoke<void>("dock_open", { path, direct }),
  dockRelease: () => invoke<void>("dock_release"),
  dockFit: (height: number) => invoke<void>("dock_fit", { height }),
  dockTarget: () => invoke<DockKind | null>("dock_target"),
  dockOpenWisp: (settings: boolean) => invoke<void>("dock_open_wisp", { settings }),
  setDockOptions: (dialogBar: boolean, explorerBar: boolean, activationKey: string) =>
    invoke<Settings>("set_dock_options", { dialogBar, explorerBar, activationKey }),
  /** Fits the (transparent) window and its blur to the card's height. */
  setHeight: (height: number) => invoke<void>("fit_window", { height }),
};

export type LauncherEvent = "shown" | "hidden" | "open-settings";

export function onColorPicked(handler: (picked: Picked) => void): Promise<UnlistenFn> {
  return listen<Picked>("launcher://color", (e) => handler(e.payload));
}

export function onLauncher(event: LauncherEvent, handler: () => void): Promise<UnlistenFn> {
  return listen(`launcher://${event}`, handler);
}

/** The monitor list or a value changed (also after writes finish). */
export function onBrightnessChanged(handler: (monitors: Monitor[]) => void): Promise<UnlistenFn> {
  return listen<Monitor[]>("brightness://changed", (e) => handler(e.payload));
}

export type DockEvent = "target" | "detached" | "focus";

export function onDock<T = unknown>(event: DockEvent, handler: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(`dock://${event}`, (e) => handler(e.payload));
}

/** Settings changed anywhere (every window applies them live). */
export function onSettingsChanged(handler: (settings: Settings) => void): Promise<UnlistenFn> {
  return listen<Settings>("settings://changed", (e) => handler(e.payload));
}

/** A check (startup, every 6 hours, or Settings' button) finished. */
export function onUpdateStatus(handler: (update: UpdateInfo | null) => void): Promise<UnlistenFn> {
  return listen<UpdateInfo | null>("update://status", (e) => handler(e.payload));
}
