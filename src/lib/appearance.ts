// Follows Windows: light/dark on <html data-theme>, and the solid fallback
// (data-glass="off") when transparency effects are off or battery saver is on.
// data-corners="native" if the window could not get its own rounded backdrop.
// The Theme and Accent chosen in Settings override Windows' light/dark and the
// default accent, in every window, as soon as they change.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, onSettingsChanged } from "./api";
import type { Accent, Settings, Theme } from "./types";

const lightQuery = () => window.matchMedia("(prefers-color-scheme: light)");

let theme: Theme = "system";
/** Windows says it, until the webview reports a change. */
let windowsLight = lightQuery().matches;

const paint = () => {
  const light = theme === "system" ? windowsLight : theme === "light";
  document.documentElement.dataset.theme = light ? "light" : "dark";
};

const setLook = (settings: Pick<Settings, "theme" | "accent">) => {
  theme = settings.theme;
  const accent: Accent = settings.accent;
  // Mint is the tokens' own default.
  if (accent === "mint") delete document.documentElement.dataset.accent;
  else document.documentElement.dataset.accent = accent;
  paint();
};

export async function refreshGlass() {
  const root = document.documentElement.dataset;
  const look = await api.appearance().catch(() => ({ glass: false, roundedBackdrop: false }));
  root.glass = look.glass ? "on" : "off";
  root.corners = look.roundedBackdrop ? "liquid" : "native";
}

/** `refresh`: how often the glass is re-read (it has no web event), e.g. when
 *  the window is shown. */
export function followWindowsAppearance(refresh?: (again: () => void) => void) {
  const query = lightQuery();
  paint();
  query.addEventListener("change", (e) => {
    windowsLight = e.matches;
    paint();
  });
  getCurrentWindow()
    .onThemeChanged(({ payload }) => {
      windowsLight = payload === "light";
      paint();
    })
    .catch(() => {});
  api.getSettings().then(setLook, () => {});
  onSettingsChanged(setLook);

  refreshGlass();
  refresh?.(refreshGlass);
}
