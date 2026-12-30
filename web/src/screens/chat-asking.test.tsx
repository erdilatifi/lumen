import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useRuns } from "@/lib/chat-runs";
import { router } from "@/router";
import { useApp } from "@/state/app";

const chat = { id: "c", project_id: "default", title: "Garden", status: "active", created_at: 1, updated_at: 1 };
const said = (id: string, parent_id: string | null, role: string, text: string, over = {}) => ({
  id, parent_id, role, status: "done", answer_kind: role === "user" ? null : "model", parts: [{ type: "text", version: 1, text }], trace_ids: [], created_at: 1, ...over,
});
const talk = [said("q", null, "user", "Beans?"), said("a", "q", "assistant", "Warm soil."), said("b", "q", "assistant", "Much sun.", { status: "stopped", answer_kind: null })];
const technical = /retriev|chunk|embed|rerank|vector|pipeline|corpus|ingest|\bindex|token|\bllm\b|\brag\b|\btrace|\bprovider|verifier|onnx|threshold|abstention/i;

let messages: unknown[];
let hangs: "ask" | "create" | null;
let release: () => void;
let stopped: boolean;
let deleted: string[];
let asked: Record<string, unknown>[];

const respond = (path: string, init?: RequestInit) => {
  if (path.startsWith("/v1/query") && hangs === "ask") {
    return new Promise<Response>((_, reject) => init!.signal!.addEventListener("abort", () => ((stopped = true), reject(new DOMException("stopped", "AbortError")))));
  }
  if (path === "/v1/conversations" && init?.method === "POST") {
    const created = () => Response.json({ ...chat, id: "new" });
    return hangs === "create" ? new Promise<Response>((done) => (release = () => done(created()))) : created();
  }
  if (init?.method === "DELETE") {
    deleted.push(path);
    return new Response(null, { status: 204 });
  }
  if (path.startsWith("/v1/query")) {
    asked.push(JSON.parse(String(init!.body)));
    return new Response("data: {\"type\":\"started\"}\n\n", { headers: { "content-type": "text/event-stream" } });
  }
  if (path.endsWith("/collections") && path.includes("/projects/")) return Response.json({ collections: [], hidden: 0 });
  if (path.startsWith("/v1/conversations/c/agent-tasks")) return Response.json([]);
  if (path.startsWith("/v1/conversations/c/messages")) return Response.json(messages);
  if (path.startsWith("/v1/conversations/c")) return Response.json(chat);
  if (path.startsWith("/v1/conversations")) return Response.json([chat]);
  return Response.json([]);
};

const open = (at: string) => {
  const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: [at] }) });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
  return app;
};
const answer = () => screen.findByRole("article", { name: "Answer" }, { timeout: 8000 });

