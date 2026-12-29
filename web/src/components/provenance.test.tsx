import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import recorded from "../../public/replay/traces/01a1d971b76b77a0928391954c4f0f31.json";
import { useApp } from "@/state/app";
import { TraceDrawer } from "./trace-drawer";

vi.mock("@tanstack/react-router", () => ({ useNavigate: () => vi.fn() }));

describe("TraceDrawer provenance", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    useApp.setState({ traceId: null });
  });

  it("says why the record could not be saved", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async (path: string) =>
        path.includes("provenance")
          ? new Response(JSON.stringify({ detail: "no such trace" }), { status: 404 })
          : path.endsWith("/claims")
            ? new Response("[]")
            : path.endsWith("/lineage")
              ? new Response(JSON.stringify({ answer_id: recorded.id, in_chat: false, sentences: [] }))
            : new Response(JSON.stringify(recorded)),
      ),
    );
    useApp.setState({ traceId: recorded.id });
    render(
      <QueryClientProvider client={new QueryClient()}>
        <TraceDrawer />
      </QueryClientProvider>,
    );
    fireEvent.click(await screen.findByRole("button", { name: /Save source record/ }, { timeout: 8000 }));
    expect(await screen.findByText(/no such trace/, {}, { timeout: 8000 })).toBeInTheDocument();
  });
});
