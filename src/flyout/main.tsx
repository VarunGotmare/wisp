import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
// Bundled OFL fonts (licence text ships in each package); no network.
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/500.css";
import { listen } from "@tauri-apps/api/event";
import { tracePaint } from "../lib/trace";
import { followWindowsAppearance } from "../lib/appearance";
import "../styles/tokens.css";
import "../styles/surfaces.css";
import "./flyout.css";
import Flyout from "./Flyout";

// Transparency effects and battery saver have no web event: re-read on show.
followWindowsAppearance((again) => void listen("flyout://shown", again));

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Flyout />
  </StrictMode>,
);
tracePaint("startup", "flyout page painted");
