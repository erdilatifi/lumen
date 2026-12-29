import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createClient } from "@/api/client";
import type { OutputText } from "@/api/types";
import { TooltipProvider } from "@/components/ui/tooltip";
import { OutputView, TICK_WAIT_MS } from "./output-view";

const api = { mode: "live", output: vi.fn(), addOutputVersion: vi.fn(), outputVersions: vi.fn() };

vi.mock("@/api/backend-context", () => ({ backend: () => api }));

const result = (kind: "document" | "checklist", content: string, number = 1): OutputText => ({
  content,
  sources: [{ tag: "[S1]", name: null }],
  output: { id: `o-${kind}`, title: "Packing", kind, project_id: "p", workspace_id: "w", created_by: "me", created_at: 0, updated_at: 0, current_version_id: `v${number}` },
  version: { id: `v${number}`, output_id: `o-${kind}`, number, made_by: "model", checked: "not_checked", llm_policy: "local_only", created_by: "me", created_at: 0 },
});

const show = (id: string, client = createClient()) =>
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider>
        <OutputView id={id} beside onBack={() => {}} />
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
