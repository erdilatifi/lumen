import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, within } from "@testing-library/react";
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

  it("shows the state of the displayed chance only when the server sends it", () => {
    const reliability = [
      { from: 0, to: 0.5, labels: 20, mean_score: 0.3, mean_probability: 0.42, supported: 9 },
      { from: 0.5, to: 1, labels: 0, mean_score: 0, mean_probability: 0, supported: 0 },
    ];
    const display = { labels: 64, waiting: 3, shown: true, reason: null, fitted_at: 1, reliability };
    const at = (d?: typeof display) => <LearnView status={{ alpha: 0.05, scopes: [{ ...scope, display: d }] }} names={new Map([["c1", "Handbook"]])} />;
    const { rerender } = render(at());
    expect(screen.queryByText("chance supported")).toBeNull();
    rerender(at(display));
    expect(screen.getByText("chance supported").nextElementSibling).toHaveTextContent("shown");
    expect(screen.getByText("labels so far").nextElementSibling).toHaveTextContent("64");
    expect(screen.getByText("waiting for a decision").nextElementSibling).toHaveTextContent("3");
    expect(screen.getByText("last fit").nextElementSibling).toHaveTextContent(new Date(1).toLocaleDateString());
    const rows = within(screen.getByRole("table", { name: "Reliability of Handbook" })).getAllByRole("row");
    expect(rows.map((r) => [...r.children].map((c) => c.textContent))).toEqual([
      ["chance range", "labels", "chance", "supported"],
      ["0.00 – 0.50", "20", "42%", "45%"],
      ["0.50 – 1.00", "0", "–", "–"],
    ]);
  });

  it.each([
    ["too_few_labels", "needs 50 labels"],
    ["waiting_for_fit", "waiting for the next fit"],
    ["too_few_answers", "labels cover too few answers"],
    ["one_class", "all labels agree"],
    ["slope_not_positive", "score does not track the labels"],
    ["no_proven_gain", "no gain over the raw score"],
  ])("explains why the chance is not shown: %s", (reason, text) => {
    const display = { labels: 12, waiting: 0, shown: false, reason, fitted_at: null, reliability: [] };
    render(<LearnView status={{ alpha: 0.05, scopes: [{ ...scope, display }] }} names={new Map()} />);
    expect(screen.getByText("chance supported").nextElementSibling).toHaveTextContent("not shown");
    expect(screen.getByText("reason").nextElementSibling).toHaveTextContent(text);
    expect(screen.queryByText("last fit")).toBeNull();
    expect(screen.queryByText("waiting for a decision")).toBeNull();
    expect(screen.queryByRole("table")).toBeNull();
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
