import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setApiKey } from "@/api/backend-context";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useRuns } from "@/lib/chat-runs";
import { router } from "@/router";
import { useApp } from "@/state/app";

const chat = { id: "c", project_id: "default", title: "Garden", status: "active", created_at: 1, updated_at: 1 };
const limits = { steps: 20, seconds: 600, tokens: 200000 };
const offer = {
  connection_id: "k", model: "big-1", local: false, provider: "Example AI", host: "api.example.com",
  sends: ["your text", "what the tools read"], price_known: false, folder: null, repository_id: null, tools: ["read_source"],
  limits, most_limits: { steps: 100, seconds: 3600, tokens: 2000000 },
};
const task = (over = {}) => ({
  id: "t", conversation_id: "c", question_id: "q", answer_id: "a", connection_id: "k", model: "big-1", folder: null, repository_id: null,
  state: "running", ending: null, note: "", stop_requested: false, limits, steps: 2, input_tokens: 10, output_tokens: 5,
  created_at: 1, ended_at: null, checked: false, actions: [], waiting: [], ...over,
});
const said = (id: string, parent_id: string | null, role: string, text: string, status = "done") => ({
  id, parent_id, role, status, answer_kind: null, parts: text ? [{ type: "text", version: 1, text }] : [], trace_ids: [], created_at: 1,
});

let enabled: boolean;
let tasks: unknown[];
let messages: unknown[];
let starts: Record<string, unknown>[];
let posted: string[];
let refuseStart: boolean;
let repositories: unknown[];

const respond = (path: string, init?: RequestInit) => {
  if (path === "/v1/agent/settings") return Response.json({ enabled });
  if (path === "/v1/projects/default/repositories") return Response.json(repositories);
  if (path === "/v1/conversations/c/agent-offer") return Response.json(offer);
  if (path === "/v1/conversations/c/agent-offer?repository_id=r") return Response.json({ ...offer, repository_id: "r", tools: ["edit_code"] });
  if (path === "/v1/conversations/c/agent-tasks" && init?.method === "POST") {
    starts.push(JSON.parse(String(init.body)));
    if (refuseStart) return Response.json({ detail: "a task is already running here" }, { status: 409 });
    tasks = [task()];
    messages = [said("q", null, "user", "Tidy the notes"), said("a", "q", "assistant", "", "streaming")];
    return Response.json(task(), { status: 201 });
  }
  if (path === "/v1/conversations/c/agent-tasks") return Response.json(tasks);
  if (init?.method === "POST") {
    posted.push(`${path} ${init.body ?? ""}`.trim());
    return Response.json(task({ stop_requested: true }));
  }
  if (path.startsWith("/v1/conversations/c/messages")) return Response.json(messages);
  if (path.startsWith("/v1/conversations/c")) return Response.json(chat);
  if (path.startsWith("/v1/conversations")) return Response.json([chat]);
  if (path.includes("/collections") && path.includes("/projects/")) return Response.json({ collections: [], hidden: 0 });
  return Response.json([]);
};

const open = () => {
  const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: ["/chat?c=c"] }) });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
};
const asTask = () => screen.findByRole("button", { name: "Run as an agent task" }, { timeout: 8000 });
const card = () => screen.findByRole("region", { name: "Agent task" }, { timeout: 8000 });
const write = (text: string) => fireEvent.change(screen.getByLabelText("Question"), { target: { value: text } });

