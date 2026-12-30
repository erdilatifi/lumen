import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useApp } from "@/state/app";
import LabScreen from "./lab";

const shown = vi.hoisted(() => ({ tab: "review" }));
vi.mock("@tanstack/react-router", () => ({
  useSearch: () => ({ tab: shown.tab, experiment: "exp-one" }),
  useNavigate: () => () => {},
}));

const slow = { timeout: 8000 };
const collection = (id: string) => ({ id, name: id, llm_policy: "local_only", document_count: 1, default_index_id: null });
const evalSet = (id: string) => ({ id, name: `set ${id}`, case_count: 2, collection_id: "one" });
const evalCase = (set: string, n: number) => ({ id: `${set}-${n}`, question: `${set} question ${n}`, kind: "lookup", source: "real", split: "dev", review: "pending", gold_spans: [{ document_id: "d", start: 0, end: 4 }] });
const experiment = { id: "exp-one", name: "first run", collection_id: "one", eval_set_id: "a", data_source: "real", created_at: 1 };

function answer(path: string): unknown {
  if (path === "/v1/collections") return [collection("one"), collection("two")];
  if (path === "/v1/eval-sets?collection=one") return [evalSet("a"), evalSet("b")];
  if (path === "/v1/eval-sets?collection=two") return [evalSet("c")];
  const cases = path.match(/^\/v1\/eval-sets\/(\w+)\/cases$/);
  if (cases) return [evalCase(cases[1]!, 1), evalCase(cases[1]!, 2)];
  if (path === "/v1/experiments") return [experiment];
  if (path === "/v1/experiments/exp-one") return { experiment, results: [] };
  if (path.startsWith("/v1/documents/")) return { document: { id: "d", uri: "d.md", char_len: 9, revision: 1 }, text: "gold text", chunks: [] };
  return [];
}

function open() {
  vi.stubGlobal("fetch", vi.fn(async (path: string) => new Response(JSON.stringify(answer(path)))));
  useApp.setState({ collection: "one" });
  render(
    <QueryClientProvider client={new QueryClient()}>
      <LabScreen />
    </QueryClientProvider>,
  );
}

const choose = (value: string) => fireEvent.change(screen.getByRole("combobox", { name: "Eval set" }), { target: { value } });

describe("LabScreen", () => {
  afterEach(() => {
    cleanup();
    shown.tab = "review";
    vi.unstubAllGlobals();
  });

  it("comes back to the first pending case after skipping the last, and restarts on another set", async () => {
    open();
    await screen.findByText("a question 1", {}, slow);
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    screen.getByText("a question 2");
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    screen.getByText("a question 1");
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    choose("b");
    await screen.findByText("b question 1", {}, slow);
  });

  it("drops the chosen set and linked experiment when the collection changes", async () => {
    open();
    await screen.findByText("a question 1", {}, slow);
    choose("b");
    await screen.findByText("b question 1", {}, slow);
    act(() => useApp.getState().setCollection("two"));
    await screen.findByText("c question 1", {}, slow);
    expect(screen.queryByRole("option", { name: /first run/ })).toBeNull();
    screen.getByRole("option", { name: "No experiments yet" });
  });

  it("names the quality metric control for screen readers", async () => {
    shown.tab = "pareto";
    open();
    await screen.findByRole("combobox", { name: "Quality metric" }, slow);
  });
});
