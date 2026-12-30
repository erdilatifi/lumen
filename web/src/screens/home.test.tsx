import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "@/router";
import { useApp } from "@/state/app";

const slow = { timeout: 8000 };
const starter = (id: string, files: string, title: string) => ({ id, files, title, summary: `About ${title}`, kind: "document", fields: [{ name: "topic", label: "What is it about?", required: true }] });
const starters = [starter("compare-files", "several", "Compare files"), starter("research-topic", "links", "Research a topic"), starter("write-report", "optional", "Write a report")];
const file = (id: string) => ({ id, uri: `${id}.md`, title: id, updated_at: 1 });
const output = { id: "o", project_id: "default", kind: "document", title: "Report: Tea", current_version_id: "v2", created_at: 1, updated_at: 2 };
const version = (number: number, made_by: string, checked = "not_checked") => ({ id: `v${number}`, output_id: "o", number, made_by, checked, llm_policy: "local_only", created_at: number });
const text = (number: number, made_by: string, content: string) => ({ output: { ...output, current_version_id: `v${number}` }, version: version(number, made_by), content });

type Reply = { status?: number; body: unknown };
let replies: Record<string, (body: Record<string, unknown>) => Reply>;
let sent: { path: string; body: Record<string, unknown> }[];

const open = (address: string) => {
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

beforeEach(() => {
  localStorage.clear();
  useApp.setState(useApp.getInitialState(), true);
  sent = [];
  replies = {
    "GET /v1/starters": () => ({ body: starters }),
    "GET /v1/projects": () => ({ body: [{ id: "default", name: "My work" }] }),
    "GET /v1/outputs": () => ({ body: [output] }),
    "GET /v1/projects/default/collections": () => ({ body: { collections: [{ collection: { id: "c", name: "c" }, display_name: "Files", access: "write" }], hidden: 0 } }),
    "GET /v1/collections/c/documents": () => ({ body: [file("lease"), file("offer")] }),
    "GET /v1/outputs/o": () => ({ body: text(2, "user", "# Tea\n\nMy own words") }),
    "GET /v1/outputs/o/versions": () => ({ body: [version(1, "model"), version(2, "user")] }),
  };
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string, init?: RequestInit) => {
      const path = `${init?.method ?? "GET"} ${url.split("?")[0]}`;
      const body = init?.body ? JSON.parse(String(init.body)) : {};
      if (init?.method === "POST") sent.push({ path, body });
      const reply = replies[path]?.(body) ?? { status: 404, body: null };
      return new Response(JSON.stringify(reply.body), { status: reply.status ?? 200 });
    }),
  );
  Element.prototype.scrollIntoView = () => {};
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("Home", { timeout: 20_000 }, () => {
  it("shows every starter and the saved results", async () => {
    open("/");
    const list = await screen.findByRole("list", { name: "Ways to start" }, slow);
    expect(within(list).getAllByRole("button").map((b) => b.textContent)).toEqual(starters.map((s) => s.title + s.summary));
    expect(await screen.findByRole("button", { name: /^Report: Tea/ })).toBeInTheDocument();
  });

  it("compares only once two files are chosen and opens the saved result", async () => {
    replies["POST /v1/starters/compare-files/run"] = () => ({ status: 201, body: { ...text(1, "model", "Made text"), notes: ["One file is long. Only its start was read."] } });
    open("/?starter=compare-files");
    fireEvent.change(await screen.findByLabelText(/What is it about/, {}, slow), { target: { value: "Price" } });
    const start = screen.getByRole("button", { name: "Start" });
    fireEvent.click(await screen.findByRole("checkbox", { name: "lease" }));
    expect(start).toBeDisabled();
    fireEvent.click(screen.getByRole("checkbox", { name: "offer" }));
    expect(start).toBeEnabled();
    fireEvent.click(start);
    expect(await screen.findByText("Made text")).toBeInTheDocument();
    expect(screen.getByText("Written by the AI model and not checked.")).toBeInTheDocument();
    expect(screen.getByText("One file is long. Only its start was read.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
    expect(sent).toEqual([{ path: "POST /v1/starters/compare-files/run", body: { project_id: "default", fields: { topic: "Price" }, document_ids: ["lease", "offer"] } }]);
  });

  it("keeps what was typed when no AI model is set up", async () => {
    replies["POST /v1/starters/write-report/run"] = () => ({ status: 503, body: { type: "/problems/no-model-connected", detail: "no provider" } });
    open("/?starter=write-report");
    const topic = await screen.findByLabelText(/What is it about/, {}, slow);
    fireEvent.change(topic, { target: { value: "Tea" } });
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("No AI model is set up yet.");
    expect(topic).toHaveValue("Tea");
  });

  it("reads the saved results again when a run is stopped", async () => {
    const answer = vi.mocked(fetch).getMockImplementation()!;
    let lists = 0;
    vi.mocked(fetch).mockImplementation((url, init) => {
      if (String(url).startsWith("/v1/outputs?")) lists += 1;
      if (!String(url).endsWith("/run")) return answer(url, init);
      return new Promise((_, fail) => init!.signal!.addEventListener("abort", () => fail(new DOMException("stopped", "AbortError"))));
    });
    open("/");
    fireEvent.click(await screen.findByRole("button", { name: /^Write a report/ }, slow));
    fireEvent.change(await screen.findByLabelText(/What is it about/), { target: { value: "Tea" } });
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    const before = lists;
    fireEvent.click(await screen.findByRole("button", { name: "Stop" }));
    expect(await screen.findByRole("button", { name: "Start" })).toBeEnabled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Home" }));
    await waitFor(() => expect(lists).toBeGreaterThan(before));
  });

  it("says that it does not search the web and reads only the pages named", async () => {
    const page = { ...file("p"), uri: "https://example.org/tea", updated_at: 1 };
    replies["GET /v1/collections/c/documents"] = () => ({ body: [file("lease"), page] });
    replies["POST /v1/collections/c/ingest"] = () => ({ body: { id: "j", created_at: 9 } });
    replies["GET /v1/jobs"] = () => ({ body: [{ id: "j", status: "succeeded", created_at: 9 }] });
    replies["POST /v1/starters/research-topic/run"] = () => ({ status: 201, body: { ...text(1, "model", "Read text"), notes: [] } });
    open("/?starter=research-topic");
    fireEvent.change(await screen.findByLabelText(/What is it about/, {}, slow), { target: { value: "Tea" } });
    expect(screen.getByText(/does not search the web itself yet/)).toBeInTheDocument();
    const links = screen.getByLabelText(/Which web pages/);
    fireEvent.change(links, { target: { value: "tea shops" } });
    expect(screen.getByText(/“tea” is not a web address/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Start" })).toBeDisabled();
    fireEvent.change(links, { target: { value: "https://example.org/tea\nhttps://example.org/gone" } });
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(await screen.findByText("Read text", {}, slow)).toBeInTheDocument();
    expect(screen.getByText("One page could not be read.")).toBeInTheDocument();
    expect(sent.at(-1)!.body.document_ids).toEqual(["p"]);
  });
});

describe("a saved result", { timeout: 20_000 }, () => {
  it("still says after a restart what was checked, also in the copied text", async () => {
    const copied = vi.fn(async () => {});
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText: copied } }));
    const checked = version(1, "model", "checked");
    replies["GET /v1/outputs/o"] = () => ({ body: { output: { ...output, current_version_id: "v2" }, version: version(2, "user"), content: "My own words" } });
    replies["GET /v1/outputs/o/versions"] = () => ({ body: [checked, version(2, "user")] });
    replies["GET /v1/outputs/o/versions/v1"] = () => ({ body: { output: { ...output, current_version_id: "v2" }, version: checked, content: "Found words" } });
    open("/?result=o");
    expect(await screen.findByText("Last changed by hand and not checked.", {}, slow)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    expect(copied).toHaveBeenCalledWith("My own words\n\nLast changed by hand and not checked.");
    const versions = await screen.findByRole("combobox", { name: "Version" });
    expect(within(versions).getAllByRole("option").map((o) => o.textContent)).toEqual(["Version 2, you, not checked", "Version 1, AI model, checked"]);
    fireEvent.change(versions, { target: { value: "v1" } });
    expect(await screen.findByText("Checked against your files when it was written.")).toBeInTheDocument();
  });

  it("shows what the AI model changed and goes back to the user's text", async () => {
    replies["POST /v1/outputs/o/revise"] = () => ({ status: 201, body: text(3, "model", "# Tea\n\nOther words") });
    replies["GET /v1/outputs/o/compare"] = () => ({
      body: { from: version(2, "user"), to: version(3, "model"), lines: [{ change: "same", text: "# Tea" }, { change: "removed", text: "My own words" }, { change: "added", text: "Other words" }] },
    });
    replies["POST /v1/outputs/o/versions/v2/restore"] = () => ({ status: 201, body: text(4, "user", "# Tea\n\nMy own words") });
    open("/?result=o");
    fireEvent.change(await screen.findByRole("textbox", { name: "Ask the AI model for a change" }, slow), { target: { value: "Shorter" } });
    replies["GET /v1/outputs/o/versions"] = () => ({ body: [version(1, "model"), version(2, "user"), version(3, "model")] });
    fireEvent.click(screen.getByRole("button", { name: "Change" }));
    const changed = await screen.findByRole("region", { name: "Changed lines" }, slow);
    expect(changed).toHaveTextContent("Removed: My own words");
    expect(changed).toHaveTextContent("Added: Other words");
    expect(sent[0]!.body).toEqual({ after: "v2", request: "Shorter" });
    fireEvent.click(screen.getByRole("button", { name: "Go back to version 2" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Changed lines" })).toBeNull());
    expect(screen.getByText("My own words")).toBeInTheDocument();
    expect(sent.at(-1)!.path).toBe("POST /v1/outputs/o/versions/v2/restore");
  });

  it("keeps the typed text when a newer version exists", async () => {
    replies["POST /v1/outputs/o/versions"] = () => ({ status: 409, body: { detail: "conflict: there is a newer version" } });
    open("/?result=o");
    fireEvent.click(await screen.findByRole("button", { name: "Edit" }, slow));
    const box = screen.getByRole("textbox", { name: "Text of the result" });
    fireEvent.change(box, { target: { value: "Long work" } });
    fireEvent.click(screen.getByRole("button", { name: "Save as a new version" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/^There is a newer version$/);
    expect(box).toHaveValue("Long work");
    expect(sent[0]!.body).toEqual({ after: "v2", content: "Long work" });
  });

  it("never turns an address in the text into a link and deletes only when asked twice", async () => {
    replies["GET /v1/outputs/o"] = () => ({ body: text(2, "model", "[click](https://evil.example) <img src=x>") });
    replies["DELETE /v1/outputs/o"] = () => ({ body: null });
    const app = open("/?result=o");
    const shown = await screen.findByText(/evil\.example/, {}, slow);
    expect(within(shown).queryByRole("link")).toBeNull();
    expect(document.querySelector("article img")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(fetch).not.toHaveBeenCalledWith("/v1/outputs/o", expect.objectContaining({ method: "DELETE" }));
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(app.state.location.search).toEqual({}));
    expect(fetch).toHaveBeenCalledWith("/v1/outputs/o", expect.objectContaining({ method: "DELETE" }));
  });
});
