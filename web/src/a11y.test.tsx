import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { StateIcon } from "@/components/evidence/state";
import { TooltipProvider } from "@/components/ui/tooltip";
import { VerdictIcon } from "@/components/verdict";
import { router } from "@/router";

const sources = import.meta.glob(["./**/*.{ts,tsx,css}", "!./**/*.test.tsx", "!./**/*.test.ts"], { query: "?raw", import: "default", eager: true }) as Record<string, string>;

const open = (path: string) => {
  const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: [path] }) });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
};

describe("using the app without a mouse or with large text", () => {
  beforeEach(() => vi.stubGlobal("fetch", async () => new Response("{}", { status: 404 })));
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("offers to jump past the navigation and names the screen", async () => {
    open("/settings");
    const skip = await screen.findByRole("button", { name: "Skip to content" }, { timeout: 8000 });
    fireEvent.click(skip);
    expect(document.activeElement).toBe(screen.getByRole("main"));
    await waitFor(() => expect(document.title).toBe("Settings · Lumen"));
  });

  it("says what each mark means", () => {
    render(
      <>
        <VerdictIcon verdict="partial" />
        <StateIcon state="withdrawn" />
      </>,
    );
    expect(screen.getAllByRole("img").map((icon) => icon.getAttribute("aria-label"))).toEqual(["partly supported", expect.stringMatching(/\w/)]);
  });

  it("sizes all text from the reader's text size", () => {
    const fixed = Object.entries(sources).filter(([, text]) => /text-\[[\d.]+px\]|font-size:\s*[\d.]+px/.test(text)).map(([file]) => file);
    expect(Object.keys(sources).length).toBeGreaterThan(50);
    expect(fixed).toEqual([]);
  });
});
