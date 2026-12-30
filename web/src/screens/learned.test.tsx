import { QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { createClient } from "@/api/client";
import type { Learned } from "@/api/types";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "@/router";

const slow = { timeout: 8000 };
const projects = [
  { id: "garden", name: "Garden", status: "active" },
  { id: "house", name: "House", status: "active" },
];
const change = { id: "c1", action: "promoted" as const, order_id: "order-7", by_lumen: true, at: 1_790_000_000_000, score_before: 0.6, score_after: 0.72, comparisons: 40, weights: {}, can_undo: true };
const learned = (more: Partial<Learned> = {}): Learned => ({
  available: true,
  enabled: true,
  signals: { signals: 12, more: false, strong: 5, medium: 4, weak: 3, kinds: {}, latest: null },
  trial: null,
  changes: [change],
  ...more,
});

let stored: Learned;
let sent: { method: string; path: string; body?: unknown }[] = [];

async function answer(url: string, init?: RequestInit) {
  const method = init?.method ?? "GET";
  const path = url.split("?")[0]!;
  const json = (body: unknown) => new Response(JSON.stringify(body));
  if (path === "/v1/projects") return json(projects);
  if (method !== "GET") sent.push({ method, path, ...(init?.body && { body: JSON.parse(String(init.body)) as unknown }) });
  if (path.endsWith("/ranking/undo")) {
    stored = learned({ changes: [{ ...change, can_undo: false }] });
    return json({});
  }
  if (path.endsWith("/learned/enabled")) stored = learned({ enabled: false });
  if (method === "DELETE") stored = learned({ changes: [], signals: { signals: 0, more: false, strong: 0, medium: 0, weak: 0, kinds: {} } });
  if (path.includes("/learned")) return json(stored);
  return json([]);
}

const open = async (path = "/memory") => {
  const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: [path] }) });
  render(
    <QueryClientProvider client={createClient()}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
  return within(await screen.findByRole("region", { name: "What Lumen learned" }, slow));
};

describe("What Lumen learned", () => {
  beforeAll(() => {
    window.scrollTo = () => {};
  });
  beforeEach(() => {
    stored = learned();
    sent = [];
    vi.stubGlobal("fetch", vi.fn(answer));
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("says what changed and why, and undoes it", async () => {
    const section = await open();
    await section.findByText(/came first in 60% with the earlier order and 72% with the new one\. Learned from 40 comparisons\./, {}, slow);
    section.getByText("12 signals from your work · 5 strong, 4 medium, 3 weak");
    fireEvent.click(section.getByRole("button", { name: "Undo this change" }));
    await waitFor(() => expect(section.queryByRole("button", { name: "Undo this change" })).toBeNull(), slow);
    expect(sent).toEqual([{ method: "POST", path: "/v1/projects/garden/ranking/undo", body: { champion: "order-7" } }]);
  });

  it("switches learning off and says what that means", async () => {
    const section = await open();
    fireEvent.click(await section.findByRole("checkbox", { name: "Learn from this project" }, slow));
    await section.findByText(/the order learned here is not used/, {}, slow);
    expect(sent).toEqual([{ method: "PUT", path: "/v1/projects/garden/learned/enabled", body: { enabled: false } }]);
  });

  it("forgets only after the loss is confirmed", async () => {
    const section = await open("/memory?project=house");
    fireEvent.click(await section.findByRole("button", { name: "Forget what was learned" }, slow));
    screen.getByText(/nothing you did before now is learned from again/);
    expect(sent).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Forget it" }));
    await section.findByText("Nothing to learn from yet.", {}, slow);
    expect(sent).toEqual([{ method: "DELETE", path: "/v1/projects/house/learned" }]);
  });

  it("reports that results got worse, and says it when there was nothing to undo", async () => {
    stored = learned({ alarm: { at: 1_790_000_000_000, order_id: null }, changes: [] });
    const section = await open();
    expect(await section.findByRole("alert", {}, slow)).toHaveTextContent("got worse on");
    expect(section.getByRole("alert")).toHaveTextContent("There was no learned order to undo.");
  });
});

describe("a project whose results got worse", () => {
  beforeEach(() => {
    stored = learned({ alarm: { at: 1_790_000_000_000, order_id: "order-7" } });
    vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => {
      if (url === "/v1/projects/garden") return new Response(JSON.stringify({ ...projects[0], goal: "", instructions: "", llm_policy: "local_only" }));
      if (url === "/v1/projects/garden/collections") return new Response(JSON.stringify({ collections: [], hidden: 0 }));
      return answer(url, init);
    }));
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("says so on the project page and leads to what was learned", async () => {
    const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: ["/projects/garden"] }) });
    render(
      <QueryClientProvider client={createClient()}>
        <TooltipProvider>
          <RouterProvider router={app} />
        </TooltipProvider>
      </QueryClientProvider>,
    );
    expect(await screen.findByRole("alert", {}, slow)).toHaveTextContent("Lumen went back to the earlier search order.");
    expect(screen.getByRole("link", { name: "See what Lumen learned" })).toHaveAttribute("href", "/memory?project=garden");
  });
});
