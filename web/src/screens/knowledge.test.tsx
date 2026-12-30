import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConnectedFolder, FolderFile } from "@/api/types";
import { useApp } from "@/state/app";
import KnowledgeScreen from "./knowledge";

vi.mock("@tanstack/react-router", () => ({ Link: ({ to, hash, children }: { to: string; hash?: string; children: string }) => <a href={hash ? `${to}#${hash}` : to}>{children}</a> }));

const slow = { timeout: 8000 };
const collection = { id: "c", name: "notes", llm_policy: "local_only", document_count: 3, default_index_id: null };
const estimate = {
  location: "/home/me/papers",
  files: 5000,
  bytes: 340_000_000,
  seconds: 600,
  left_out: [{ reason: "It can hold passwords or keys.", count: 4, examples: [".env", "id_rsa", "keys.kdbx"] }],
};

let collections: unknown[];
let folders: ConnectedFolder[];
let paused: boolean | null;
let files: Record<string, FolderFile[]>;
let calls: { method: string; path: string; query?: string; body: unknown }[];

const folder = (patch: Partial<ConnectedFolder> = {}): ConnectedFolder => ({
  id: "s",
  collection_id: "c",
  name: "papers",
  location: "/home/me/papers",
  state: "ready",
  counts: { ok: 3, partial: 0, skipped: 0, failed: 0 },
  last_sync_at: Date.now() - 120_000,
  ...patch,
});

function answer(method: string, url: string): unknown {
  const [path, query] = url.split("?") as [string, string | undefined];
  if (path === "/v1/collections") return collections;
  if (path === "/v1/sources/estimate") return estimate;
  if (path === "/v1/background") {
    if (method === "PUT") paused = !paused;
    return paused === null ? null : { paused };
  }
  if (path === "/v1/sources/s/files") {
    const asked = new URLSearchParams(query);
    const from = Number(asked.get("offset"));
    return files[asked.get("state")!]!.slice(from, from + 50);
  }
  if (path === "/v1/sources/s/sync" || (path === "/v1/sources" && method === "POST")) {
    folders = [folder({ state: "reading", reading: { done: 0, total: 0 } })];
    return folders[0];
  }
  if (path === "/v1/sources/s" && method === "DELETE") {
    folders = [];
    return null;
  }
  return path === "/v1/sources" ? folders : [];
}

const show = () =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <KnowledgeScreen />
    </QueryClientProvider>,
  );

const called = (method: string, path: string) => calls.filter((c) => c.method === method && c.path === path);

