import { expect, test } from "vitest";
import { proxy } from "./vite.config";

test("the dev proxy keeps the browser's host so the server's same-origin check passes", () => {
  expect(Object.keys(proxy)).toEqual(["/v1", "/health", "/ready", "/mcp"]);
  for (const entry of Object.values(proxy)) {
    expect(entry.changeOrigin).toBe(false);
  }
});
