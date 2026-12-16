import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import ShareScreen from "./share";

const claim = {
  claim_id: "0123456789abcdef",
  claim: "Ana Lee shipped Rust 1.0.",
  evidence: ["Ask [EMAIL] for the history."],
  label: "supported",
  model: "lexical",
  reliability: "unmeasured",
  found: { email: 1 },
  possible_names: ["Ana Lee"],
  redact: [] as string[],
  content_hash: "h1",
  state: "not_shared",
  waiting_for: 0,
  blocked: null as string | null,
};
const licence = { id: "lumen-cda-1.0", text: "Agreement text" };

function stub(item: typeof claim) {
  const sent: { method: string; path: string; body?: unknown }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init?: RequestInit) => {
      const method = init?.method ?? "GET";
      if (method === "GET") return new Response(JSON.stringify({ licence, claims: [item], pending_withdrawals: 0 }));
      sent.push({ method, path, body: init?.body ? JSON.parse(String(init.body)) : undefined });
      if (method === "POST") {
        return new Response(JSON.stringify({ ...item, claim: "[REDACTED] shipped Rust 1.0.", redact: ["Ana Lee"], possible_names: [], content_hash: "h2" }));
      }
      return new Response(JSON.stringify({ ...item, state: "shared" }));
    }),
  );
  return sent;
}

function mount() {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ShareScreen />
    </QueryClientProvider>,
  );
}

describe("ShareScreen", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("needs the licence, then consents to the previewed text with the added redaction", async () => {
    const sent = stub(claim);
    mount();
    const share = await screen.findByRole("button", { name: "Share this claim" });
    expect(share).toBeDisabled();
    expect(screen.getByText("Ask [EMAIL] for the history.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Ana Lee" }));
    expect(await screen.findByText("[REDACTED] shipped Rust 1.0.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(share);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[0]).toMatchObject({ method: "POST", path: "/v1/claims/0123456789abcdef/share", body: { redact: ["Ana Lee"] } });
    expect(sent[1]).toMatchObject({
      method: "PUT",
      path: "/v1/claims/0123456789abcdef/consent",
      body: { licence: "lumen-cda-1.0", content_hash: "h2", redact: ["Ana Lee"] },
    });
  });

  it("offers no consent for a blocked claim and withdraws an earlier one", async () => {
    const sent = stub({ ...claim, state: "stale", blocked: "matches an evaluation set" });
    mount();
    expect(await screen.findByText(/matches an evaluation set/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Share this claim" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Withdraw consent" }));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ method: "DELETE", path: "/v1/claims/0123456789abcdef/consent" });
  });
});
