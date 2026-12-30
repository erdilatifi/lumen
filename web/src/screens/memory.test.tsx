import { QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { createClient } from "@/api/client";
import type { Fact } from "@/api/types";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "@/router";
import { useApp } from "@/state/app";

const slow = { timeout: 8000 };
const fact = (id: string, more: Partial<Fact> = {}): Fact => ({
  id,
  workspace_id: "local",
  project_id: null,
  kind: "fact",
  statement: id,
  level: 2,
  origin: "user",
  status: "active",
  created_by: "owner",
  created_at: 1,
  updated_at: 1,
  local_only: false,
  ...more,
});
const projects = [
  { id: "garden", name: "Garden", status: "active" },
  { id: "old", name: "Old house", status: "archived" },
];

let stored: Fact[] = [];
let sent: { method: string; path: string; body?: unknown }[] = [];
let refuse: string | null = null;
let cleaned = true;
let answers = 0;

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

async function answer(url: string, init?: RequestInit) {
  const method = init?.method ?? "GET";
  const path = url.split("?")[0]!;
  const body = init?.body ? (JSON.parse(String(init.body)) as Partial<Fact>) : undefined;
  if (path === "/v1/projects") return json(projects);
  if (path.endsWith("/learned")) return json({ available: true, enabled: true, signals: { signals: 0, more: false, strong: 0, medium: 0, weak: 0, kinds: {} }, trial: null, changes: [] });
  if (path === "/v1/facts/export") return json({ version: 1, exported_at: 1, facts: stored });
  if (!path.startsWith("/v1/facts")) return json([]);
  if (method === "GET") return json(stored);
  sent.push({ method, path, ...(body && { body }) });
  if (refuse) return json({ title: "Conflict", detail: refuse }, 409);
  const id = decodeURIComponent(path.split("/")[3] ?? "");
  if (!id) {
    const known = stored.find((f) => f.statement === body?.statement);
    if (known) return json(known);
    stored = [fact("new", body), ...stored];
    return json(stored[0], 201);
  }
  if (method === "DELETE") {
    stored = stored.filter((f) => f.id !== id);
    return json({ ids: [id], log_cleaned: cleaned, answers });
  }
  stored = stored.map((f) => (f.id === id ? { ...f, ...(path.endsWith("/confirm") ? { level: 2 } : { ...body, ...(body?.expires_at === null && { status: "active" }) }) } : f));
  return json(stored.find((f) => f.id === id));
}

const open = async () => {
  const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: ["/memory"] }) });
  render(
    <QueryClientProvider client={createClient()}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
  await screen.findByRole("search", { name: "Find in memory" }, slow);
};

const read = (blob: Blob) =>
  new Promise<string>((done) => {
    const reader = new FileReader();
    reader.onload = () => done(String(reader.result));
    reader.readAsText(blob);
  });

const button = (name: string) => screen.getByRole("button", { name });
const type = (name: string, value: string) => fireEvent.change(screen.getByLabelText(name), { target: { value } });
const rows = () => within(screen.getByRole("list", { name: "Memory" })).getAllByRole("listitem");
const texts = () => rows().map((row) => row.querySelector("p")!.textContent);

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

