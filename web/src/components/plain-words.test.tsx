import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "@/router";
import { useApp } from "@/state/app";

const engineering = /retriev|chunk|embed|rerank|vector|pipeline|corpus|top.?k\b|top score|bm25|dense|ingest|\bindex|token|\bllm\b|\brag\b|\btrace/i;
const slow = { timeout: 8000 };

const collection = { id: "c", name: "notes", llm_policy: "no_llm", document_count: 1, default_index_id: "i" };
const index = { id: "i", pipeline: "default", chunker: "recursive", embedder: "small", status: "ready", chunk_count: 2 };
const chunk = { id: "k", pk: 1, heading_path: ["Soil"], document_id: "d", start: 0, end: 4, token_count: 1 };
const source = { tag: "S1", document_id: "d", text: "soil", score: 0.9, tokens: 1, start: 0, end: 4, chunk_ids: ["k"] };
const hit = { chunk, document_uri: "garden.md", score: 0.9, dense_rank: 1, sparse_rank: 1, rerank_score: 0.8, rank: 1, in_context: true };
const timings = { total_ms: 12, retrieval_ms: 4 };
const trace = {
  id: "0123456789abcdef", query: "What grows here?", kind: "answer", origin: "api", created_at: 1, abstained: true, abstain: null,
  confidence: 0.1, coverage: null, top_score: 0.9, generator: "mock", answer: "Beans.", hits: [hit], sources: [source], claims: [], timings,
};
const events = [
  { type: "retrieval", trace_id: trace.id, query: trace.query, index_id: "i", hits: [hit], sources: [source], signals: { top_score: 0.9, gap: 0.1 }, timings },
  { type: "abstain", reason: "weak_retrieval", confidence: 0.1, message: "The retrieved evidence is too weak to answer this question." },
  { type: "done", trace_id: trace.id, answer: "", verified_answer: null, status: "abstained", abstained: true, confidence: 0.1, coverage: null, generator: "mock", timings },
];
const meta = { count: 1, method: "pca", bounds: [0, 0, 0, 1, 1, 1], documents: ["garden.md"], clusters: [{ label: "soil", size: 1, centroid: [0, 0, 0] }] };

function points() {
  const buffer = new ArrayBuffer(8 + 4 + 6 + 2 + 2 + 4 + 4);
  new Uint8Array(buffer).set([76, 77, 78, 50]);
  const view = new DataView(buffer);
  view.setUint32(4, 1, true);
  view.setUint32(8, 1, true);
  return buffer;
}

const bodies: Record<string, unknown> = {
  "/v1/collections": [collection],
  "/v1/collections/c/indexes": [index],
  "/v1/collections/c/documents": [{ id: "d", uri: "garden.md", char_len: 4, revision: 1 }],
  "/v1/collections/c/gaps": { weak_questions: 1, clusters: [{ label: "soil", size: 1, abstained: 1, examples: [{ trace_id: "t", query: "What grows here?" }], terms: ["soil"] }] },
  "/v1/documents/d": { document: { id: "d", uri: "garden.md", char_len: 4, revision: 1 }, text: "soil", chunks: [chunk] },
  "/v1/traces": [trace],
  [`/v1/traces/${trace.id}`]: trace,
  "/v1/jobs": [{ id: "j", kind: "ingest", status: "done", progress: 1, message: '{"documents":1,"chunks":2,"skipped":0,"failed":0}' }],
  "/v1/pipelines": ["default"],
  "/v1/indexes/i/projection/meta": meta,
};

async function answer(url: string) {
  const path = url.split("?")[0]!;
  if (path === "/v1/query") return new Response(events.map((event) => `data: ${JSON.stringify(event)}\n\n`).join(""));
  if (path === "/v1/indexes/i/projection") return new Response(points());
  return path in bodies ? new Response(JSON.stringify(bodies[path])) : new Response("null", { status: 404 });
}

const open = (to: "/" | "/corpus") => {
  const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: [to] }) });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
};

const words = () => {
  const spoken = [...document.body.querySelectorAll("*")].flatMap((element) =>
    ["aria-label", "title", "placeholder", "alt"].map((name) => element.getAttribute(name) ?? ""),
  );
  const seen: string[] = [];
  const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) seen.push(texts.currentNode.textContent ?? "");
  return [...seen, ...spoken].filter((text) => engineering.test(text));
};

const tab = (name: string) => fireEvent.mouseDown(screen.getByRole("tab", { name }), { button: 0 });

describe("plain words with Developer tools off", { timeout: 60_000 }, () => {
  beforeEach(() => {
    localStorage.clear();
    useApp.setState(useApp.getInitialState(), true);
    useApp.setState({ collection: "c" });
    vi.stubGlobal("fetch", vi.fn(answer));
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    Element.prototype.scrollIntoView = () => {};
    HTMLCanvasElement.prototype.getContext = () => null;
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("asks, answers and opens the details", async () => {
    open("/");
    const question = await screen.findByRole("textbox", { name: "Question" }, slow);
    await screen.findByPlaceholderText("Ask notes a question", {}, slow);
    expect(words()).toEqual([]);
    fireEvent.change(question, { target: { value: trace.query } });
    fireEvent.keyDown(question, { key: "Enter" });
    await screen.findByText(/do not say enough/, {}, slow);
    await screen.findByRole("img", { name: "Two-dimensional map of your documents" }, slow);
    expect(words()).toEqual([]);
    fireEvent.click(screen.getAllByRole("button", { name: "Details" })[0]!);
    await screen.findByRole("dialog", {}, slow);
    await screen.findByText("Sources used", {}, slow);
    expect(words()).toEqual([]);
  });

  it("manages documents", async () => {
    open("/corpus");
    fireEvent.click(await screen.findByRole("button", { name: /garden\.md/ }, slow));
    await screen.findByText("soil", {}, slow);
    expect(words()).toEqual([]);
    tab("Add files");
    await screen.findByText(/1 docs/, {}, slow);
    expect(words()).toEqual([]);
    tab("Missing topics");
    await screen.findByText(/could not be answered well/, {}, slow);
    expect(words()).toEqual([]);
  });

  it("jumps with the command palette", async () => {
    open("/");
    await screen.findByRole("navigation", { name: "Screens" }, slow);
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await screen.findByRole("dialog", {}, slow);
    await waitFor(() => expect(screen.getByRole("option", { name: /^Documents/ })).toBeInTheDocument(), slow);
    expect(words()).toEqual([]);
  });
});
