import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Tauri expects a fixed port and no screen clearing.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: "es2022",
    // CodeMirror goes in its own chunk, loaded only when a file is opened.
    chunkSizeWarningLimit: 600,
  },
  // app.css is processed so the contrast test can import it with ?raw.
  test: { environment: "node", include: ["src/**/*.test.ts"], css: { include: [/app\.css/] } },
});
