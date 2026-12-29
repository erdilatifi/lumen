import { QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import recorded from "../../public/replay/traces/01a1d971b76b77a0928391954c4f0f31.json";
import { createClient } from "@/api/client";
import type { AnswerChanges, AppEvent, LinkedPlace, SentenceLineage, TraceRecord } from "@/api/types";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "@/router";
import { useApp } from "@/state/app";

const base = recorded as unknown as TraceRecord;
const written = new Date(new Date().getFullYear(), 2, 3, 12).getTime();
const question = "How long do refunds take?";
const words = ["Refunds take a month.", "Parcels are free.", "Shops open at nine.", "Calls are recorded."];
const claims = words.map((sentence, i) => ({ ...base.claims[0]!, sentence_index: i, sentence, verdict: "supported" as const }));
const trace = (id: string, created_at = written): TraceRecord => ({ ...base, id, kind: "answer", collection_id: "notes", query: question, abstained: false, created_at, claims });
const place = (text: string | null, now: string | null): LinkedPlace => ({
  document_id: "d1",
  uri: "file:///terms.md",
  title: "terms.md",
  role: "support",
  revision: 1,
  start: 0,
  end: 21,
  text,
  current: now === null ? null : { revision: 2, start: 0, end: 20, text: now },
});
const line = (i: number, more: Partial<SentenceLineage>): SentenceLineage => ({ sentence_index: i, sentence: words[i]!, state: "live", reason: "checked", since: written, places: [], ...more });
const mixed = () => [
  line(0, { state: "dirty", reason: "place_changed", places: [place("Refunds take a month.", "Refunds take a week.")] }),
  line(1, { state: "withdrawn", reason: "place_vanished", places: [place("Parcels are free.", null)] }),
  line(2, {}),
  line(3, { state: "unknown", reason: null, since: null }),
];
const change = (sentences: AnswerChanges["sentences"]): AnswerChanges => ({ answer_id: "t1", collection_id: "notes", question, answered_at: written, changed_at: Date.now() - 60_000, sentences });

let traces: TraceRecord[] = [];
let sentences: SentenceLineage[] = [];
let changes: AnswerChanges[] = [];
let changesFail = false;
let lineageAnswer: () => Promise<Response>;
let asked: unknown[] = [];
let streams: ReadableStreamDefaultController<Uint8Array>[] = [];
let cancelled: AbortSignal[] = [];

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
const send = (event: AppEvent) => streams.at(-1)!.enqueue(new TextEncoder().encode(`event: ${event.type}\ndata: ${JSON.stringify(event)}\n\n`));

async function answer(url: string, init?: RequestInit) {
  const path = url.split("?")[0]!;
  if (path === "/v1/events" && init?.signal) cancelled.push(init.signal);
  if (path === "/v1/events") return new Response(new ReadableStream<Uint8Array>({ start: (c) => void streams.push(c) }));
  if (path === "/v1/query") {
    asked.push(JSON.parse(String(init?.body)));
    return new Response(new ReadableStream<Uint8Array>());
  }
  if (path === "/v1/collections") return json([{ id: "notes", name: "notes", llm_policy: "local_only", document_count: 1, default_index_id: null, created_at: 1, read_groups: [] }]);
  if (path === "/v1/answers/changed") return changesFail ? json({ title: "busy" }, 500) : json(changes);
  if (path.endsWith("/lineage")) return lineageAnswer();
  if (path === "/v1/traces") return json(traces);
  const found = traces.find((t) => path === `/v1/traces/${t.id}`);
  if (found) return json({ ...found, claim_rows: [], feedback: [] });
  return path.includes("/projection") ? json({}, 404) : json([]);
}

const slow = { timeout: 8000 };
const open = (to: string) => {
  const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: [to] }) });
  render(
    <QueryClientProvider client={createClient()}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
  return app;
};
const drawer = () => screen.findByRole("dialog", {}, slow);
const changed = async () => within(await drawer()).findByRole("region", { name: "Changed sources" }, slow);

