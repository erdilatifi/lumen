import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "@/router";
import { useApp } from "@/state/app";

const engineering = /retriev|chunk|embed|rerank|vector|pipeline|corpus|top.?k\b|top score|bm25|dense|ingest|\bindex|token|\bllm\b|\brag\b|\btrace|abstention|breaker|provider|verifier|onnx|threshold|\bhash|yaml|hosted|local only|remote allowed|\bfps\b|\bframe\b/i;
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

const provider = { name: "groq", base_url: "https://api.groq.com/openai/v1", model: "llama", local: false, has_key: false, available: false, breaker: "half_open", named_only: false };
const standIn = { ...provider, name: "mock", base_url: "http://127.0.0.1:7701/v1", local: true, available: true, breaker: "closed", named_only: true };
const settings = {
  version: "0.0.0",
  auth_required: false,
  uptime_s: 60,
  providers: [standIn, provider],
  vector_backend: "sqlite",
  calibration: { calibrated: false, target_risk: 0.05, threshold: 0.5, source: "default" },
  pipeline: {
    name: "default",
    chunker: { kind: "recursive", max_tokens: 1, overlap_tokens: 0 },
    embedder: "small",
    retrieval: { dense_k: 1, keyword_k: 1, fused_k: 1 },
    rerank: { enabled: false, model: "r", top_n: 1 },
    pack: { budget_tokens: 1 },
    verify: { enabled: false, model: "v" },
  },
};
const system = {
  hardware: { total_ram_mb: 8192, available_ram_mb: 4096, physical_cores: 4, logical_cores: 8, os: "windows", arch: "x86_64", execution_providers: ["cpu"] },
  profile: { name: "lite", auto: "lite", source: "detected", overrides: [] },
  runtime: { cpu_budget: 4, ort_threads: 2, tokio_threads: 2, rayon_threads: 2, ort_pool: 1, embed_batch: 8, embed_window_ms: 5, latency_budget_ms: 0, vector_bits: 8 },
  quality: { verifier: "lexical", rerank: false, rerank_top_n: 0, reader: null },
};

const help = {
  version: "0.0.0", channel: "stable", data_folder: "/home/ana/lumen", has_log_files: false,
  parts: [{ name: "Search data", bytes: 1 }],
  checks: [{ name: "verifier", status: "fail", summary: "The answer checker is not downloaded, so answers cannot be checked.", fix: null }],
  crashes: [{ file: "1-lumen.txt", at_ms: 0, text: "what: panic at src/a.rs:1" }],
};

const project = { id: "p", name: "Garden", goal: "Plan the beds", instructions: "", llm_policy: "local_only", status: "active", created_at: 1, updated_at: 1 };

const fact = { id: "f", workspace_id: "local", project_id: "p", kind: "way_of_working", statement: "Water in the morning", level: 1, origin: "document", status: "active", created_by: "owner", created_at: 1, updated_at: 1 };

const bodies: Record<string, unknown> = {
  "/v1/conversations": [{ id: "t", title: "Which seeds first?", updated_at: 1 }],
  "/v1/conversations/t": { id: "t", project_id: "default", title: "Which seeds first?", status: "active", created_at: 1, updated_at: 1 },
  "/v1/conversations/t/messages": [
    { id: "q", role: "user", status: "done", parts: [{ type: "text", version: 1, text: "Which seeds first?" }], trace_ids: [], created_at: 1 },
    { id: "a", parent_id: "q", role: "assistant", status: "done", answer_kind: "model", parts: [{ type: "text", version: 1, text: "Beans." }], trace_ids: [], created_at: 2 },
  ],
  "/v1/search": {
    files: [{ document_id: "d", collection_id: "c", collection_name: "notes", name: "garden.md", text: "warm soil", by_word: false }],
    conversations: [{ id: "t", project_id: "p", project_name: "Garden", title: "", text: "Which seeds?", updated_at: 1 }],
    results: [{ id: "r", project_id: "p", project_name: "Garden", title: "Shopping", text: "Buy soil", updated_at: 1, kind: "document" }],
    words_only: ["notes"],
    not_searched: ["old"],
  },
  "/v1/projects": [project],
  "/v1/facts": [fact],
  "/v1/projects/p": project,
  "/v1/projects/p/collections": { collections: [{ collection, display_name: "notes", access: "read", llm_policy: "local_only" }], hidden: 1 },
  "/v1/help": help,
  "/v1/settings": settings,
  "/v1/background": { paused: false },
  "/v1/system": system,
  "/v1/keys": [],
  "/v1/review/settings": { daily_budget: 10, default_daily_budget: 10, max_daily_budget: 1000 },
  "/v1/collections": [collection],
  "/v1/collections/c/indexes": [index],
  "/v1/collections/c/documents": [{ id: "d", uri: "garden.md", char_len: 4, revision: 1 }],
  "/v1/collections/c/gaps": { weak_questions: 1, clusters: [{ label: "soil", size: 1, abstained: 1, examples: [{ trace_id: "t", query: "What grows here?" }], terms: ["soil"] }] },
  "/v1/documents/d": { document: { id: "d", uri: "garden.md", char_len: 4, revision: 1 }, text: "soil", chunks: [chunk] },
  "/v1/traces": [trace],
  [`/v1/traces/${trace.id}`]: trace,
  "/v1/jobs": [{ id: "j", kind: "ingest", status: "done", progress: 1, message: '{"documents":1,"chunks":2,"skipped":0,"failed":0}' }],
  "/v1/pipelines": ["default"],
  "/v1/sources": [
    { id: "s", collection_id: "c", name: "papers", location: "/home/me/papers", state: "ready", counts: { ok: 3, partial: 0, skipped: 0, failed: 1 }, last_sync_at: 1 },
  ],
  "/v1/sources/s/files": [{ path: "locked.pdf", reason: "The file is locked with a password." }],
  "/v1/sources/estimate": { location: "/home/me/more", files: 2, bytes: 2000, seconds: 5, left_out: [] },
  "/v1/indexes/i/projection/meta": meta,
};

