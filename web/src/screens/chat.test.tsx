import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "@/router";

const slow = { timeout: 8000 };
let status: "active" | "archived";
let imported: boolean;

const message = { status: "done", trace_ids: [], created_at: 1 };
const bodies = (): Record<string, unknown> => ({
  "/v1/projects/p": { id: "p", name: "Garden", goal: "", instructions: "", llm_policy: "local_only", status, created_at: 1, updated_at: 1 },
  "/v1/projects/p/collections": { collections: [], hidden: 0 },
  "/v1/collections": [],
  "/v1/conversations": [],
  "/v1/conversations/t": { id: "t", project_id: "p", title: "Seeds", status: "active", created_at: 1, updated_at: 1 },
  "/v1/facts": [{ id: "f", statement: "I sow in May.", kind: "fact", level: 2, status: "active", origin: "user", local_only: false, project_id: null, created_at: 1, updated_at: 1 }],
  "/v1/projects": [],
  "/v1/conversations/t/messages": [
    { ...message, imported, id: "q", role: "user", parts: [{ type: "text", version: 1, text: "Which first?" }] },
    { ...message, imported, id: "a", parent_id: "q", role: "assistant", answer_kind: "model", parts: [{ type: "text", version: 1, text: "Beans." }, { type: "memory", version: 1, facts: ["f", "gone"] }] },
  ],
});

beforeEach(() => {
  imported = false;
  Element.prototype.scrollIntoView = () => {};
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) => {
      const body = bodies()[url.split("?")[0]!];
      return new Response(JSON.stringify(body ?? null), { status: body ? 200 : 404 });
    }),
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const open = async () => {
  const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: ["/chat?c=t&project=p"] }) });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
  await screen.findByText("Beans.", {}, slow);
};

it("shows a chat of an archived project without a way to ask in it", { timeout: 20_000 }, async () => {
  status = "archived";
  await open();
  expect(await screen.findByText(/This project is archived/, {}, slow)).toBeInTheDocument();
  expect(screen.queryByRole("textbox", { name: "Question" })).toBeNull();
  expect(screen.getByRole("button", { name: "Try again" })).toBeDisabled();
  expect(fetch).toHaveBeenCalledWith("/v1/conversations?project_id=p&status=archived&limit=200", expect.anything());
  cleanup();
  status = "active";
  await open();
  expect(screen.getByRole("textbox", { name: "Question" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Try again" })).toBeEnabled();
});

it("shows the memories an answer used, with the means to change them, and offers to use memory", { timeout: 20_000 }, async () => {
  status = "active";
  await open();
  expect(screen.getByRole("checkbox", { name: "Use memory" })).not.toBeChecked();
  expect(screen.queryByText("I sow in May.")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Used 2 memories" }));
  const used = await screen.findByRole("list", { name: "Memories used" }, slow);
  expect(within(used).getByText("I sow in May.")).toBeInTheDocument();
  expect(within(used).getByRole("button", { name: "Change: I sow in May." })).toBeInTheDocument();
  expect(within(used).getByRole("button", { name: "Forget: I sow in May." })).toBeInTheDocument();
  expect(screen.getByText("1 of them is no longer kept.")).toBeInTheDocument();
});

it("says once, above the imported part, that it came from a project file", { timeout: 20_000 }, async () => {
  status = "active";
  await open();
  expect(screen.queryByText("From an imported project file")).toBeNull();
  cleanup();
  imported = true;
  await open();
  const line = screen.getByText("From an imported project file");
  expect(line.compareDocumentPosition(screen.getByText("Which first?"))).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
});
