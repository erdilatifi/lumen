import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { UsageCard } from "./usage-card";

const total = {
  connection_id: "c1",
  provider: "openai",
  model: "m",
  calls: 2,
  calls_without_tokens: 2,
  calls_without_cost: 2,
  input_tokens: null,
  output_tokens: null,
  cost_usd: null,
  estimated_usd: 0,
};

const usage = {
  today: [total],
  month: [],
  limits: [{ connection_id: "c1", period: "day", amount_usd: 2, action: "stop", spent_usd: 2.5, calls_without_cost: 0, reached: true }],
};

function served(sent: { path: string; method: string; body?: unknown }[]) {
  return vi.fn(async (path: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    sent.push({ path, method, body: init?.body ? JSON.parse(String(init.body)) : undefined });
    if (method !== "GET") return new Response(null, { status: 204 });
    if (path === "/v1/usage") return new Response(JSON.stringify(usage));
    if (path === "/v1/usage/summary") return new Response(JSON.stringify({ text: "days used: 3" }));
    return new Response(JSON.stringify([{ id: "c1", label: "Work key" }]));
  });
}

function show() {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <UsageCard />
    </QueryClientProvider>,
  );
}

describe("UsageCard", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("says unknown rather than zero and marks a reached limit", async () => {
    vi.stubGlobal("fetch", served([]));
    show();
    expect(await screen.findByText(/in unknown · out unknown · cost unknown/, {}, { timeout: 8000 })).toBeDefined();
    expect(await screen.findByText("limit reached")).toBeDefined();
  });

  it("says how much of a sum is estimated and that proxy questions are not stopped", async () => {
    vi.stubGlobal("fetch", served([]));
    const first = usage.today[0]!;
    usage.today = [{ ...first, calls_without_cost: 0, input_tokens: 90, output_tokens: 10, cost_usd: 3, estimated_usd: 2 } as unknown as typeof total];
    show();
    expect(await screen.findByText("$2.00 of this is an estimate", {}, { timeout: 8000 })).toBeDefined();
    expect(screen.getByText("2 calls sent no token counts, so their tokens are estimates")).toBeDefined();
    expect(screen.getByText(/through the Lumen proxy are counted, but no limit stops them/)).toBeDefined();
    usage.today = [first];
  });

  it("saves and removes a limit for a connection", async () => {
    const sent: { path: string; method: string; body?: unknown }[] = [];
    vi.stubGlobal("fetch", served(sent));
    show();
    fireEvent.change(await screen.findByLabelText("Limit in USD for Work key, per month", {}, { timeout: 8000 }), { target: { value: "20" } });
    fireEvent.click(screen.getByRole("button", { name: "Save limit for Work key, per month" }));
    fireEvent.click(screen.getByRole("button", { name: "Remove limit for Work key, per day" }));
    await waitFor(() => expect(sent).toContainEqual({ path: "/v1/connections/c1/limits/month", method: "PUT", body: { amount_usd: 20, action: "stop" } }));
    await waitFor(() => expect(sent.some((s) => s.method === "DELETE" && s.path === "/v1/connections/c1/limits/day")).toBe(true));
  });

  it("copies the summary and sends nothing by itself", async () => {
    const copied: string[] = [];
    const sent: { path: string; method: string }[] = [];
    vi.stubGlobal("fetch", served(sent));
    vi.stubGlobal("navigator", { clipboard: { writeText: async (text: string) => void copied.push(text) } });
    show();
    expect(sent.some((s) => s.path === "/v1/usage/summary")).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Copy my usage summary" }));
    expect(await screen.findByText("Copied. Nothing was sent.", {}, { timeout: 8000 })).toBeDefined();
    expect(copied).toEqual(["days used: 3"]);
    expect(sent.every((s) => s.method === "GET")).toBe(true);
  });
});
