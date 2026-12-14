import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ProvenanceButton } from "./trace-drawer";

describe("ProvenanceButton", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("says why the record could not be saved", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify({ detail: "no such trace" }), { status: 404 })));
    render(
      <QueryClientProvider client={new QueryClient()}>
        <ProvenanceButton id="abc" />
      </QueryClientProvider>,
    );
    fireEvent.click(screen.getByRole("button", { name: /Provenance/ }));
    expect(await screen.findByText(/no such trace/)).toBeInTheDocument();
  });
});
