import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
// Bundled OFL fonts (licence text ships in each package); no network.
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/500.css";
import { followWindowsAppearance } from "../lib/appearance";
import "../styles/tokens.css";
import "../styles/surfaces.css";
import "./settings.css";
import { tracePaint, traceMark } from "../lib/trace";
import Settings from "./Settings";

followWindowsAppearance((again) => {
  // Transparency effects and battery saver have no web event: re-read when
  // the window comes back into focus.
  window.addEventListener("focus", again);
});

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Settings />
  </StrictMode>,
);

traceMark("settings", "page script running");
tracePaint("settings");
