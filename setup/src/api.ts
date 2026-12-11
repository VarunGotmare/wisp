import { invoke } from "@tauri-apps/api/core";

export interface Info {
  version: string;
  sizeMb: number;
  defaultDir: string;
  installed: { dir: string; version: string } | null;
  mode: "install" | "uninstall";
  hotkeyFree: boolean;
  hasPayload: boolean;
  glass: boolean;
}

export interface Progress {
  state: "idle" | "running" | "done" | "failed" | "cancelled";
  pct: number;
  step: string;
  error: string | null;
}

// Wisp Setup's own commands; the window is granted nothing else.
export const api = {
  info: () => invoke<Info>("info"),
  ready: () => invoke<void>("ready"),
  window: (action: "drag" | "minimize" | "close") => invoke<void>("window_action", { action }),
  pickFolder: (current: string) => invoke<string | null>("pick_folder", { current }),
  checkDir: (dir: string) => invoke<string>("check_dir", { dir }),
  install: (dir: string, autostart: boolean, desktop: boolean) =>
    invoke<void>("install", { dir, autostart, desktop }),
  uninstall: (deleteData: boolean) => invoke<void>("uninstall", { deleteData }),
  progress: () => invoke<Progress>("progress"),
  launch: () => invoke<void>("launch"),
  openLicence: () => invoke<void>("open_licence"),
};
