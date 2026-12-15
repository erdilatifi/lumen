import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import recorded from "../../public/replay/traces/01a1d971b76b77a0928391954c4f0f31.json";
import type { TraceRecord } from "@/api/types";
import { TraceBody } from "./trace-drawer";

describe("TraceBody", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("names the tokens a claim could not find in its evidence", () => {
    const trace = recorded as unknown as TraceRecord;
    const claims = trace.claims.map((c, i) => (i === 0 ? { ...c, unmatched: ["u64", "Rayon"] } : c));
    render(<TraceBody trace={{ ...trace, claims }} />);
    expect(screen.getAllByText(/Not in the evidence/)).toHaveLength(1);
    expect(screen.getByText("u64")).toBeInTheDocument();
    expect(screen.getByText("Rayon")).toBeInTheDocument();
  });

  it("offers confirm and dispute under each claim only when asked to", async () => {
    const trace = recorded as unknown as TraceRecord;
    const refs = trace.claims.map((c) => ({ id: `c${c.sentence_index}`, sentence_index: c.sentence_index }));
    vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify(refs))));
    const { unmount } = render(<TraceBody trace={trace} />);
    expect(screen.queryByRole("button", { name: /Dispute/ })).toBeNull();
    unmount();
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <TraceBody trace={trace} judge />
      </QueryClientProvider>,
    );
    expect(await screen.findAllByRole("button", { name: /Dispute/ })).toHaveLength(trace.claims.length);
    expect(screen.getAllByRole("button", { name: /Confirm/ })).toHaveLength(trace.claims.length);
  });
});
