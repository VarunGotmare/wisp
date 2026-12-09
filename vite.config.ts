import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri expects a fixed dev port and must not clear the terminal (Rust logs).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  // Three pages: the launcher (and the docked bar), the tray flyout and Settings.
  build: {
    target: "es2022",
    outDir: "dist",
    rollupOptions: {
      input: {
        main: "index.html",
        flyout: "flyout.html",
        settings: "settings.html",
      },
    },
  },
});
