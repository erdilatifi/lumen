import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import recorded from "../../public/replay/traces/01a1d971b76b77a0928391954c4f0f31.json";
import type { Calibrated, TraceDetail, TraceRecord } from "@/api/types";
import { useApp } from "@/state/app";
import { TraceBody } from "./trace-drawer";

describe("TraceBody", () => {
  beforeEach(() => useApp.setState({ developerTools: true }));
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("uses no technical word without developer tools", () => {
    useApp.setState({ developerTools: false });
    render(<TraceBody trace={recorded as unknown as TraceRecord} />);
    expect(screen.queryByText(/confidence|coverage|claim/i)).toBeNull();
    expect(screen.getByText("Backed by sources")).toBeInTheDocument();
    expect(screen.getByText("Time taken")).toBeInTheDocument();
    expect(screen.getByText("Sentences checked")).toBeInTheDocument();
  });

  it("counts the sentences that are backed and still hold", () => {
    useApp.setState({ developerTools: false });
    const base = recorded as unknown as TraceRecord;
    const claims = (["supported", "partial", "unsupported"] as const).map((verdict, i) => ({ ...base.claims[0]!, sentence_index: i, verdict }));
    const { unmount } = render(<TraceBody trace={{ ...base, claims }} />);
    expect(screen.getByText("1 of 3 sentences")).toBeInTheDocument();
    unmount();
    render(<TraceBody trace={{ ...base, claims }} standing={new Map([[0, "dirty"]])} />);
    expect(screen.getByText("0 of 3 sentences")).toBeInTheDocument();
  });

  it("counts a single sentence in the singular", () => {
    const base = recorded as unknown as TraceRecord;
    render(<TraceBody trace={{ ...base, claims: [{ ...base.claims[0]!, sentence_index: 0, verdict: "supported" }] }} />);
    expect(screen.getByText("1 of 1 sentence")).toBeInTheDocument();
  });

  it("names the tokens a claim could not find in its evidence", () => {
    const trace = recorded as unknown as TraceRecord;
    const claims = trace.claims.map((c, i) => (i === 0 ? { ...c, unmatched: ["u64", "Rayon"] } : c));
    render(<TraceBody trace={{ ...trace, claims }} />);
    expect(screen.getAllByText(/Not in the evidence/)).toHaveLength(1);
    expect(screen.getByText("u64")).toBeInTheDocument();
    expect(screen.getByText("Rayon")).toBeInTheDocument();
  });

  describe("chance supported", () => {
    const base = recorded as unknown as TraceRecord;
    const claim = { ...base.claims[0]!, sentence_index: 0, score: 0.87 };
    const show = (calibrated?: Calibrated) =>
      render(
        <TraceBody
          trace={{ ...base, claims: [claim], claim_rows: [{ sentence_index: 0, calibrated }] as unknown as TraceDetail["claim_rows"] }}
        />,
      );

    it("keeps the raw score on the badge while the switch is off", () => {
      show();
      expect(screen.getByText("0.87")).toBeInTheDocument();
      expect(screen.queryByText("raw score")).toBeNull();
      expect(screen.queryByText(/chance supported|not enough checked/)).toBeNull();
    });

    it("shows a whole percentage and moves the raw score to its own row", () => {
      show({ state: "shown", percent: 91 });
      expect(screen.getByText("91% chance supported")).toBeInTheDocument();
      expect(screen.getByText("raw score").nextElementSibling).toHaveTextContent("0.87");
      expect(screen.getAllByText("0.87")).toHaveLength(1);
    });

    it("says when labels are missing and gives no number", () => {
      show({ state: "not_enough_labels" });
      expect(screen.getByText("not enough checked examples yet")).toBeInTheDocument();
      expect(screen.queryByText(/chance supported/)).toBeNull();
      expect(screen.getByText("raw score")).toBeInTheDocument();
    });

    it("says nothing about the chance when it is hidden", () => {
      show({ state: "hidden" });
      expect(screen.queryByText(/chance supported|not enough checked/)).toBeNull();
      expect(screen.getByText("raw score")).toBeInTheDocument();
    });

    it("gives each claim its own chance by sentence", () => {
      const claims = [claim, { ...claim, sentence_index: 2 }];
      const rows = [
        { sentence_index: 2, calibrated: { state: "shown", percent: 12 } },
        { sentence_index: 0, calibrated: { state: "shown", percent: 88 } },
      ];
      render(<TraceBody trace={{ ...base, claims, claim_rows: rows as unknown as TraceDetail["claim_rows"] }} />);
      expect(screen.getAllByText(/chance supported/).map((e) => e.textContent)).toEqual(["88% chance supported", "12% chance supported"]);
    });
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