describe("KnowledgeScreen", { timeout: 20_000 }, () => {
  beforeEach(() => {
    collections = [collection];
    folders = [];
    paused = null;
    files = {};
    calls = [];
    useApp.setState({ collection: "notes" });
    vi.stubGlobal(
      "fetch",
      vi.fn(async (url: string, init?: RequestInit) => {
        const method = init?.method ?? "GET";
        calls.push({ method, path: url.split("?")[0]!, query: url.split("?")[1], body: init?.body ? JSON.parse(init.body as string) : undefined });
        return new Response(JSON.stringify(answer(method, url)));
      }),
    );
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows what a folder would cost before anything is read", async () => {
    show();
    fireEvent.change(await screen.findByRole("textbox", { name: "Folder to add" }, slow), { target: { value: " /home/me/papers " } });
    fireEvent.click(screen.getByRole("button", { name: "Look at folder" }));
    await screen.findByText("5,000", {}, slow);
    expect(screen.getByText("340.0 MB")).toBeInTheDocument();
    expect(screen.getByText("about 10 minutes")).toBeInTheDocument();
    expect(screen.getByText(/It can hold passwords or keys/)).toHaveTextContent("4 · It can hold passwords or keys.");
    expect(called("POST", "/v1/sources")).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Start reading" }));
    await screen.findByText("reading", {}, slow);
    expect(called("POST", "/v1/sources")[0]!.body).toEqual({ collection: "c", location: "/home/me/papers" });
    expect(screen.queryByText("about 10 minutes")).toBeNull();
  });

  it("fills in the folder chosen in the desktop app and looks at it", async () => {
    vi.stubGlobal("lumenChooseFolder", vi.fn().mockResolvedValueOnce(null).mockResolvedValueOnce("/home/me/papers"));
    show();
    const choose = await screen.findByRole("button", { name: "Choose folder" }, slow);
    fireEvent.click(choose);
    await waitFor(() => expect(window.lumenChooseFolder).toHaveBeenCalledTimes(1));
    expect(called("POST", "/v1/sources/estimate")).toEqual([]);
    fireEvent.click(choose);
    await screen.findByText("5,000", {}, slow);
    expect(screen.getByRole("textbox", { name: "Folder to add" })).toHaveValue("/home/me/papers");
    expect(called("POST", "/v1/sources/estimate")[0]!.body).toEqual({ collection: "c", location: "/home/me/papers" });
  });

  it("offers no folder dialog in a browser", async () => {
    show();
    await screen.findByRole("textbox", { name: "Folder to add" }, slow);
    expect(screen.queryByRole("button", { name: "Choose folder" })).toBeNull();
  });

  it("forgets the estimate when another path is typed", async () => {
    show();
    const path = await screen.findByRole("textbox", { name: "Folder to add" }, slow);
    fireEvent.change(path, { target: { value: "/home/me/papers" } });
    fireEvent.click(screen.getByRole("button", { name: "Look at folder" }));
    await screen.findByRole("button", { name: "Start reading" }, slow);
    fireEvent.change(path, { target: { value: "/home/me/other" } });
    await waitFor(() => expect(screen.queryByRole("button", { name: "Start reading" })).toBeNull(), slow);
  });

  it("says how far reading is and that the first files can be asked about", async () => {
    folders = [folder({ state: "reading", reading: { done: 180, total: 5000 }, counts: { ok: 100, partial: 0, skipped: 0, failed: 0 } })];
    show();
    expect(await screen.findByText(/180 of 5,000 files checked/, {}, slow)).toHaveTextContent("You can already ask about 100 files.");
    expect(screen.getByRole("progressbar", { name: "Reading papers" })).toHaveAttribute("aria-valuenow", "180");
    folders = [folder({ counts: { ok: 5000, partial: 0, skipped: 0, failed: 0 } })];
    expect(await screen.findByText("up to date", {}, slow)).toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });

  it("lists every file that was not read with its reason and tries again", async () => {
    folders = [folder({ counts: { ok: 3, partial: 1, skipped: 51, failed: 1 } })];
    files = {
      failed: [{ path: "scan.pdf", reason: "The PDF has no text." }],
      partial: [{ path: "half.pdf", reason: "2 of 4 pages have no text." }],
      skipped: Array.from({ length: 51 }, (_, i) => ({ path: `photo-${i}.heic`, reason: "Lumen cannot read this kind of file." })),
    };
    show();
    fireEvent.click(await screen.findByRole("button", { name: "1 partly read" }, slow));
    await screen.findByText("2 of 4 pages have no text.", {}, slow);
    fireEvent.click(screen.getByRole("button", { name: "51 skipped" }));
    await screen.findByText("photo-49.heic", {}, slow);
    expect(screen.queryByText("photo-50.heic")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Show more" }));
    await screen.findByText("photo-50.heic", {}, slow);
    fireEvent.click(screen.getByRole("button", { name: "1 failed" }));
    const row = (await screen.findByText("scan.pdf", {}, slow)).closest("li")!;
    expect(row).toHaveTextContent("The PDF has no text.");
    fireEvent.click(within(row).getByRole("button", { name: "Try scan.pdf again" }));
    await waitFor(() => expect(called("POST", "/v1/sources/s/sync").map((c) => c.query)).toEqual(["path=scan.pdf"]), slow);
  });

  it("shows a folder that is away as not reachable, never as deleted", async () => {
    folders = [folder({ state: "not_reachable" })];
    show();
    await screen.findByText("not reachable", {}, slow);
    expect(screen.getByText(/Nothing was deleted, and you can still ask about its files/)).toBeInTheDocument();
    expect(screen.getByText("3 files read")).toBeInTheDocument();
    expect(screen.getByText("Last update 2m ago")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(called("POST", "/v1/sources/s/sync").map((c) => c.query)).toEqual([undefined]), slow);
  });

  it("removes a folder only after a second yes", async () => {
    folders = [folder()];
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Remove papers" }, slow));
    expect(screen.getByText(/The files on your disk stay, and Lumen keeps the text it has read/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Keep it" }));
    expect(screen.getByRole("button", { name: "Remove papers" })).toHaveFocus();
    expect(called("DELETE", "/v1/sources/s")).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Remove papers" }));
    fireEvent.click(screen.getByRole("button", { name: "Remove folder" }));
    await screen.findByText("No folders yet", {}, slow);
    expect(called("DELETE", "/v1/sources/s")).toHaveLength(1);
  });

  it("gives a key that may only read no buttons to change a folder", async () => {
    folders = [folder({ location: null })];
    show();
    await screen.findByText("up to date", {}, slow);
    expect(screen.queryByRole("button", { name: "Check again" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Remove papers" })).toBeNull();
  });

  it("pauses and resumes the background checks", async () => {
    paused = false;
    show();
    await screen.findByText("Lumen checks your folders for changes in the background.", {}, slow);
    fireEvent.click(screen.getByRole("button", { name: "Pause" }));
    await screen.findByText(/^Background checks are paused/, {}, slow);
    fireEvent.click(screen.getByRole("button", { name: "Resume" }));
    await screen.findByRole("button", { name: "Pause" }, slow);
    expect(called("PUT", "/v1/background").map((c) => c.body)).toEqual([{ paused: true }, { paused: false }]);
  });

  it("offers no pause to a key that may not see the background work", async () => {
    show();
    await screen.findByText("No folders yet", {}, slow);
    expect(screen.queryByRole("button", { name: "Pause" })).toBeNull();
  });

  it("asks for a collection first when there is none", async () => {
    collections = [];
    show();
    await screen.findByText("No collection yet", {}, slow);
    expect(screen.queryByRole("textbox", { name: "Folder to add" })).toBeNull();
    expect(screen.getByRole("button", { name: "Create" })).toBeInTheDocument();
  });
});
