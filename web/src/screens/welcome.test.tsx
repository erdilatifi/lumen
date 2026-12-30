import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { EXAMPLE_FILES, EXAMPLE_GOAL, EXAMPLE_NAME, EXAMPLE_QUESTIONS, EXAMPLE_TEXTS } from "@/lib/example";
import { router } from "@/router";
import { useApp } from "@/state/app";

const slow = { timeout: 8000 };
const NOTICE = "What you send goes to the provider.";

interface FakeProject { id: string; name: string; goal?: string; status: string; llm_policy: string }
interface FakeCollection { id: string; project: string; display_name: string; llm_policy: string; files: string[] }
interface FakeConnection { id: string; label: string; method: string; status: string; model: string; problem?: string; notice?: string }

let projects: FakeProject[];
let collections: FakeCollection[];
let connections: FakeConnection[];
let localServers: { name: string; base_url: string; models: string[] }[];
let works: boolean;
let contents: Record<string, string>;
const sha = async (text: string) => Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text))), (byte) => byte.toString(16).padStart(2, "0")).join("");
let sent: { path: string; body: Record<string, unknown> }[];

const usable = ({ llm_policy }: FakeProject) => connections.filter((c) => c.status === "working" && (c.method === "local" || llm_policy === "remote_allowed"));
const linked = (id: string) => collections.filter((c) => c.project === id);

function answer(method: string, path: string, body: Record<string, unknown>): [number, unknown] {
  const [, , kind, id = "", part] = path.split("/");
  const project = projects.find((p) => p.id === id);
  const collection = collections.find((c) => c.id === id);
  switch (`${method} ${kind}${id ? "/id" : ""}${part ? `/${part}` : ""}`) {
    case "GET starters":
    case "GET outputs":
      return [200, []];
    case "GET projects":
      return [200, projects];
    case "POST projects":
      projects.push({ id: `p${projects.length}`, name: String(body.name), goal: String(body.goal ?? ""), status: "active", llm_policy: String(body.llm_policy ?? "local_only") });
      return [201, projects.at(-1)];
    case "PATCH projects/id":
      return [200, Object.assign(project!, body)];
    case "DELETE projects/id":
      projects = projects.filter((p) => p !== project);
      return [204, null];
    case "GET projects/id/models":
      return [200, usable(project!).map((c) => ({ provider: c.id, name: c.label, model: c.model, local: c.method === "local" }))];
    case "GET projects/id/collections":
      return [200, { collections: linked(id).map((c) => ({ collection: { id: c.id, name: c.id }, display_name: c.display_name, llm_policy: c.llm_policy, access: "write" })), hidden: 0 }];
    case "POST projects/id/collections":
      collections.push({ id: `c${collections.length}`, project: id, display_name: String(body.display_name), llm_policy: project!.llm_policy, files: [] });
      return [201, { collection: { id: collections.at(-1)!.id }, display_name: body.display_name, access: "write" }];
    case "GET collections/id/documents":
      return [200, Promise.all(collection!.files.map(async (name) => ({ id: name, uri: `upload/${name}`, title: name, updated_at: 1, content_hash: await sha(contents[name] ?? "their own words") })))];
    case "DELETE collections/id":
      collections = collections.filter((c) => c !== collection);
      return [204, null];
    case "GET connections":
      return [200, connections];
    case "POST connections": {
      const local = body.provider === "local";
      connections.push({ id: "k", label: String(body.label), method: local ? "local" : "api_key", status: works ? "working" : "failed", model: "m", ...(works ? { notice: local ? undefined : NOTICE } : { problem: "The key was refused." }) });
      return [201, connections.at(-1)];
    }
    case "DELETE connections/id":
      connections = connections.filter((c) => c.id !== id);
      return [200, {}];
    case "GET local-servers":
      return [200, localServers];
    case "GET settings":
      return [200, { providers: [] }];
    case "GET jobs":
      return [200, [{ id: "j", status: "succeeded" }]];
    case "POST collections/id/upload":
      for (const f of body.files as { name: string; text: string }[]) {
        collection!.files.push(f.name);
        contents[f.name] = f.text;
      }
      return [202, { id: "j", status: "queued" }];
    default:
      return [404, null];
  }
}

