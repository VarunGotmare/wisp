// Follows Windows: light/dark on <html data-theme>, and the solid fallback
// (data-glass="off") when transparency effects are off or battery saver is on.
// data-corners="native" if the window could not get its own rounded backdrop.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, onLauncher } from "./api";

const setTheme = (light: boolean) => {
  document.documentElement.dataset.theme = light ? "light" : "dark";
};

async function refreshGlass() {
  const root = document.documentElement.dataset;
  const look = await api.appearance().catch(() => ({ glass: false, roundedBackdrop: false }));
  root.glass = look.glass ? "on" : "off";
  root.corners = look.roundedBackdrop ? "liquid" : "native";
}

export function followWindowsAppearance() {
  const light = window.matchMedia("(prefers-color-scheme: light)");
  setTheme(light.matches);
  light.addEventListener("change", (e) => setTheme(e.matches));
  getCurrentWindow()
    .onThemeChanged(({ payload }) => setTheme(payload === "light"))
    .catch(() => {});

  refreshGlass();
  // Transparency effects and battery saver have no web event; they are
  // re-read each time the launcher opens.
  onLauncher("shown", refreshGlass);
}