describe("Memory", { timeout: 20_000 }, () => {
  beforeEach(() => {
    localStorage.clear();
    useApp.setState(useApp.getInitialState(), true);
    stored = [];
    sent = [];
    refuse = null;
    cleaned = true;
    answers = 0;
    vi.stubGlobal("fetch", vi.fn(answer));
  });
  afterEach(cleanup);

  it("remembers a new statement", async () => {
    await open();
    expect(screen.getByText("Nothing yet. Tell Lumen something above.")).toBeInTheDocument();
    expect(button("Remember")).toBeDisabled();
    type("Remember this", "  I like tea ");
    type("Kind", "preference");
    fireEvent.click(button("Remember"));
    expect(await screen.findByRole("button", { name: "Forget: I like tea" })).toBeInTheDocument();
    expect(sent).toEqual([{ method: "POST", path: "/v1/facts", body: { statement: "I like tea", kind: "preference" } }]);
    expect(screen.getByLabelText("Remember this")).toHaveValue("");
  });

  it("finds by words, project, level and origin and hides what is old", async () => {
    stored = [
      fact("Größe in Metern"),
      fact("Water at noon", { project_id: "garden", level: 1, origin: "document" }),
      fact("Water at night", { status: "replaced", replaced_by: "x" }),
    ];
    await open();
    expect(texts()).toEqual(["Größe in Metern", "Water at noon"]);
    expect(screen.getByText("2 in memory, 1 no longer used")).toBeInTheDocument();
    expect(rows()[1]).toHaveTextContent("Suggested · Fact · Garden · From: a document");
    type("Search", "GRÖßE  in");
    expect(texts()).toEqual(["Größe in Metern"]);
    type("Search", "");
    type("Where it counts", "garden");
    expect(texts()).toEqual(["Water at noon"]);
    type("Where it counts", "everywhere");
    expect(texts()).toEqual(["Größe in Metern"]);
    type("Where it counts", "");
    type("How sure", "1");
    expect(texts()).toEqual(["Water at noon"]);
    type("How sure", "");
    type("Where it came from", "user");
    expect(texts()).toEqual(["Größe in Metern"]);
    fireEvent.click(screen.getByLabelText("Also show what is no longer used"));
    expect(texts()).toEqual(["Größe in Metern", "Water at night"]);
    expect(screen.queryByRole("button", { name: "Change: Water at night" })).toBeNull();
    type("Search", "nothing like this");
    expect(screen.getByText("Nothing matches.")).toBeInTheDocument();
  });

  it("shows 200 facts in parts and searches all of them", async () => {
    stored = Array.from({ length: 200 }, (_, n) => fact(`Fact ${n + 1}.`));
    await open();
    expect(rows()).toHaveLength(50);
    expect(screen.getByText("200 in memory")).toBeInTheDocument();
    fireEvent.click(button("Show 50 more"));
    expect(rows()).toHaveLength(100);
    type("Search", "Fact 200.");
    expect(texts()).toEqual(["Fact 200."]);
    expect(screen.getByRole("status")).toHaveTextContent("1 of 200 shown");
  });

  it("confirms a suggestion and keeps the keyboard in its row", async () => {
    stored = [fact("Tea at four", { level: 1, origin: "tool" }), fact("Mine")];
    await open();
    expect(screen.queryByRole("button", { name: "Confirm: Mine" })).toBeNull();
    fireEvent.click(button("Confirm: Tea at four"));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Confirm: Tea at four" })).toBeNull());
    expect(sent).toEqual([{ method: "POST", path: "/v1/facts/Tea%20at%20four/confirm" }]);
    expect(button("Change: Tea at four")).toHaveFocus();
  });

  it("sends only what was changed", async () => {
    stored = [fact("tea", { statement: "Likes tea", project_id: "garden" })];
    await open();
    fireEvent.click(button("Change: Likes tea"));
    const form = within(screen.getByRole("form", { name: "Change: Likes tea" }));
    expect(form.getByLabelText("Text")).toHaveFocus();
    expect(form.getByRole("button", { name: "Save" })).toBeDisabled();
    expect(form.queryByRole("option", { name: "Old house" })).toBeNull();
    fireEvent.change(form.getByLabelText("Kind"), { target: { value: "preference" } });
    fireEvent.change(form.getByLabelText("Counts in"), { target: { value: "" } });
    fireEvent.click(form.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.queryByRole("form", { name: "Change: Likes tea" })).toBeNull());
    expect(sent).toEqual([{ method: "PATCH", path: "/v1/facts/tea", body: { kind: "preference", project_id: null } }]);
    expect(button("Change: Likes tea")).toHaveFocus();
    await waitFor(() => expect(rows()[0]).toHaveTextContent("Preference · Everywhere"));
  });

  it("says that a statement is already known and offers to confirm a suggestion", async () => {
    stored = [fact("Likes tea", { level: 1, origin: "document" })];
    await open();
    type("Remember this", "Likes tea");
    fireEvent.click(button("Remember"));
    expect(await screen.findByText("Lumen already knows this: Likes tea (Suggested, Fact)")).toBeInTheDocument();
    fireEvent.click(button("Confirm it"));
    expect(await screen.findByText("Lumen already knows this: Likes tea (Confirmed, Fact)")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Confirm it" })).toBeNull();
    expect(screen.getByLabelText("Remember this")).toHaveFocus();
    expect(sent[1]).toEqual({ method: "POST", path: "/v1/facts/Likes%20tea/confirm" });
    type("Remember this", "Likes cake");
    fireEvent.click(button("Remember"));
    await waitFor(() => expect(texts()).toContain("Likes cake"));
    expect(screen.queryByText(/already knows this/)).toBeNull();
  });

  it("moves the keyboard to the count when a confirmed or changed row leaves the list", async () => {
    stored = [fact("Tea at four", { level: 1 }), fact("Cake at five", { level: 1 }), fact("Likes milk")];
    await open();
    type("How sure", "1");
    const confirm = button("Confirm: Tea at four");
    confirm.focus();
    fireEvent.click(confirm);
    await waitFor(() => expect(texts()).toEqual(["Cake at five"]));
    await waitFor(() => expect(screen.getByRole("status")).toHaveFocus());

    type("How sure", "");
    type("Search", "milk");
    fireEvent.click(button("Change: Likes milk"));
    type("Text", "Likes water");
    fireEvent.click(button("Save"));
    await waitFor(() => expect(screen.getByText("Nothing matches.")).toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("status")).toHaveFocus());
  });

  it("shows what stays on this computer", async () => {
    stored = [fact("Private", { local_only: true }), fact("Open")];
    await open();
    expect(rows()[0]).toHaveTextContent("Stays on this computer");
    expect(rows()[1]).not.toHaveTextContent("Stays on this computer");
  });

  it("brings an expired entry back", async () => {
    stored = [fact("Summer hours", { status: "expired", expires_at: 5 }), fact("Winter hours", { status: "replaced" })];
    await open();
    expect(screen.getByRole("status")).toHaveTextContent("0 in memory, 2 no longer used");
    expect(screen.getByText("Nothing is in use now.")).toBeInTheDocument();
    fireEvent.click(screen.getByLabelText("Also show what is no longer used"));
    expect(screen.queryByRole("button", { name: "Use again: Winter hours" })).toBeNull();
    fireEvent.click(button("Use again: Summer hours"));
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("1 in memory, 1 no longer used"));
    expect(sent).toEqual([{ method: "PATCH", path: "/v1/facts/Summer%20hours", body: { expires_at: null } }]);
    expect(button("Change: Summer hours")).toHaveFocus();
  });

  it.each([
    ["fact 'x1' already says this", "Lumen already has another entry that says this."],
    ["fact 'x1' must not be sent to a remote model; it cannot move to a place where that is allowed", "This must stay on this computer. The change would allow it to leave, so it was not saved."],
    ["fact 'x1' is replaced", "This cannot be changed like that now. Load the page again to see how it is kept."],
  ])("explains a refusal in plain words: %s", async (detail, shown) => {
    stored = [fact("Likes tea")];
    refuse = detail;
    await open();
    fireEvent.click(button("Change: Likes tea"));
    type("Text", "Likes coffee");
    fireEvent.click(button("Save"));
    expect(await screen.findByRole("alert")).toHaveTextContent(shown);
    expect(screen.getByLabelText("Text")).toHaveValue("Likes coffee");
  });

  it("asks before it forgets", async () => {
    stored = [fact("Likes tea"), fact("Likes cake")];
    await open();
    fireEvent.click(button("Forget: Likes tea"));
    const dialog = within(await screen.findByRole("alertdialog", { name: "Forget this?" }));
    expect(dialog.getByText("Likes tea")).toBeInTheDocument();
    fireEvent.click(dialog.getByRole("button", { name: "Keep it" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(button("Forget: Likes tea")).toHaveFocus());
    expect(sent).toEqual([]);

    fireEvent.click(button("Forget: Likes tea"));
    fireEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Forget" }));
    await waitFor(() => expect(texts()).toEqual(["Likes cake"]));
    expect(sent).toEqual([{ method: "DELETE", path: "/v1/facts/Likes%20tea" }]);
    await waitFor(() => expect(screen.getByRole("status")).toHaveFocus());
    expect(screen.getByRole("status")).toHaveTextContent("Forgotten. 1 in memory");
  });

  it("says where the words stay before it forgets", async () => {
    stored = [fact("Likes tea"), fact("Tea")];
    await open();
    fireEvent.click(button("Forget: Likes tea"));
    const long = await screen.findByRole("alertdialog");
    expect(long).toHaveTextContent("taken out of the chats of whoever saved it");
    expect(long).toHaveTextContent("answers asked outside a chat and backups made before now still hold them");
    fireEvent.click(within(long).getByRole("button", { name: "Keep it" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    fireEvent.click(button("Forget: Tea"));
    expect(await screen.findByRole("alertdialog")).toHaveTextContent("only taken out of the message it came from");
  });

  it("counts an emoji as one letter, as the store does", async () => {
    stored = [fact("Tea 🍵🍵🍵")];
    await open();
    fireEvent.click(button("Forget: Tea 🍵🍵🍵"));
    expect(await screen.findByRole("alertdialog")).toHaveTextContent("only taken out of the message it came from");
  });

  it("says when the last copy goes later", async () => {
    stored = [fact("Likes tea")];
    cleaned = false;
    await open();
    fireEvent.click(button("Forget: Likes tea"));
    fireEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Forget" }));
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("the last copy goes when Lumen is closed"));
  });

  it("says how many answers may still say what was forgotten", async () => {
    stored = [fact("Likes tea")];
    answers = 2;
    await open();
    fireEvent.click(button("Forget: Likes tea"));
    fireEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Forget" }));
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Forgotten. 2 answers used it and may still say it in other words."));
  });

  it("saves a copy as a file", async () => {
    stored = [fact("Likes tea")];
    const saved: Blob[] = [];
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: (blob: Blob) => (saved.push(blob), "blob:x"), revokeObjectURL: () => {} }));
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
    await open();
    fireEvent.click(button("Save a copy"));
    await waitFor(() => expect(click).toHaveBeenCalledOnce());
    expect((click.mock.contexts[0] as HTMLAnchorElement).download).toBe("lumen-memory.json");
    expect((JSON.parse(await read(saved[0]!)) as { facts: Fact[] }).facts).toHaveLength(1);
    click.mockRestore();
  });
});