const open = (address = "/") => {
  const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: [address] }) });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
  return app;
};

const online = (): FakeConnection => ({ id: "k", label: "OpenAI", method: "api_key", status: "working", model: "m" });
const example = (files: string[]) => {
  projects.push({ id: "ex", name: EXAMPLE_NAME, goal: EXAMPLE_GOAL, status: "active", llm_policy: "remote_allowed" });
  collections.push({ id: "cx", project: "ex", display_name: EXAMPLE_FILES, llm_policy: "remote_allowed", files });
};
const calls = (method: string) => sent.filter((s) => s.path.startsWith(`${method} `)).map((s) => s.path);

beforeEach(() => {
  localStorage.clear();
  useApp.setState(useApp.getInitialState(), true);
  projects = [{ id: "default", name: "My work", status: "active", llm_policy: "local_only" }];
  collections = [];
  connections = [];
  localServers = [];
  works = true;
  sent = [];
  contents = { ...EXAMPLE_TEXTS };
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string, init?: RequestInit) => {
      const method = init?.method ?? "GET";
      const path = url.split("?")[0]!;
      const body = init?.body ? (JSON.parse(String(init.body)) as Record<string, unknown>) : {};
      if (method !== "GET") sent.push({ path: `${method} ${path}`, body });
      const [status, reply] = answer(method, path, body);
      return new Response(status === 204 ? null : JSON.stringify(await reply), { status });
    }),
  );
  Element.prototype.scrollIntoView = () => {};
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("Welcome", { timeout: 20_000 }, () => {
  it("goes from a key over the privacy question to the first question", async () => {
    open();
    const form = await screen.findByRole("form", { name: "Use a key" }, slow);
    expect(screen.getByText(/ChatGPT or Copilot: waiting for the provider's permission/)).toBeInTheDocument();
    const connect = within(form).getByRole("button", { name: "Connect" });
    fireEvent.change(within(form).getByLabelText("Key"), { target: { value: "test-key" } });
    expect(connect).toBeDisabled();
    fireEvent.change(within(form).getByLabelText("Model"), { target: { value: "some-model" } });
    fireEvent.click(connect);

    expect(await screen.findByRole("heading", { name: "To answer, Lumen sends parts of your files to OpenAI. Allow for this project?" }, slow)).toBeInTheDocument();
    expect(screen.getByText(NOTICE)).toBeInTheDocument();
    expect(sent).toEqual([{ path: "POST /v1/connections", body: { provider: "openai", label: "OpenAI", base_url: "https://api.openai.com/v1", model: "some-model", key: "test-key" } }]);
    expect(projects[0]!.llm_policy).toBe("local_only");

    const question = screen.getByRole("region", { name: /^To answer/ });
    const answers = within(question).getAllByRole("button");
    expect(answers).toHaveLength(3);
    fireEvent.click(answers[0]!);
    expect(await screen.findByRole("link", { name: "Ask a first question" }, slow)).toBeInTheDocument();
    expect(projects[0]!.llm_policy).toBe("remote_allowed");
  });

  it("asks for a model on this computer when nothing may go online", async () => {
    connections = [online()];
    localServers = [{ name: "Ollama", base_url: "http://127.0.0.1:11434/v1", models: ["small"] }];
    open();
    const question = await screen.findByRole("region", { name: /^To answer/ }, slow);
    fireEvent.click(within(question).getAllByRole("button")[1]!);
    expect(await screen.findByText(/This project sends nothing online/, {}, slow)).toBeInTheDocument();
    expect(projects[0]!.llm_policy).not.toBe("remote_allowed");
    fireEvent.click(await screen.findByRole("button", { name: "Use this model" }, slow));
    expect(await screen.findByRole("link", { name: "Ask a first question" }, slow)).toBeInTheDocument();
    expect(sent.at(-1)).toEqual({ path: "POST /v1/connections", body: { provider: "local", label: "Ollama", base_url: "http://127.0.0.1:11434/v1", model: "small" } });
  });

  it("says why a key failed and keeps no broken connection", async () => {
    works = false;
    open();
    const form = await screen.findByRole("form", { name: "Use a key" }, slow);
    fireEvent.change(within(form).getByLabelText("Provider"), { target: { value: "anthropic" } });
    fireEvent.change(within(form).getByLabelText("Key"), { target: { value: "test-key" } });
    fireEvent.click(within(form).getByRole("button", { name: "Connect" }));
    expect(await within(form).findByRole("alert")).toHaveTextContent("The key was refused.");
    expect(connections).toEqual([]);
    expect(within(form).getByLabelText("Key")).toHaveValue("test-key");
  });

  it("opens the example and removes all of it with one click", async () => {
    connections = [online()];
    const app = open();
    fireEvent.click(await screen.findByRole("button", { name: "Try with an example" }, slow));
    const panel = await screen.findByRole("region", { name: "This is the example" }, slow);
    expect(collections).toEqual([expect.objectContaining({ display_name: EXAMPLE_FILES, llm_policy: "remote_allowed" })]);
    expect(collections[0]!.files).toHaveLength(3);
    expect(projects[0]!.llm_policy).toBe("local_only");

    fireEvent.click(within(panel).getByRole("button", { name: "Remove the example" }));
    await waitFor(() => expect(projects.map((p) => p.id)).toEqual(["default"]), slow);
    expect(collections).toEqual([]);
    await waitFor(() => expect(app.state.location.search).not.toHaveProperty("project"), slow);
  });

  it("leaves a project of the same name as it is", async () => {
    connections = [online()];
    projects.push({ id: "mine", name: EXAMPLE_NAME, goal: "My own trip", status: "active", llm_policy: "local_only" });
    open();
    fireEvent.click(await screen.findByRole("button", { name: "Try with an example" }, slow));
    await screen.findByRole("region", { name: "This is the example" }, slow);
    expect(projects.find((p) => p.id === "mine")!.llm_policy).toBe("local_only");
    expect(calls("PATCH")).toEqual([]);
    expect(collections.map((c) => c.project)).not.toContain("mine");
  });

  it("opens the example again without reading its files twice", async () => {
    connections = [online()];
    example(["trip-plan.md", "costs.md", "message-from-the-lake-house.md"]);
    open();
    fireEvent.click(await screen.findByRole("button", { name: "Open the example" }, slow));
    await screen.findByRole("region", { name: "This is the example" }, slow);
    expect(sent).toEqual([]);
  });

  it("asks again before it removes files the person added to the example", async () => {
    connections = [online()];
    example(["costs.md", "my-notes.md"]);
    open("/?project=ex");
    fireEvent.click(await screen.findByRole("button", { name: "Remove the example" }, slow));
    expect(await screen.findByRole("alert")).toHaveTextContent("You added a file of your own here.");
    expect(calls("DELETE")).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Remove all of it" }));
    await waitFor(() => expect(calls("DELETE")).toEqual(["DELETE /v1/collections/cx", "DELETE /v1/projects/ex"]), slow);
  });

  it("asks before it removes a file the person wrote under the name of an example file", async () => {
    connections = [online()];
    example(["costs.md"]);
    contents["costs.md"] = "What I really paid.";
    open("/?project=ex");
    fireEvent.click(await screen.findByRole("button", { name: "Remove the example" }, slow));
    expect(await screen.findByRole("alert")).toHaveTextContent("You added a file of your own here.");
    expect(calls("DELETE")).toEqual([]);
  });

  it("puts a question of the example into the chat without sending it", async () => {
    connections = [online()];
    example(["costs.md"]);
    open("/?project=ex");
    fireEvent.click(await screen.findByRole("link", { name: EXAMPLE_QUESTIONS[0] }, slow));
    expect(await screen.findByDisplayValue(EXAMPLE_QUESTIONS[0]!, {}, slow)).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("stays away when a model is ready", async () => {
    connections = [{ ...online(), method: "local" }];
    open();
    expect(await screen.findByRole("button", { name: "Try with an example" }, slow)).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "First, connect a model" })).not.toBeInTheDocument();
  });
});
