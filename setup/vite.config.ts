import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Wisp Setup's page. Shares the app's tokens, fonts and packages (../src, the
// root node_modules) but builds on its own, into setup/dist. npm runs scripts
// from the repo root, which `root` is relative to.
export default defineConfig({
  root: "setup",
  plugins: [react()],
  clearScreen: false,
  server: { port: 1421, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
});
