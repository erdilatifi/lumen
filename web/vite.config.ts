import { availableParallelism } from "node:os";
import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

const api = { target: process.env.LUMEN_API ?? "http://127.0.0.1:7700", changeOrigin: false };

export const proxy = { "/v1": api, "/health": api, "/ready": api, "/mcp": api };

export default defineConfig(({ mode }) => ({
  base: mode === "replay" ? "./" : "/",
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  define: { __REPLAY__: JSON.stringify(mode === "replay") },
  server: {
    port: 5173,
    proxy,
  },
  build: { chunkSizeWarningLimit: 1200 },
  test: {
    environment: "jsdom",
    globals: false,
    setupFiles: ["./src/test/setup.ts"],
    maxWorkers: Math.min(4, availableParallelism()),
  },
}));
