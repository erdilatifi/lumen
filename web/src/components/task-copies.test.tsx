import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setApiKey } from "@/api/backend-context";
import type { TaskCopy } from "@/api/types";
import { TaskCopyList } from "./task-copies";

const COPY: TaskCopy = { task_id: "t1", branch: "lumen/t1", bytes: 2048, running: false, conversation_id: "c", created_at: Date.now() };
const NOTHING = { removed: false, changed: [], ignored: [], hidden: [], commits: [] };

let copies: TaskCopy[];
let work: string[];
let removals: string[];

const respond = (path: string, method: string) => {
  if (method === "GET") return Response.json({ copies, bytes: 5_000_000 });
  removals.push(path);
  if (work.length > 0 && !path.endsWith("with_work=true")) return Response.json({ ...NOTHING, changed: work });
  copies = [];
  return Response.json({ ...NOTHING, removed: true });
};

const show = () =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TaskCopyList project="p" />
    </QueryClientProvider>,
  );

const ask = async () => fireEvent.click(await screen.findByRole("button", { name: /^Remove the copy/ }));

describe("working copies of tasks", () => {
  beforeEach(() => {
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
    vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => respond(String(url).replace(/^https?:\/\/[^/]+/, ""), init?.method ?? "GET")));
    setApiKey("lmn_test");
    copies = [COPY];
    work = [];
    removals = [];
  });
  afterEach(() => {
    cleanup();
    setApiKey("");
  });

  it("removes a copy only after a yes", async () => {
    show();
    expect(await screen.findByText(/5\.0 MB/)).toBeInTheDocument();
    await ask();
    expect(removals).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(screen.queryByText("Working copies")).toBeNull());
    expect(removals).toEqual(["/v1/projects/p/task-copies/t1?with_work=false"]);
  });

  it("names the work that would be lost and asks a second time", async () => {
    work = ["src/one.txt"];
    show();
    await ask();
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(await screen.findByText("src/one.txt")).toBeInTheDocument();
    expect(removals).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "Remove it and this work" }));
    await waitFor(() => expect(screen.queryByText("Working copies")).toBeNull());
    expect(removals.at(-1)).toBe("/v1/projects/p/task-copies/t1?with_work=true");
  });

  it("asks for a key before work is removed, and not before", async () => {
    setApiKey("");
    work = ["src/one.txt"];
    show();
    await ask();
    expect(screen.getByRole("button", { name: "Remove" })).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(await screen.findByRole("button", { name: "Remove it and this work" })).toBeDisabled();
    expect(screen.getByText(/this browser needs a key/)).toBeInTheDocument();
  });

  it("starts from the first question again after the work was kept", async () => {
    work = ["src/one.txt"];
    show();
    await ask();
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await screen.findByText("src/one.txt");
    fireEvent.click(screen.getByRole("button", { name: "Keep it" }));
    await ask();
    expect(screen.queryByRole("button", { name: "Remove it and this work" })).toBeNull();
  });

  it("offers no removal while the task runs", async () => {
    copies = [{ ...COPY, running: true }];
    show();
    expect(await screen.findByText("running")).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
  });
});