describe("asking in a chat", { timeout: 20_000 }, () => {
  beforeEach(() => {
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
    Element.prototype.scrollIntoView = () => {};
    HTMLCanvasElement.prototype.getContext = () => null;
    vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => respond(String(url).replace(/^https?:\/\/[^/]+/, ""), init)));
    localStorage.clear();
    useApp.setState(useApp.getInitialState(), true);
    useRuns.setState({ runs: {} });
    messages = talk;
    asked = [];
    hangs = null;
    stopped = false;
    deleted = [];
  });
  afterEach(cleanup);

  it("uses plain words and says what was not checked", async () => {
    open("/chat?c=c");
    expect(await answer()).toHaveTextContent("Much sun.Not finished. This part was written and not checked.");
    const seen = screen.getByRole("region", { name: "Chat" });
    const labels = [...seen.querySelectorAll("[aria-label], [title], [placeholder]")].flatMap((e) => ["aria-label", "title", "placeholder"].map((a) => e.getAttribute(a) ?? ""));
    expect([seen.textContent, ...labels].join(" ")).not.toMatch(technical);
    fireEvent.click(screen.getByRole("button", { name: "Earlier answer" }));
    expect(await answer()).toHaveTextContent("Warm soil.From the AI model, not checked.");
  });

  it("does not say that files were added when their state cannot be read", async () => {
    vi.mocked(fetch).mockImplementation(async (url, init) => {
      const path = String(url).replace(/^https?:\/\/[^/]+/, "");
      if (path.endsWith("/v1/jobs/mine")) return Response.json({ detail: "The list of tasks is broken" }, { status: 500 });
      if (path.endsWith("/projects/default/collections")) return Response.json({ collections: [{ collection: { id: "w" }, display_name: "Files", access: "write" }], hidden: 0 });
      if (path.startsWith("/v1/collections/w")) return Response.json({ id: "mine" });
      return respond(path, init);
    });
    open("/chat?c=c");
    await answer();
    fireEvent.change(screen.getByLabelText("Files to add"), { target: { files: [Object.assign(new File(["a"], "a.md"), { text: async () => "a" })] } });
    expect(await screen.findByText(/The list of tasks is broken/, {}, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.queryByText(/Added to/)).not.toBeInTheDocument();
  });

  it("continues from the version that is shown", async () => {
    open("/chat?c=c");
    await answer();
    fireEvent.click(screen.getByRole("button", { name: "Earlier answer" }));
    const box = screen.getByRole("textbox", { name: "Question" });
    fireEvent.change(box, { target: { value: "Why?" } });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(asked).toHaveLength(1));
    expect(asked[0]).toMatchObject({ query: "Why?", conversation_id: "c", parent_id: "a" });
  });

  it("asks an edited question next to the old one and an answer again under its question", async () => {
    open("/chat?c=c");
    await answer();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(asked).toHaveLength(1));
    expect(asked[0]).toMatchObject({ query: "Beans?", parent_id: "q" });
    await waitFor(() => expect(screen.getByRole("button", { name: "Edit" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    const box = screen.getByRole("textbox", { name: "Edit your question" });
    fireEvent.change(box, { target: { value: "Peas?" } });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(asked).toHaveLength(2));
    expect(asked[1]).toMatchObject({ query: "Peas?", parent_id: "" });
  });

  it("says which files were not searched instead of finding nothing", async () => {
    const parts = [{ type: "text", version: 1, text: "raw words of the server" }, { type: "unsearched", version: 1, collections: ["Old files"] }];
    messages = [talk[0], said("a", "q", "assistant", "", { answer_kind: null, parts })];
    open("/chat?c=c");
    const incomplete = await answer();
    expect(incomplete).toHaveTextContent("Lumen found no answer, but it could not search Old files. The answer may be there.");
    expect(incomplete).not.toHaveTextContent(/raw words|not checked|in your files/);
  });

  it("marks what was written before a failure as not checked", async () => {
    messages = [talk[0], said("a", "q", "assistant", "Half.", { status: "failed", answer_kind: null })];
    open("/chat?c=c");
    const failed = await answer();
    expect(failed).toHaveTextContent("Half.This part was written and not checked.");
    expect(within(failed).getByRole("alert")).toBeInTheDocument();
  });

  const askMore = async () => {
    open("/chat?c=c");
    await answer();
    hangs = "ask";
    fireEvent.change(screen.getByLabelText("Question"), { target: { value: "More?" } });
    fireEvent.click(screen.getByRole("button", { name: "Ask" }));
    return screen.findByRole("button", { name: "Stop" });
  };

  it.each([
    ["Rename Garden", "New name"],
    ["Delete Garden", "Delete Garden"],
    ["Edit", "Edit your question"],
  ])("closes the form of %s with Escape, gives the focus back and lets the answer go on", async (opener, form) => {
    if (opener === "Edit") {
      open("/chat?c=c");
      await answer();
    } else await askMore();
    fireEvent.click(screen.getByRole("button", { name: opener }));
    const field = opener.startsWith("Delete") ? screen.getByRole("group", { name: form }) : screen.getByLabelText(form);
    expect(fireEvent.keyDown(field, { key: "Escape" })).toBe(false);
    expect(field).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: opener })).toHaveFocus();
    expect(stopped).toBe(false);
  });

  it("goes back to the question field when the answer is stopped", async () => {
    const stop = await askMore();
    stop.focus();
    fireEvent.click(stop);
    await screen.findByRole("button", { name: "Ask" });
    expect(stopped).toBe(true);
    expect(screen.getByLabelText("Question")).toHaveFocus();
  });

  it("asks nothing when it is stopped before the chat is there, and keeps the question", async () => {
    hangs = "create";
    open("/chat");
    const box = await screen.findByLabelText("Question", {}, { timeout: 8000 });
    fireEvent.change(box, { target: { value: "Beans?" } });
    fireEvent.click(screen.getByRole("button", { name: "Ask" }));
    fireEvent.click(await screen.findByRole("button", { name: "Stop" }));
    release();
    await waitFor(() => expect(deleted).toEqual(["/v1/conversations/new"]));
    await screen.findByRole("button", { name: "Ask" });
    expect(asked).toEqual([]);
    expect(box).toHaveValue("Beans?");
  });

  it("says that a draft is not checked while it is written", async () => {
    messages = [talk[0], said("a", "q", "assistant", "Draft.", { status: "streaming", answer_kind: null })];
    open("/chat?c=c");
    expect(await answer()).toHaveTextContent("being written in another window and is not checked yet");
  });

  it("says that a checked answer was checked when it was written", async () => {
    messages = [talk[0], said("a", "q", "assistant", "Warm.", { answer_kind: "checked" })];
    open("/chat?c=c");
    expect(await answer()).toHaveTextContent("Checked against your files when it was written.");
  });
});