async function answer(url: string) {
  const path = url.split("?")[0]!;
  if (path === "/v1/query") return new Response(events.map((event) => `data: ${JSON.stringify(event)}\n\n`).join(""));
  if (path === "/v1/indexes/i/projection") return new Response(points());
  return path in bodies ? new Response(JSON.stringify(bodies[path])) : new Response("null", { status: 404 });
}

const open = (to: "/" | "/ask" | "/chat?c=t" | "/knowledge" | "/projects" | "/projects/p" | "/memory" | "/corpus" | "/settings" | "/help") => {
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

  it("uses plain words on the help screen", async () => {
    open("/help");
    await screen.findByText("Search data", {}, slow);
    expect(screen.getByRole("link", { name: "Settings" }).getAttribute("aria-current")).toBe("page");
    expect(words()).toEqual([]);
  });

  it("uses plain words on the memory screen", async () => {
    open("/memory");
    fireEvent.click(await screen.findByRole("button", { name: "Change: Water in the morning" }, slow));
    expect(words()).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Forget: Water in the morning" }));
    await screen.findByRole("alertdialog", {}, slow);
    expect(words()).toEqual([]);
  });

  it("asks, answers and opens the details", async () => {
    open("/ask");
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

  it("says in plain words that no answer was found", async () => {
    const unanswered = [
      events[0],
      { type: "abstain", reason: "no_evidence", confidence: 0.1, message: "The generator found no answer in the sources." },
      events[2],
    ];
    const stream = unanswered.map((event) => `data: ${JSON.stringify(event)}\n\n`).join("");
    vi.stubGlobal("fetch", vi.fn(async (url: string) => (url === "/v1/query" ? new Response(stream) : answer(url))));
    open("/ask");
    const question = await screen.findByRole("textbox", { name: "Question" }, slow);
    await screen.findByPlaceholderText("Ask notes a question", {}, slow);
    fireEvent.change(question, { target: { value: trace.query } });
    fireEvent.keyDown(question, { key: "Enter" });
    await screen.findByText("Lumen found no answer to this in your documents.", {}, slow);
    expect(document.body).not.toHaveTextContent("generator");
  });

  it("says in plain words that no model is set up", async () => {
    const problem = { type: "/problems/no-model-connected", status: 503, detail: "no model connected: add a provider API key to .env or start a local model server, then try again" };
    vi.stubGlobal("fetch", vi.fn(async (url: string) => (url === "/v1/query" ? new Response(JSON.stringify(problem), { status: 503 }) : answer(url))));
    open("/ask");
    const question = await screen.findByRole("textbox", { name: "Question" }, slow);
    await screen.findByPlaceholderText("Ask notes a question", {}, slow);
    fireEvent.change(question, { target: { value: trace.query } });
    fireEvent.keyDown(question, { key: "Enter" });
    await screen.findByText(/No AI model is set up yet/, {}, slow);
    expect(words()).toEqual([]);
  });

  it("adds and watches folders", async () => {
    open("/knowledge");
    await screen.findByText("up to date", {}, slow);
    fireEvent.click(screen.getByRole("button", { name: "1 failed" }));
    await screen.findByText("The file is locked with a password.", {}, slow);
    fireEvent.change(screen.getByRole("textbox", { name: "Folder to add" }), { target: { value: "/home/me/more" } });
    fireEvent.click(screen.getByRole("button", { name: "Look at folder" }));
    await screen.findByText("Time on this computer", {}, slow);
    expect(words()).toEqual([]);
  });

  it("lists and edits projects", async () => {
    open("/projects");
    await screen.findByText("Plan the beds", {}, slow);
    expect(words()).toEqual([]);
    cleanup();
    open("/projects/p");
    await screen.findByRole("button", { name: "Open notes" }, slow);
    expect(words()).toEqual([]);
  });

  it("shows a chat", async () => {
    open("/chat?c=t");
    await screen.findByText("Beans.", {}, slow);
    await screen.findByRole("button", { name: "Rename Which seeds first?" }, slow);
    expect(words()).toEqual([]);
  });

  it("manages documents", async () => {
    open("/corpus");
    fireEvent.click(await screen.findByRole("button", { name: /garden\.md/ }, slow));
    await screen.findByText("soil", {}, slow);
    expect(screen.getByRole("option", { name: "notes · 1 doc" })).toBeInTheDocument();
    expect(words()).toEqual([]);
    tab("Add files");
    const summary = await screen.findByText(/new or changed/, {}, slow);
    expect(summary).toHaveAttribute("title", summary.textContent);
    expect(words()).toEqual([]);
    tab("Missing topics");
    await screen.findByText(/could not be answered well/, {}, slow);
    expect(words()).toEqual([]);
  });

  it("changes settings", async () => {
    open("/settings");
    await screen.findByRole("combobox", { name: "AI model use" }, slow);
    await screen.findByText("AI services", {}, slow);
    await screen.findByText("This computer", {}, slow);
    await screen.findByText("When Lumen declines to answer", {}, slow);
    await screen.findByText(/No keys\./, {}, slow);
    await screen.findByText("Answers only quote your documents. No AI model writes them.", {}, slow);
    expect(words()).toEqual([]);
    expect(document.body).not.toHaveTextContent(/api\.groq\.com|Default pipeline|Threads/);
    expect(screen.queryByText("mock")).toBeNull();
    expect(screen.queryByText("Review budget")).toBeNull();
  });

  it("keeps the engineering settings behind the switch", async () => {
    useApp.setState({ developerTools: true });
    open("/settings");
    await screen.findByText("Default pipeline", {}, slow);
    await screen.findByText("Threads", {}, slow);
    await screen.findByText("breaker half open", {}, slow);
    await screen.findByText(/api\.groq\.com/, {}, slow);
    await screen.findByText("Target risk", {}, slow);
    await screen.findByText("mock", {}, slow);
    await screen.findByText("Review budget", {}, slow);
    await screen.findByText(/With “this computer only”/, {}, slow);
    expect(document.body).not.toHaveTextContent(/local only|no LLM|remote allowed/i);
  });

  it("says in plain words who may read a collection", async () => {
    vi.stubGlobal("fetch", vi.fn(async (url: string) => (url === "/v1/collections" ? new Response(JSON.stringify([{ ...collection, llm_policy: "local_only" }])) : answer(url))));
    open("/corpus");
    await screen.findByText("never sent to online AI services", {}, slow);
    expect(words()).toEqual([]);
  });

  it("jumps with the command palette", async () => {
    open("/");
    await screen.findByRole("navigation", { name: "Screens" }, slow);
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await screen.findByRole("dialog", {}, slow);
    await waitFor(() => expect(screen.getByRole("option", { name: /^Knowledge/ })).toBeInTheDocument(), slow);
    expect(screen.getByRole("option", { name: "notes 1 doc" })).toBeInTheDocument();
    expect(words()).toEqual([]);
    fireEvent.change(screen.getByRole("combobox", { name: "Command palette" }), { target: { value: "soil" } });
    await screen.findByText("3 found", {}, slow);
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual(["garden.mdnotes · similarwarm soil", "UntitledGardenWhich seeds?", "ShoppingGardenBuy soil"]);
    expect(screen.getByText("Searched only by word: notes")).toBeInTheDocument();
    expect(screen.getByText("Could not be searched: old")).toBeInTheDocument();
    expect(words()).toEqual([]);
  });
});
