import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import SettingsScreen, { ReviewBudget } from "./settings";

vi.mock("@tanstack/react-router", () => ({ Link: ({ to, hash, children }: { to: string; hash?: string; children: string }) => <a href={hash ? `${to}#${hash}` : to}>{children}</a> }));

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

  it("tells a browser without a key to make the first one on the server's computer", async () => {
    vi.stubGlobal("fetch", vi.fn(async (path: string, init?: RequestInit) => new Response(JSON.stringify(answer(path, init?.method ?? "GET")))));
    render(
      <QueryClientProvider client={new QueryClient()}>
        <SettingsScreen />
      </QueryClientProvider>,
    );
    expect(await screen.findByText("lumen key create <name>", {}, { timeout: 8000 })).toBeDefined();
    expect(screen.queryByRole("button", { name: "Create" })).toBeNull();
  });

  it("shows a new key whole and copies it even without a clipboard", async () => {
    localStorage.setItem("lumen.apiKey", "lmn_saved");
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

describe("SettingsScreen in the desktop app", () => {
  afterEach(() => {
    cleanup();
    localStorage.clear();
    vi.unstubAllGlobals();
  });

  it("says the app signs in by itself and asks for no key", async () => {
    vi.stubGlobal("lumenStartSecret", Promise.resolve("start-secret"));
    vi.stubGlobal("fetch", vi.fn(async (path: string, init?: RequestInit) => new Response(JSON.stringify(answer(path, init?.method ?? "GET")))));
    render(
      <QueryClientProvider client={new QueryClient()}>
        <SettingsScreen />
      </QueryClientProvider>,
    );
    expect(await screen.findByText("this app signs in by itself", {}, { timeout: 8000 })).toBeDefined();
    expect(screen.getByText("No keys. Only this app can use the server.")).toBeDefined();
    expect(screen.queryByLabelText("API key")).toBeNull();
    fireEvent.change(screen.getByPlaceholderText("Key name, e.g. laptop-cli"), { target: { value: "laptop" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await screen.findByText(made.key, {}, { timeout: 8000 });
    expect(localStorage.getItem("lumen.apiKey")).toBeNull();
  });
});

describe("ReviewBudget", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows the daily budget and saves a new one", async () => {
    const puts: unknown[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (_path: string, init?: RequestInit) => {
        if (init?.method === "PUT") {
          puts.push(JSON.parse(String(init.body)));
          return new Response(JSON.stringify({ daily_budget: 25, default_daily_budget: 10, max_daily_budget: 1000 }));
        }
        return new Response(JSON.stringify({ daily_budget: 10, default_daily_budget: 10, max_daily_budget: 1000 }));
      }),
    );
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <ReviewBudget />
      </QueryClientProvider>,
    );
    const input = await screen.findByLabelText("Claims per person per day");
    expect(input).toHaveValue(10);
    const save = screen.getByRole("button", { name: "Save" });
    expect(save).toBeDisabled();
    fireEvent.change(input, { target: { value: "25" } });
    fireEvent.click(save);
    await waitFor(() => expect(puts).toEqual([{ daily_budget: 25 }]));
    fireEvent.change(input, { target: { value: "5000" } });
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
  });
});

describe("SettingsScreen with OpenAI", () => {
  afterEach(() => {
    cleanup();
    localStorage.clear();
    vi.unstubAllGlobals();
  });

  it("says the real service is not yet tried, and not for a person's own address", async () => {
    const openai = { name: "openai", base_url: "https://api.openai.com/v1", model: "m", local: false, has_key: true, available: true, breaker: "closed", named_only: false };
    const own = { ...openai, name: "mine", base_url: "http://127.0.0.1:8000/v1", local: true };
    vi.stubGlobal("fetch", vi.fn(async (path: string, init?: RequestInit) => new Response(JSON.stringify(path === "/v1/settings" ? { ...settings, providers: [openai, own] } : answer(path, init?.method ?? "GET")))));
    render(
      <QueryClientProvider client={new QueryClient()}>
        <SettingsScreen />
      </QueryClientProvider>,
    );
    expect(await screen.findByText("mine", {}, { timeout: 8000 })).toBeDefined();
    expect(screen.getAllByText("Not yet tried with the real service")).toHaveLength(1);
  });
});
