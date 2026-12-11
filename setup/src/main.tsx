import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
// Bundled OFL fonts, as in the app; no network.
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/500.css";
import "../../src/styles/tokens.css";
import "../../src/styles/surfaces.css";
import "./setup.css";
import Setup from "./Setup";

// Light or dark follows Windows, like Wisp.
const light = window.matchMedia("(prefers-color-scheme: light)");
const paint = () => (document.documentElement.dataset.theme = light.matches ? "light" : "dark");
paint();
light.addEventListener("change", paint);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Setup />
  </StrictMode>,
);
