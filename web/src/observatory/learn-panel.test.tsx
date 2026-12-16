import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LearnPanel, LearnView } from "./learn-panel";

const scope = {
  scope: "collection:c1",
  global_cut: 0.5,
  cut: 0.62,
  certified_cut: 0.5,
  audit_labels: 120,
  holdout: 100,
  risk: { lower: 0.01, upper: 0.04 },
  probability_at_cut: null,
  boosted: true,
  champions: [],
  alarms: [{ id: "e1", scope: "collection:c1", kind: "alarm", detail: {}, created_at: 1 }],
};

describe("LearnPanel", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows the cut, the interval and the alarms", () => {
    render(<LearnView status={{ alpha: 0.05, scopes: [scope] }} names={new Map([["c1", "Handbook"]])} />);
    expect(screen.getByText("Handbook")).toBeInTheDocument();
    expect(screen.getByText("0.62")).toBeInTheDocument();
    expect(screen.getByText("audit ×2")).toBeInTheDocument();
    expect(screen.getByText("needs 50 labels")).toBeInTheDocument();
    expect(screen.getByText(/1 total/)).toBeInTheDocument();
    expect(screen.getByText("shadow · no audited flips")).toBeInTheDocument();
  });

  it("says whether remembered verdicts are served and how their audited flips went", () => {
    const memory = { scope: "collection:c1", applies: true, wins: 9, losses: 1, e_value: 1, switches: 1, updated_at: 1 };
    render(<LearnView status={{ alpha: 0.05, scopes: [{ ...scope, memory }] }} names={new Map()} />);
    expect(screen.getByText("served · 9 right · 1 wrong")).toBeInTheDocument();
  });

  it("shows the last consolidation and why the compute went where it did", () => {
    const consolidation = {
      id: "n1",
      scope: "deployment",
      kind: "consolidation",
      created_at: 1,
      detail: { steps: [{ name: "near_memory", status: "done", detail: "3 pairs embedded" }] } as never,
    };
    render(<LearnView status={{ alpha: 0.05, scopes: [scope], consolidation }} names={new Map()} />);
    expect(screen.getByText("near memory · done")).toBeInTheDocument();
    expect(screen.getByText("3 pairs embedded")).toBeInTheDocument();
  });

  it("draws nothing while there is nothing to show", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(JSON.stringify({ alpha: 0.05, scopes: [{ ...scope, audit_labels: 0, alarms: [] }] }))),
    );
    const { container } = render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <LearnPanel />
      </QueryClientProvider>,
    );
    await new Promise((r) => setTimeout(r, 50));
    expect(container).toBeEmptyDOMElement();
  });
});