beforeAll(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  HTMLCanvasElement.prototype.getContext = () => null;
});

describe("Changed answers", { timeout: 20_000 }, () => {
  beforeEach(() => {
    localStorage.clear();
    traces = [trace("t1")];
    sentences = mixed();
    changes = [change(["dirty", "withdrawn"])];
    lineageAnswer = async () => json({ answer_id: "t1", in_chat: false, sentences });
    asked = [];
    streams = [];
    cancelled = [];
    changesFail = false;
    useApp.setState({ collection: "notes", traceId: null, developerTools: false, question: null });
    vi.stubGlobal("fetch", vi.fn(answer));
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("lists a changed answer and shows the old and the new text side by side", async () => {
    open("/activity");
    const row = await screen.findByRole("button", { name: /How long do refunds take/ }, slow);
    expect(row).toHaveTextContent("Answer from ");
    expect(row).toHaveTextContent("1 to be checked again");
    expect(row).toHaveTextContent("1 no longer supported");
    fireEvent.click(row);
    const box = await changed();
    expect(box).toHaveTextContent(/The sources of 2 sentences changed since .*3/);
    const [first, second] = within(box).getAllByRole("listitem");
    expect(first).toHaveTextContent("The cited passage changed.");
    expect(within(first!).getByText("Then").parentElement).toHaveTextContent("Refunds take a month.");
    expect(within(first!).getByText("Now").parentElement).toHaveTextContent("Refunds take a week.");
    expect(within(second!).getByText("Now").parentElement).toHaveTextContent("This passage is no longer there.");
    expect(box).not.toHaveTextContent(/wrong|no longer true/i);
  });

  it("calls only the sentence whose source still holds supported", async () => {
    useApp.setState({ traceId: "t1" });
    open("/activity");
    await changed();
    const checks = within(await drawer());
    expect(checks.getAllByText("Supported")).toHaveLength(1);
    expect(checks.getAllByText("Supported when written")).toHaveLength(1);
  });

  it("shows no verdict before it knows whether the sources changed", async () => {
    let release = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    lineageAnswer = async () => (await gate, json({ answer_id: "t1", in_chat: false, sentences }));
    useApp.setState({ traceId: "t1" });
    open("/activity");
    await waitFor(() => expect(vi.mocked(fetch).mock.calls.some(([u]) => String(u).endsWith("/lineage"))).toBe(true), slow);
    expect(within(await drawer()).queryByText("Supported")).toBeNull();
    release();
    await changed();
  });

  it("says so when it cannot find out whether the sources changed", async () => {
    lineageAnswer = async () => json({ title: "busy" }, 500);
    useApp.setState({ traceId: "t1" });
    open("/activity");
    const sheet = within(await drawer());
    expect(await sheet.findByRole("note", {}, slow)).toHaveTextContent("could not find out");
    expect(sheet.queryByText("Supported")).toBeNull();
  });

  it("asks the question again as a new answer", async () => {
    useApp.setState({ traceId: "t1" });
    const app = open("/activity");
    fireEvent.click(within(await changed()).getByRole("button", { name: "Update this answer" }));
    await waitFor(() => expect(asked).toHaveLength(1), slow);
    expect(asked[0]).toMatchObject({ collection: "notes", query: question });
    expect(app.state.location.pathname).toBe("/ask");
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Question" })).toHaveFocus());
  });

  it("does not offer to ask a chat answer again outside its chat", async () => {
    lineageAnswer = async () => json({ answer_id: "t1", in_chat: true, sentences });
    useApp.setState({ traceId: "t1" });
    open("/activity");
    const box = await changed();
    expect(box).toHaveTextContent("This answer is part of a chat.");
    expect(within(box).queryByRole("button", { name: "Update this answer" })).toBeNull();
  });

  it("does not offer a refusal as the newer answer", async () => {
    traces = [{ ...trace("t3", written + 2 * 86_400_000), abstained: true }, trace("t2", written + 86_400_000), trace("t1")];
    useApp.setState({ traceId: "t1" });
    open("/activity");
    fireEvent.click(await within(await changed()).findByRole("button", { name: /Newer answer from/ }, slow));
    expect(useApp.getState().traceId).toBe("t2");
  });

  it("leads from an old answer to the newer one", async () => {
    traces = [trace("t2", written + 86_400_000), trace("t1")];
    useApp.setState({ traceId: "t1" });
    open("/activity");
    fireEvent.click(await within(await changed()).findByRole("button", { name: /Newer answer from/ }, slow));
    expect(useApp.getState().traceId).toBe("t2");
  });

  it("follows a change that happens while the answer is open", async () => {
    sentences = [line(0, {})];
    changes = [];
    useApp.setState({ traceId: "t1" });
    open("/activity");
    const sheet = within(await drawer());
    await sheet.findByText("Supported", {}, slow);
    expect(sheet.queryByRole("region", { name: "Changed sources" })).toBeNull();
    await waitFor(() => expect(streams).toHaveLength(1), slow);
    sentences = mixed();
    changes = [change(["dirty"])];
    send({ type: "answer", answer_id: "t1", collection_id: "notes", sentences: [{ sentence_index: 0, state: "dirty" }] });
    await changed();
    expect(await screen.findByText(question, { selector: "li *" }, slow)).toBeInTheDocument();
  });

  it("connects again after the stream ends and reads the present state", async () => {
    changes = [];
    open("/activity");
    await screen.findByText("Nothing changed", {}, slow);
    await waitFor(() => expect(streams).toHaveLength(1), slow);
    streams[0]!.close();
    await waitFor(() => expect(streams).toHaveLength(2), slow);
    changes = [change(["withdrawn"])];
    send({ type: "resync" });
    expect(await screen.findByRole("button", { name: /How long do refunds take/ }, slow)).toBeInTheDocument();
  });

  it("reads the list once or twice for many changes in a row and shows the last state", async () => {
    changes = [];
    open("/activity");
    await screen.findByText("Nothing changed", {}, slow);
    await waitFor(() => expect(streams).toHaveLength(1), slow);
    const reads = () => vi.mocked(fetch).mock.calls.filter(([u]) => String(u).startsWith("/v1/answers/changed")).length;
    const before = reads();
    changes = [change(["withdrawn"])];
    for (let i = 0; i < 100; i++) {
      send({ type: "answer", answer_id: `t${i}`, collection_id: "notes", sentences: [{ sentence_index: 0, state: "dirty" }] });
      if (i % 10 === 0) await new Promise((resolve) => setTimeout(resolve, 5));
    }
    await screen.findByRole("button", { name: /How long do refunds take/ }, slow);
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(reads() - before).toBeGreaterThan(0);
    expect(reads() - before).toBeLessThanOrEqual(2);
  });

  it("holds its connection only while the page is visible", async () => {
    const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(false);
    open("/activity");
    await waitFor(() => expect(streams).toHaveLength(1), slow);
    hidden.mockReturnValue(true);
    fireEvent(document, new Event("visibilitychange"));
    expect(cancelled[0]!.aborted).toBe(true);
    await new Promise((resolve) => setTimeout(resolve, 1200));
    expect(streams).toHaveLength(1);
    hidden.mockReturnValue(false);
    fireEvent(document, new Event("visibilitychange"));
    await waitFor(() => expect(streams).toHaveLength(2), slow);
  });

  it("marks a recent answer whose source changed", async () => {
    open("/ask");
    expect(await screen.findByText("source changed", {}, slow)).toBeInTheDocument();
  });

  it("dates the evidence of a recent answer and says when changes cannot be read", async () => {
    changesFail = true;
    open("/ask");
    expect(await screen.findByText(/% evidence when written$/, {}, slow)).toBeInTheDocument();
    expect(await screen.findByRole("note", {}, slow)).toHaveTextContent("could not find out");
  });
});
