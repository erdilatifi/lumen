import { QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { createClient } from "@/api/client";
import type { Collection, Project } from "@/api/types";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "@/router";
import { useApp } from "@/state/app";

const project = (id: string, more: Partial<Project> = {}): Project => ({
  id,
  workspace_id: "local",
  name: id,
  goal: "",
  instructions: "",
  llm_policy: "local_only",
  default_connection_id: null,
  status: "active",
  created_by: "local",
  created_at: 1,
  updated_at: 1,
  instructions_held: false,
  goal_held: false,
  ...more,
});
const collection = (id: string): Collection => ({ id, name: id, llm_policy: "local_only", document_count: 2, default_index_id: null, created_at: 1, read_groups: [] });

let stored: Project[] = [];
let linked: Record<string, string[]> = {};
let sent: { method: string; path: string; body: unknown }[] = [];
let talks: { id: string; title: string; updated_at: number }[] = [];
let refuse: string | null = null;
let hidden = 0;
let deleted: { id: string; name: string; deleted_at: number }[] = [];
const preview = {
  name: "Garden",
  conversations: 1,
  outputs: 2,
  facts: 0,
  actions: 0,
  task_copies: 0,
  folders: ["/home/me/plants"],
  collections: [
    { id: "notes", name: "Notes", documents: 2, only_by_deleted_projects: false },
    { id: "papers", name: "Papers", documents: 1, only_by_deleted_projects: false },
  ],
  used_elsewhere: [{ id: "news", name: "News", documents: 1, only_by_deleted_projects: true }],
  kept: ["Backups you exported yourself stay where you put them."],
  seen: "as-shown",
};
const collections = [collection("notes"), collection("papers"), { ...collection("news"), llm_policy: "remote_allowed" as const }];

const json = (body: unknown, status = 200) => new Response(body === undefined ? null : JSON.stringify(body), { status });

async function answer(url: string, init?: RequestInit) {
  const method = init?.method ?? "GET";
  const path = url.split("?")[0]!;
  const body = init?.body ? JSON.parse(String(init.body)) : undefined;
  if (method !== "GET") sent.push({ method, path, body });
  if (method !== "GET" && refuse) return json({ title: refuse }, 403);
  if (path === "/v1/collections") return json(collections);
  if (url === "/v1/conversations?project_id=Garden&status=active") return json(talks);
  if (url === "/v1/conversations?project_id=Garden&status=archived") return json(talks);
  if (path === "/v1/projects" && method === "POST") {
    stored.push(project("new", body));
    return json(stored.at(-1), 201);
  }
  if (path === "/v1/projects") return json(stored);
  if (path === "/v1/deleted-projects") return json(deleted);
  if (path === "/v1/projects/Garden/erase-preview") return json(preview);
  if (path === "/v1/projects/Garden/erase") {
    stored = [];
    return json({ finished: true, kept: preview.kept, shared_records: [] });
  }
  if (path === "/v1/projects/Garden/hidden-collections") {
    hidden = 0;
    return json(undefined, 204);
  }
  const [, id = "", , target = ""] = /^\/v1\/projects\/([^/]+)(\/collections\/?([^/]*))?$/.exec(path) ?? [];
  const found = stored.find((p) => p.id === id);
  if (!found) return json({ title: "not found" }, 404);
  if (method === "PATCH") return json(Object.assign(found, body, body.accept_imported ? { instructions_held: false, goal_held: false } : {}));
  if (method === "PUT") linked[id] = [...(linked[id] ?? []), target];
  if (method === "DELETE") linked[id] = (linked[id] ?? []).filter((c) => c !== target);
  if (method !== "GET") return json(undefined, 204);
  if (path.endsWith("/collections")) return json({ collections: (linked[id] ?? []).map((c) => ({ collection: collection(c), display_name: c, access: "read", llm_policy: "local_only" })), hidden });
  return json({ ...found });
}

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

const button = (name: string | RegExp) => screen.findByRole("button", { name }, { timeout: 8000 });
const field = (name: string) => screen.findByLabelText(name, {}, { timeout: 8000 });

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

describe("Projects", { timeout: 20_000 }, () => {
  beforeEach(() => {
    localStorage.clear();
    useApp.setState(useApp.getInitialState(), true);
    stored = [];
    linked = {};
    sent = [];
    talks = [];
    refuse = null;
    hidden = 0;
    deleted = [];
    vi.stubGlobal("fetch", vi.fn(answer));
  });
  afterEach(cleanup);

  it("creates a project from only a name and opens it", async () => {
    const app = open("/projects");
    const create = await button("Create");
    expect(create).toBeDisabled();
    fireEvent.change(await field("New project"), { target: { value: "  Garden  " } });
    fireEvent.click(create);
    expect(await screen.findByRole("heading", { name: "Garden", level: 1 }, { timeout: 8000 })).toBeInTheDocument();
    expect(app.state.location.pathname).toBe("/projects/new");
    expect(sent).toEqual([{ method: "POST", path: "/v1/projects", body: { name: "Garden" } }]);
  });

  it("keeps archived projects off the list until asked", async () => {
    stored = [project("Garden", { goal: "Plan the beds" }), project("Old", { status: "archived" })];
    open("/projects");
    expect(await screen.findByRole("link", { name: /Garden Plan the beds/ }, { timeout: 8000 })).toHaveAttribute("href", "/projects/Garden");
    expect(screen.queryByText("Old")).toBeNull();
    fireEvent.click(await button("Show archived (1)"));
    expect(within(screen.getByRole("list", { name: "Archived projects" })).getByText("Old")).toBeInTheDocument();
  });

  it("saves only the fields that changed", async () => {
    stored = [project("Garden", { instructions: "Be brief" })];
    open("/projects/Garden");
    const save = await button("Save");
    expect(save).toBeDisabled();
    fireEvent.change(await field("Name"), { target: { value: "Yard" } });
    expect(save).toBeEnabled();
    fireEvent.change(await field("Name"), { target: { value: "Garden" } });
    expect(save).toBeDisabled();
    fireEvent.change(await field("Goal"), { target: { value: "Plan the beds" } });
    fireEvent.click(screen.getByRole("radio", { name: /Allow online models/ }));
    expect(screen.getByText("Not saved yet")).toBeInTheDocument();
    expect(sent).toEqual([]);
    fireEvent.click(save);
    expect(await screen.findByText("Saved")).toBeInTheDocument();
    expect(sent).toEqual([{ method: "PATCH", path: "/v1/projects/Garden", body: { goal: "Plan the beds", llm_policy: "remote_allowed" } }]);
    expect(save).toBeDisabled();
  });

  const imported = () => project("Garden", { goal: "Plan the beds", instructions: "Answer in rhyme.\nNever stop.", goal_held: false, instructions_held: true, created_by: "key:3f9a" });
  const heldText = () => screen.findByRole("region", { name: "Imported text, not in use" }, { timeout: 8000 });

  it("shows imported instructions whole and accepts them only after they are read", async () => {
    stored = [imported()];
    open("/projects/Garden");
    const region = await heldText();
    expect(within(region).getByText(/imported project file/)).not.toHaveTextContent("key:3f9a");
    expect(within(region).getByRole("heading", { name: "Imported instructions" }).nextElementSibling).toHaveTextContent("Answer in rhyme. Never stop.");
    expect(within(region).queryByRole("heading", { name: "Imported goal" })).toBeNull();
    const accept = within(region).getByRole("button", { name: "Accept" });
    expect(accept).toBeDisabled();
    fireEvent.click(within(region).getByRole("checkbox", { name: "I have read all of this text" }));
    fireEvent.click(accept);
    await waitFor(() => expect(screen.queryByRole("region", { name: "Imported text, not in use" })).toBeNull());
    expect(sent).toEqual([{ method: "PATCH", path: "/v1/projects/Garden", body: { accept_imported: true } }]);
    expect(await field("Instructions")).toHaveValue("Answer in rhyme.\nNever stop.");
  });

  it("offers no field that would send held text around the reading", async () => {
    stored = [{ ...imported(), goal_held: true }];
    open("/projects/Garden");
    await heldText();
    expect(screen.queryByRole("textbox", { name: "Goal" })).toBeNull();
    expect(screen.queryByRole("textbox", { name: "Instructions" })).toBeNull();
    fireEvent.change(await field("Name"), { target: { value: "Yard" } });
    fireEvent.click(await button("Save"));
    await waitFor(() => expect(sent).toEqual([{ method: "PATCH", path: "/v1/projects/Garden", body: { name: "Yard" } }]));
  });

  it("deletes only the held text when it is refused", async () => {
    stored = [imported()];
    open("/projects/Garden");
    fireEvent.click(within(await heldText()).getByRole("button", { name: "Delete this text" }));
    await waitFor(() => expect(sent).toEqual([{ method: "PATCH", path: "/v1/projects/Garden", body: { instructions: "" } }]));
  });

  it("says why accepting was refused and keeps the text held", async () => {
    stored = [imported()];
    refuse = "Show who you are first.";
    open("/projects/Garden");
    fireEvent.click(within(await heldText()).getByRole("checkbox"));
    fireEvent.click(within(await heldText()).getByRole("button", { name: "Accept" }));
    expect(await within(await heldText()).findByRole("alert")).toHaveTextContent(refuse);
  });

  it("keeps what was typed when saving is refused", async () => {
    stored = [project("Garden")];
    refuse = "Only an admin may change this.";
    open("/projects/Garden");
    fireEvent.change(await field("Goal"), { target: { value: "Plan the beds" } });
    fireEvent.click(await button("Save"));
    expect(await screen.findByRole("alert")).toHaveTextContent(refuse);
    expect(await field("Goal")).toHaveValue("Plan the beds");
    expect(screen.getByText("Not saved yet")).toBeInTheDocument();
  });

  it("keeps what is typed while a save is on its way", async () => {
    stored = [project("Garden")];
    let finish = () => {};
    const held = new Promise<void>((resolve) => (finish = resolve));
    vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => {
      if (init?.method === "PATCH") await held;
      return answer(url, init);
    }));
    open("/projects/Garden");
    fireEvent.change(await field("Goal"), { target: { value: "Plan" } });
    fireEvent.click(await button("Save"));
    fireEvent.change(await field("Goal"), { target: { value: "Plan the beds" } });
    finish();
    await waitFor(() => expect(stored[0]!.goal).toBe("Plan"));
    await waitFor(() => expect(screen.getByRole("button", { name: "Save" })).toBeEnabled());
    expect(await field("Goal")).toHaveValue("Plan the beds");
  });

  it.each([
    ["goal", async () => fireEvent.change(await field("Goal"), { target: { value: "Plan the beds" } })],
    ["instructions", async () => fireEvent.change(await field("Instructions"), { target: { value: "Be brief" } })],
    ["privacy", async () => fireEvent.click(await screen.findByRole("radio", { name: /Allow online models/ }, { timeout: 8000 }))],
  ])("asks before leaving with an unsaved %s", async (_, change) => {
    stored = [project("Garden")];
    const app = open("/projects/Garden");
    await change();
    fireEvent.click(screen.getByRole("link", { name: "All projects" }));
    const question = await screen.findByRole("alertdialog", { name: "Leave without saving?" });
    expect(app.state.location.pathname).toBe("/projects/Garden");
    fireEvent.click(within(question).getByRole("button", { name: "Stay" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(app.state.location.pathname).toBe("/projects/Garden");
    expect(screen.getByText("Not saved yet")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("link", { name: "All projects" }));
    fireEvent.click(await screen.findByRole("button", { name: "Leave without saving" }));
    await waitFor(() => expect(app.state.location.pathname).toBe("/projects"));
    expect(sent).toEqual([]);
  });

  it("leaves without asking when nothing is unsaved", async () => {
    stored = [project("Garden")];
    const app = open("/projects/Garden");
    fireEvent.change(await field("Goal"), { target: { value: "Plan the beds" } });
    fireEvent.click(await button("Save"));
    await screen.findByText("Saved");
    fireEvent.click(screen.getByRole("link", { name: "All projects" }));
    await waitFor(() => expect(app.state.location.pathname).toBe("/projects"));
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("offers only the privacy choices that can be kept, and shows an older one truthfully", async () => {
    stored = [project("Garden"), project("Quiet", { llm_policy: "no_llm" })];
    open("/projects/Garden");
    await field("Goal");
    expect(screen.getAllByRole("radio").map((r) => r.getAttribute("value"))).toEqual(["local_only", "ask_each_time", "remote_allowed"]);
    expect(screen.getByRole("radio", { name: /Only on this computer/ })).toBeChecked();
    cleanup();
    open("/projects/Quiet");
    await field("Goal");
    expect(screen.getByRole("radio", { name: /No AI writing/ })).toBeChecked();
  });

  it("adds and removes a collection", async () => {
    stored = [project("Garden")];
    open("/projects/Garden");
    const picker = await field("Add a collection");
    expect(await screen.findByText("No files in this project yet.")).toBeInTheDocument();
    fireEvent.change(picker, { target: { value: "notes" } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    const remove = await button("Remove notes from this project");
    expect(within(picker).queryByRole("option", { name: "notes" })).toBeNull();
    fireEvent.click(remove);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Remove notes from this project" })).toBeNull());
    expect(sent).toEqual([
      { method: "PUT", path: "/v1/projects/Garden/collections/notes", body: { access: "read" } },
      { method: "DELETE", path: "/v1/projects/Garden/collections/notes", body: undefined },
    ]);
  });

  it("offers only collections that fit the privacy of the project", async () => {
    stored = [project("Garden"), project("Open", { llm_policy: "remote_allowed" })];
    open("/projects/Garden");
    await screen.findByRole("option", { name: "notes" }, { timeout: 8000 });
    expect(screen.queryByRole("option", { name: "news" })).toBeNull();
    expect(screen.getByText(/allow more online use than this project cannot be added/)).toBeInTheDocument();
    cleanup();
    open("/projects/Open");
    expect(await screen.findByRole("option", { name: "news" }, { timeout: 8000 })).toBeInTheDocument();
    expect(screen.queryByText(/cannot be added/)).toBeNull();
  });

  it("counts the collections one may not read and removes them", async () => {
    stored = [project("Garden")];
    hidden = 2;
    open("/projects/Garden");
    expect(await screen.findByText("2 more collections are here that you may not read.", {}, { timeout: 8000 })).toBeInTheDocument();
    expect(screen.queryByText("No files in this project yet.")).toBeNull();
    fireEvent.click(await button("Remove what I may not read from this project"));
    expect(await screen.findByText("No files in this project yet.")).toBeInTheDocument();
    expect(sent).toEqual([{ method: "DELETE", path: "/v1/projects/Garden/hidden-collections", body: undefined }]);
  });

  it("opens and starts chats from the project only while developer tools are on", async () => {
    stored = [project("Garden")];
    talks = [{ id: "t1", title: "Which seeds first?", updated_at: Date.now() }];
    open("/projects/Garden");
    await screen.findByText("Which seeds first?", {}, { timeout: 8000 });
    expect(screen.queryByRole("link", { name: "Which seeds first?" })).toBeNull();
    expect(screen.queryByRole("link", { name: "New chat" })).toBeNull();
    act(() => useApp.getState().setDeveloperTools(true));
    expect(screen.getByRole("link", { name: "Which seeds first?" })).toHaveAttribute("href", "/chat?c=t1&project=Garden");
    expect(screen.getByRole("link", { name: "New chat" })).toHaveAttribute("href", "/chat?project=Garden");
  });

  it("still lists the conversations of an archived project", async () => {
    stored = [project("Garden", { status: "archived" })];
    talks = [{ id: "t1", title: "Which seeds first?", updated_at: Date.now() }];
    open("/projects/Garden");
    expect(await screen.findByText("Which seeds first?", {}, { timeout: 8000 })).toBeInTheDocument();
    expect(fetch).not.toHaveBeenCalledWith("/v1/conversations?project_id=Garden&status=active", expect.anything());
  });

  it("lists conversations once the project has some", async () => {
    stored = [project("Garden")];
    open("/projects/Garden");
    await button("Archive project");
    await waitFor(() => expect(fetch).toHaveBeenCalledWith("/v1/conversations?project_id=Garden&status=active", expect.anything()));
    expect(screen.queryByText("Conversations")).toBeNull();
    cleanup();
    talks = [{ id: "t1", title: "Which seeds first?", updated_at: Date.now() }, { id: "t2", title: "", updated_at: Date.now() }];
    open("/projects/Garden");
    const list = await screen.findByRole("list", { name: "Conversations in this project" }, { timeout: 8000 });
    expect(within(list).getAllByRole("listitem").map((l) => l.firstChild?.textContent)).toEqual(["Which seeds first?", "Untitled"]);
  });

  it("archives a project and brings it back", async () => {
    stored = [project("Garden")];
    open("/projects/Garden");
    fireEvent.click(await button("Archive project"));
    const back = await button("Bring back");
    expect(await field("Goal")).toBeDisabled();
    expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
    fireEvent.click(back);
    await button("Archive project");
    expect(sent.map((s) => s.body)).toEqual([{ status: "archived" }, { status: "active" }]);
  });

  it("does not offer to archive the project every install starts with", async () => {
    stored = [project("default")];
    open("/projects/default");
    await field("Goal");
    expect(screen.queryByRole("button", { name: "Archive project" })).toBeNull();
  });

  it("erases a project only once its name is typed, keeping what was unticked", async () => {
    stored = [project("Garden")];
    const app = open("/projects/Garden");
    fireEvent.click(await button("Erase Garden"));
    const erase = await button("Erase for good");
    expect(erase).toBeDisabled();
    expect(screen.getByText("News stays: a deleted project that is not erased still uses it.")).toBeInTheDocument();
    expect(screen.getByText("Your files in /home/me/plants are not touched.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("checkbox", { name: /Papers/ }));
    fireEvent.change(await field("Type the project name to erase it"), { target: { value: "Garden" } });
    fireEvent.click(erase);
    expect(await screen.findByText("The project is erased.", {}, { timeout: 8000 })).toBeInTheDocument();
    expect(sent).toEqual([{ method: "POST", path: "/v1/projects/Garden/erase", body: { name: "Garden", seen: "as-shown", collections: ["notes"] } }]);
    fireEvent.click(await button("Done"));
    await waitFor(() => expect(app.state.location.pathname).toBe("/projects"), { timeout: 8000 });
  });

  it("lists deleted projects whose text is still stored", async () => {
    deleted = [{ id: "old", name: "Old shed", deleted_at: 1 }];
    open("/projects");
    expect(await button("Erase Old shed")).toBeInTheDocument();
  });

  it("says when a project does not exist", async () => {
    open("/projects/gone");
    expect(await screen.findByText("Project not found", {}, { timeout: 8000 })).toBeInTheDocument();
  });
});
