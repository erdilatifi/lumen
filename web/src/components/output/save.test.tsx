import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createClient } from "@/api/client";
import { SaveAnswer } from "./save";

const api = { mode: "live", outputs: vi.fn(), createOutput: vi.fn(), previewOutput: vi.fn(), addOutputVersion: vi.fn() };

vi.mock("@/api/backend-context", () => ({ backend: () => api }));

const saved = vi.fn();

const show = () =>
  render(
    <QueryClientProvider client={createClient()}>
      <SaveAnswer open onOpenChange={() => {}} message="m1" text={"## Trip plan\nGo north."} project="p" onSaved={saved} />
    </QueryClientProvider>,
  );

beforeEach(() => {
  vi.clearAllMocks();
  api.outputs.mockResolvedValue([{ id: "o1", title: "Old plan" }]);
});
afterEach(cleanup);

describe("saving an answer", () => {
  it("sends the answer by its id and never its text", async () => {
    api.createOutput.mockResolvedValue({ output: { id: "o2" } });
    show();
    fireEvent.click(screen.getByRole("button", { name: "Save result" }));
    await vi.waitFor(() => expect(saved).toHaveBeenCalledWith("o2"));
    expect(api.createOutput).toHaveBeenCalledWith({ message_id: "m1", kind: "document", title: "Trip plan" });
  });

  it("shows the differences before it writes a new version", async () => {
    api.previewOutput.mockResolvedValue({ after: "v1", lines: [{ change: "removed", text: "Go south." }, { change: "added", text: "Go north." }] });
    api.addOutputVersion.mockResolvedValue({ output: { id: "o1" } });
    show();
    fireEvent.change(await screen.findByRole("combobox", { name: "Or use it as a new version of" }), { target: { value: "o1" } });
    expect(await screen.findByRole("list", { name: "Changes" })).toHaveTextContent("Removed: Go south.");
    expect(api.addOutputVersion).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Save as new version" }));
    await vi.waitFor(() => expect(saved).toHaveBeenCalledWith("o1"));
    expect(api.addOutputVersion).toHaveBeenCalledWith("o1", { message_id: "m1", after: "v1" });
  });
});
