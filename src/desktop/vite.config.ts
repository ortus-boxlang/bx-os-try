import { defineConfig } from "vite";

// Tauri serves ui/dist in a build and http://localhost:1420 in development.
export default defineConfig({
  root: "ui",
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true, target: "es2022" },
});
