import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import SettingsScreen from "./settings";

const settings = {
  version: "0.0.0",
  auth_required: true,
  uptime_s: 60,
  providers: [],
  vector_backend: "sqlite",
  calibration: { calibrated: false, target_risk: 0.05, threshold: 0.5, source: "default" },
  pipeline: {
    name: "default",
    chunker: { kind: "semantic", max_tokens: 1, overlap_tokens: 0 },
    embedder: "e",
    retrieval: { dense_k: 1, keyword_k: 1, fused_k: 1 },
    rerank: { enabled: false, model: "r", top_n: 1 },
    pack: { budget_tokens: 1 },
    verify: { enabled: false, model: "v" },
  },
};

const made = { id: "k1", name: "laptop", prefix: "lmn_1234", revoked: false, created_at: 0, last_used_at: null, key: "lmn_1234567890abcdef" };

function answer(path: string, method: string): unknown {
  if (path === "/v1/settings") return settings;
  if (path === "/v1/keys") return method === "POST" ? made : [];
  if (path === "/v1/collections") return [];
  return null;
}

describe("SettingsScreen", () => {
  afterEach(() => {
    cleanup();
    localStorage.clear();
    vi.unstubAllGlobals();
  });

  it("shows a new key whole and copies it even without a clipboard", async () => {
    vi.stubGlobal("fetch", vi.fn(async (path: string, init?: RequestInit) => new Response(JSON.stringify(answer(path, init?.method ?? "GET")))));
    vi.stubGlobal("navigator", { clipboard: undefined });
    render(
      <QueryClientProvider client={new QueryClient()}>
        <SettingsScreen />
      </QueryClientProvider>,
    );
    fireEvent.change(await screen.findByPlaceholderText("Key name, e.g. laptop-cli", {}, { timeout: 8000 }), { target: { value: "laptop" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    const shown = await screen.findByText(made.key, {}, { timeout: 8000 });
    expect(shown.className).toContain("break-all");
    expect(() => fireEvent.click(screen.getByRole("button", { name: "Copy key" }))).not.toThrow();
  });
});
