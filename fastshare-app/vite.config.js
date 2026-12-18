import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// ⚡ Port Vite configurable via VITE_PORT (défaut 1420)
const PORT = parseInt(process.env.VITE_PORT || "1420", 10);

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: PORT, strictPort: true },
  envPrefix: ["VITE_", "TAURI_"],
  build: { target: "es2021", minify: "esbuild", sourcemap: false },
});
