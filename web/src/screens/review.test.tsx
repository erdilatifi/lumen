import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import ReviewScreen from "./review";

const item = { id: "i1", claim: "Rust 1.0 shipped in 2015.", sources: [{ id: "s1", title: null, text: "Rust 1.0 shipped in 2015." }] };
const progress = (answered: number) => ({ answered_today: answered, budget: 10, remaining: 10 - answered });

function stub(first: unknown, second: unknown) {
  const posts: unknown[] = [];
  let served = 0;
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init?: RequestInit) => {
      if (init?.method === "POST") {
        posts.push({ path, body: JSON.parse(String(init.body)) });
        return new Response(JSON.stringify({ progress: progress(1) }));
      }
      served += 1;
      return new Response(JSON.stringify(served === 1 ? first : second));
    }),
  );
  return posts;
}

function mount() {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ReviewScreen />
    </QueryClientProvider>,
  );
}

describe("ReviewScreen", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows the progress against the daily budget and posts the label", async () => {
    const posts = stub({ item, progress: progress(3) }, { item: null, progress: progress(4) });
    mount();
    expect(await screen.findByText("3 / 10 today")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("radio", { name: "Supported" }));
    fireEvent.click(screen.getByRole("radio", { name: "Yes" }));
    fireEvent.click(screen.getByRole("button", { name: "Save label" }));
    await waitFor(() => expect(posts).toHaveLength(1));
    expect(posts[0]).toMatchObject({ path: "/v1/review/i1/label", body: { label: "supported", evidence_shown: "yes" } });
    expect(await screen.findByText("Nothing to review")).toBeInTheDocument();
    expect(screen.getByText("4 / 10 today")).toBeInTheDocument();
  });

  it("says when the budget for the day is used", async () => {
    stub({ item: null, progress: progress(10) }, { item: null, progress: progress(10) });
    mount();
    expect(await screen.findByText("Done for today")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Save label" })).toBeNull();
  });
});
