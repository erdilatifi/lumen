import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DISPUTE_REASONS } from "@/lib/review-options";
import { ClaimJudge } from "./claim-judge";

const sources = [{ tag: "s1", text: "Rust 1.0 shipped in 2015 with Cargo." }];

function stub(refs: unknown[]) {
  const calls: { path: string; method: string; body: unknown }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init?: RequestInit) => {
      const method = init?.method ?? "GET";
      calls.push({ path, method, body: init?.body ? JSON.parse(String(init.body)) : undefined });
      if (path.endsWith("/claims")) return new Response(JSON.stringify(refs));
      return new Response(JSON.stringify({ judgement_id: "j1", claim_id: "c1", queued: true }), { status: 201 });
    }),
  );
  return calls;
}

function mount() {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ClaimJudge traceId="t1" sentenceIndex={0} sources={sources} />
    </QueryClientProvider>,
  );
}

describe("ClaimJudge", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("confirms a claim in one click", async () => {
    const calls = stub([{ id: "c1", sentence_index: 0 }]);
    mount();
    fireEvent.click(await screen.findByRole("button", { name: /Confirm/ }));
    await waitFor(() => expect(calls.some((c) => c.method === "POST")).toBe(true));
    const post = calls.find((c) => c.method === "POST")!;
    expect(post.path).toBe("/v1/claims/c1/judgements");
    expect(post.body).toEqual({ stance: "confirm" });
  });

  it("offers every reason code and sends a dispute only once one is chosen", async () => {
    const calls = stub([{ id: "c1", sentence_index: 0 }]);
    mount();
    fireEvent.click(await screen.findByRole("button", { name: /Dispute/ }));
    const send = screen.getByRole("button", { name: "Send dispute" });
    expect(send).toBeDisabled();
    expect(screen.getAllByRole("radio")).toHaveLength(DISPUTE_REASONS.length);
    fireEvent.click(screen.getByRole("radio", { name: "Wrong source" }));
    expect(send).toBeEnabled();
    fireEvent.click(send);
    await waitFor(() => expect(calls.some((c) => c.method === "POST")).toBe(true));
    expect(calls.find((c) => c.method === "POST")!.body).toEqual({ stance: "dispute", reason: "wrong_source" });
  });

  it("opens the span picker for show me where", async () => {
    stub([{ id: "c1", sentence_index: 0 }]);
    mount();
    fireEvent.click(await screen.findByRole("button", { name: /Dispute/ }));
    fireEvent.click(screen.getByRole("button", { name: /Show me where/ }));
    expect(screen.getByLabelText("Source to mark")).toBeInTheDocument();
    expect(screen.getByText(/Rust 1.0 shipped in 2015/)).toBeInTheDocument();
  });

  it("shows an earlier judgement and no controls", async () => {
    stub([{ id: "c1", sentence_index: 0, stance: "dispute", reason: "outdated" }]);
    mount();
    expect(await screen.findByText("Disputed · Outdated")).toBeInTheDocument();
    expect(screen.getByText(/Queued for blind review/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Confirm/ })).toBeNull();
  });
});
