import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createClient } from "@/api/client";
import { useDeleteOutput } from "@/api/outputs";
import type { OutputText } from "@/api/types";
import { TooltipProvider } from "@/components/ui/tooltip";
import { OutputView, TICK_WAIT_MS } from "./output-view";

const api = { mode: "live", output: vi.fn(), addOutputVersion: vi.fn(), outputVersions: vi.fn(), deleteOutput: vi.fn() };

vi.mock("@/api/backend-context", () => ({ backend: () => api }));

const result = (kind: "document" | "checklist", content: string, number = 1): OutputText => ({
  content,
  sources: [{ tag: "[S1]", name: null }],
  output: { id: `o-${kind}`, title: "Packing", kind, project_id: "p", workspace_id: "w", created_by: "me", created_at: 0, updated_at: 0, current_version_id: `v${number}` },
  version: { id: `v${number}`, output_id: `o-${kind}`, number, made_by: "model", checked: "not_checked", llm_policy: "local_only", created_by: "me", created_at: 0 },
});

const show = (id: string, client = createClient(), readOnly = false) =>
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider>
        <OutputView id={id} beside readOnly={readOnly} onBack={() => {}} />
      </TooltipProvider>
    </QueryClientProvider>,
  );

beforeEach(() => {
  vi.clearAllMocks();
  api.outputVersions.mockResolvedValue([]);
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("a saved result", () => {
  it("names a source that is no longer known", async () => {
    api.output.mockResolvedValue(result("document", "Take a tent [S1]."));
    show("o-document");
    expect(await screen.findByRole("region", { name: "Sources" })).toHaveTextContent("[S1] this source is no longer known");
  });

  it("numbers a list broken by other items in order", async () => {
    api.output.mockResolvedValue(result("document", "1. a\n   - x\n2. b\n\n3. c"));
    show("o-document");
    const lists = await screen.findAllByRole("list");
    const ordered = lists.filter((list) => list.tagName === "OL") as HTMLOListElement[];
    expect(ordered.map((list) => [list.start, list.children.length])).toEqual([[1, 1], [2, 2]]);
    expect(lists.find((list) => list.tagName === "UL" && list.textContent === "x")?.style.marginLeft).toBe("1.25rem");
  });

  it("shows no edit form for a result that may only be read, and keeps the text", async () => {
    api.output.mockResolvedValue(result("document", "Take a tent."));
    const client = createClient();
    client.setQueryData(["output-draft", "o-document"], { text: "Take two tents.", after: "v1" });
    show("o-document", client, true);
    expect(await screen.findByText("Take a tent.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Text of the result" })).toBeNull();
    expect(client.getQueryData(["output-draft", "o-document"])).toBeDefined();
  });

  it("drops the unsaved text of a deleted result", async () => {
    api.output.mockResolvedValue(result("document", "Take a tent."));
    api.deleteOutput.mockResolvedValue(undefined);
    const client = createClient();
    client.setQueryData(["output-draft", "o-document"], { text: "Take two tents.", after: "v1" });
    const { result: deleting } = renderHook(() => useDeleteOutput(() => {}), {
      wrapper: ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>,
    });
    await act(() => deleting.current.mutateAsync("o-document"));
    expect(client.getQueryData(["output-draft", "o-document"])).toBeUndefined();
  });

  it("shows two sources with the same tag", async () => {
    const errors = vi.spyOn(console, "error");
    api.output.mockResolvedValue({ ...result("document", "Take a tent."), sources: [{ tag: "[S1]", name: "Plans" }, { tag: "[S1]", name: "Prices" }] });
    show("o-document");
    expect(await screen.findByText("[S1] Plans")).toBeInTheDocument();
    expect(screen.getByText("[S1] Prices")).toBeInTheDocument();
    expect(errors).not.toHaveBeenCalled();
    errors.mockRestore();
  });

  it("saves two quick ticks as one version", async () => {
    api.output.mockResolvedValue(result("checklist", "- [ ] tent\n- [ ] map"));
    api.addOutputVersion.mockResolvedValue(result("checklist", "- [x] tent\n- [x] map", 2));
    show("o-checklist");
    const [tent, map] = await screen.findAllByRole("checkbox");
    vi.useFakeTimers();
    fireEvent.click(tent!);
    await act(() => vi.advanceTimersByTimeAsync(TICK_WAIT_MS / 2));
    fireEvent.click(map!);
    expect(api.addOutputVersion).not.toHaveBeenCalled();
    await act(() => vi.advanceTimersByTimeAsync(TICK_WAIT_MS));
    expect(api.addOutputVersion).toHaveBeenCalledTimes(1);
    expect(api.addOutputVersion).toHaveBeenCalledWith("o-checklist", "v1", "- [x] tent\n- [x] map");
  });

  it("keeps an edit that was not saved when the result is closed and opened again", async () => {
    api.output.mockResolvedValue(result("document", "Take a tent."));
    const client = createClient();
    const first = show("o-document", client);
    fireEvent.click(await screen.findByRole("button", { name: "Edit" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Text of the result" }), { target: { value: "Take two tents." } });
    first.unmount();
    show("o-document", client);
    expect(await screen.findByRole("textbox", { name: "Text of the result" })).toHaveValue("Take two tents.");
  });
});
