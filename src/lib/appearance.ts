// Follows Windows: light/dark on <html data-theme>, and the solid fallback
// (data-glass="off") when transparency effects are off or blur is missing.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, onLauncher } from "./api";

const setTheme = (light: boolean) => {
  document.documentElement.dataset.theme = light ? "light" : "dark";
};

async function refreshGlass() {
  const supported = CSS.supports("backdrop-filter", "blur(1px)");
  const enabled = supported && (await api.glassEnabled().catch(() => false));
  document.documentElement.dataset.glass = enabled ? "on" : "off";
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