describe("an agent task in a chat", { timeout: 20_000 }, () => {
  beforeEach(() => {
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
    Element.prototype.scrollIntoView = () => {};
    HTMLCanvasElement.prototype.getContext = () => null;
    vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => respond(String(url).replace(/^https?:\/\/[^/]+/, ""), init)));
    localStorage.clear();
    setApiKey("lmn_test");
    useApp.setState(useApp.getInitialState(), true);
    useRuns.setState({ runs: {} });
    enabled = true;
    tasks = [];
    messages = [];
    starts = [];
    posted = [];
    refuseStart = false;
    repositories = [];
  });
  afterEach(cleanup);

  it("is not offered while agent tasks are switched off", async () => {
    enabled = false;
    open();
    await screen.findByLabelText("Question", {}, { timeout: 8000 });
    await waitFor(() => expect(vi.mocked(fetch).mock.calls.some(([url]) => String(url).endsWith("/v1/agent/settings"))).toBe(true));
    expect(screen.queryByRole("button", { name: "Run as an agent task" })).toBeNull();
  });

  it("says who gets what before it starts, and repeats the same request id", async () => {
    refuseStart = true;
    open();
    fireEvent.click(await asTask());
    write("Tidy the notes");
    const form = await screen.findByRole("form", { name: "Start an agent task" });
    await waitFor(() => expect(form).toHaveTextContent("run by Example AI at api.example.com"));
    expect(form).toHaveTextContent("your text, what the tools read");
    expect(form).toHaveTextContent("Not known. Your provider may charge for it.");
    fireEvent.change(within(form).getByLabelText("Steps"), { target: { value: "5" } });
    const start = within(form).getByRole("button", { name: "Start task" });
    fireEvent.click(start);
    await waitFor(() => expect(form).toHaveTextContent("a task is already running here"));
    refuseStart = false;
    fireEvent.click(start);
    await card();
    expect(starts).toHaveLength(2);
    expect(starts[1]).toEqual(starts[0]);
    expect(starts[0]).toMatchObject({ text: "Tidy the notes", limits: { steps: 5, seconds: 600, tokens: 200000 } });
    expect(starts[0]!.shown).toEqual({ connection_id: "k", model: "big-1", host: "api.example.com", folder: null, repository_id: null });
    expect(String(starts[0]!.request_id)).toMatch(/^[0-9a-f]{32}$/);
  });

  it("takes a new request id for a changed text or limit and fetches the offer again", async () => {
    refuseStart = true;
    open();
    fireEvent.click(await asTask());
    write("Tidy the notes");
    const form = await screen.findByRole("form", { name: "Start an agent task" });
    const start = within(form).getByRole("button", { name: "Start task" });
    await waitFor(() => expect(start).toBeEnabled());
    const offers = () => vi.mocked(fetch).mock.calls.filter(([url]) => String(url).endsWith("/agent-offer")).length;
    const attempt = async (count: number) => {
      await waitFor(() => expect(start).toBeEnabled());
      fireEvent.click(start);
      await waitFor(() => expect(starts).toHaveLength(count));
    };
    const fetched = offers();
    await attempt(1);
    await waitFor(() => expect(offers()).toBeGreaterThan(fetched));
    write("Tidy the garden notes");
    await attempt(2);
    fireEvent.change(within(form).getByLabelText("Steps"), { target: { value: "7" } });
    await attempt(3);
    await attempt(4);
    const ids = starts.map((s) => s.request_id);
    expect(new Set(ids.slice(0, 3)).size).toBe(3);
    expect(ids[3]).toBe(ids[2]);
  });

  it("works in the code repository a person chooses, and in none until then", async () => {
    repositories = [{ id: "r", project_id: "default", path: "/home/me/garden", main_branch: "main", created_by: "me", created_at: 1 }];
    refuseStart = true;
    open();
    fireEvent.click(await asTask());
    write("Fix the watering");
    const form = await screen.findByRole("form", { name: "Start an agent task" });
    const choice = await within(form).findByLabelText("Code repository");
    const start = within(form).getByRole("button", { name: "Start task" });
    await waitFor(() => expect(start).toBeEnabled());
    fireEvent.click(start);
    await waitFor(() => expect(starts).toHaveLength(1));
    fireEvent.change(choice, { target: { value: "r" } });
    await waitFor(() => expect(form).toHaveTextContent("edit_code"));
    expect(form).toHaveTextContent("Your files stay as they are.");
    fireEvent.click(start);
    await waitFor(() => expect(starts).toHaveLength(2));
    expect(starts[0]).toMatchObject({ repository_id: null, shown: { repository_id: null } });
    expect(starts[1]).toMatchObject({ repository_id: "r", shown: { repository_id: "r" } });
    expect(starts[1]!.request_id).not.toBe(starts[0]!.request_id);
  });

  it("offers no code repository where there is none", async () => {
    open();
    fireEvent.click(await asTask());
    const form = await screen.findByRole("form", { name: "Start an agent task" });
    await waitFor(() => expect(form).toHaveTextContent("run by Example AI"));
    expect(within(form).queryByLabelText("Code repository")).toBeNull();
  });

  it("cannot be started by a browser that has no key", async () => {
    setApiKey("");
    open();
    fireEvent.click(await asTask());
    write("Tidy the notes");
    const form = await screen.findByRole("form", { name: "Start an agent task" });
    await waitFor(() => expect(form).toHaveTextContent("this browser needs a key"));
    expect(within(form).getByRole("button", { name: "Start task" })).toBeDisabled();
  });

  it("shows what a running task waits for and can stop it", async () => {
    tasks = [task({ waiting: [{ action_id: "w", tool: "write_project_file", target: "notes.txt", question: { reason: "not_allowed_yet", content: "new text", answers: ["once", "no"], expired: false, before: null, after: "new text" } }] })];
    messages = [said("q", null, "user", "Tidy"), said("a", "q", "assistant", "", "streaming")];
    open();
    const shown = await card();
    expect(shown).toHaveTextContent("Closing this window does not stop the task.");
    expect(shown).toHaveTextContent("waiting for you");
    expect(screen.queryByText("This answer is being written in another window and is not checked yet.")).toBeNull();
    fireEvent.click(within(shown).getByRole("button", { name: "Yes, once" }));
    await waitFor(() => expect(posted).toContain('/v1/actions/w/answer {"answer":"once"}'));
    fireEvent.click(within(shown).getByRole("button", { name: "Stop task" }));
    await waitFor(() => expect(posted).toContain("/v1/agent-tasks/t/stop"));
    expect(screen.queryByRole("button", { name: "Run as an agent task" })).toBeNull();
  });

  it("lists what failed or was undone and says the answer was not checked", async () => {
    const actions = [
      { id: "1", tool: "write_project_file", target: "a.txt", state: "undone", note: "" },
      { id: "2", tool: "write_project_file", target: "b.txt", state: "failed", note: "the folder is read-only" },
    ];
    tasks = [task({ state: "ended", ending: "step_limit", actions })];
    messages = [said("q", null, "user", "Tidy"), said("a", "q", "assistant", "Done.")];
    open();
    const shown = await card();
    expect(shown).toHaveTextContent("The task stopped at its limit of steps.");
    expect(shown).toHaveTextContent("The answer was not checked against what the task read.");
    const list = within(shown).getByRole("list", { name: "What the task did" });
    expect(list).toHaveTextContent("a.txtundone");
    expect(list).toHaveTextContent("b.txtfailedthe folder is read-only");
    expect(within(shown).queryByRole("button", { name: "Stop task" })).toBeNull();
  });
});
