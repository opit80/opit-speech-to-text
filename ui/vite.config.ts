import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [svelte()],
  // Keep Rust/Tauri CLI output visible.
  clearScreen: false,
  server: {
    // Must match build.devUrl in crates/app/tauri.conf.json.
    port: 5173,
    strictPort: true,
    // app-preview.html reads the service catalogue.
    fs: { allow: [".", "../crates/core/src/cleanup"] },
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    // WebView2 (Chromium) on Windows.
    target: "chrome105",
  },
  test: {
    // Only pure modules are unit-tested; they need no DOM.
    environment: "node",
    include: ["src/**/*.test.ts"],
  },
});
