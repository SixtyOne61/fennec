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
    // A module imported statically somewhere and dynamically elsewhere is in
    // the main bundle anyway (ADR-0002): fail the build instead of a warning.
    rollupOptions: {
      onwarn(warning, warn) {
        if (warning.code === "INEFFECTIVE_DYNAMIC_IMPORT") {
          throw new Error(warning.message);
        }
        warn(warning);
      },
    },
  },
  // app.css is processed so the contrast test can import it with ?raw.
  test: { environment: "node", include: ["src/**/*.test.ts"], css: { include: [/app\.css/] } },
});
