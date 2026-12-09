import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { DockBar } from "./components/DockBar";
// Bundled OFL fonts (licence text ships in each package); no network.
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/inter/700.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/500.css";
import { onLauncher } from "./lib/api";
import { tracePaint } from "./lib/trace";
import { followWindowsAppearance } from "./lib/appearance";
import "./styles/tokens.css";
import "./styles/app.css";
import "./styles/dock.css";

// The same page serves the launcher and the bar docked to dialogs.
const dock = new URLSearchParams(location.search).get("view") === "dock";
if (dock) document.documentElement.dataset.view = "dock";

// Transparency effects and battery saver have no web event; the launcher
// re-reads them each time it opens.
followWindowsAppearance((again) => void onLauncher("shown", again));

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {dock ? <DockBar /> : <App />}
  </StrictMode>,
);
tracePaint("startup", "launcher/dock page painted");
