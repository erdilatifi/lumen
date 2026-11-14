import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig(({ mode }) => ({
  base: mode === "replay" ? "./" : "/",
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  define: { __REPLAY__: JSON.stringify(mode === "replay") },
  server: {
    port: 5173,
    proxy: {
      "/v1": "http://127.0.0.1:7700",
      "/health": "http://127.0.0.1:7700",
      "/ready": "http://127.0.0.1:7700",
      "/mcp": "http://127.0.0.1:7700",
    },
  },
  build: {
    chunkSizeWarningLimit: 800,
    rolldownOptions: {
      output: {
        codeSplitting: { groups: [{ name: "three", test: /node_modules[\\/]three[\\/]/ }] },
      },
    },
  },
  test: { environment: "jsdom", globals: false, setupFiles: ["./src/test/setup.ts"] },
}));
