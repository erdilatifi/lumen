import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useApp } from "@/state/app";
import ObservatoryScreen from "./observatory";

vi.mock("@tanstack/react-router", () => ({
  useSearch: () => ({ mode: "explore", view: "table" }),
  useNavigate: () => () => {},
}));

const slow = { timeout: 8000 };
const collection = (id: string) => ({ id, name: id, llm_policy: "local_only", document_count: 1, default_index_id: null });
const index = (id: string) => ({ id, pipeline: id, embedder: "e", chunk_count: 1 });

function answer(path: string): unknown {
  if (path === "/v1/collections") return [collection("one"), collection("two")];
  if (path === "/v1/collections/one/indexes") return [index("one-first"), index("one-second")];
  if (path === "/v1/collections/two/indexes") return [index("two-first")];
  return [];
}

describe("ObservatoryScreen", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("drops the chosen index when the collection changes", async () => {
    const asked: string[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (path: string) => {
        asked.push(path);
        return path.includes("/projection") ? new Response("{}", { status: 404 }) : new Response(JSON.stringify(answer(path)));
      }),
    );
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    useApp.setState({ collection: "one" });
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <ObservatoryScreen />
      </QueryClientProvider>,
    );
    const second = await screen.findByRole("option", { name: /one-second/ }, slow);
    fireEvent.change(second.closest("select")!, { target: { value: "one-second" } });
    await waitFor(() => expect(asked.some((p) => p.startsWith("/v1/indexes/one-second/"))).toBe(true), slow);
    act(() => useApp.getState().setCollection("two"));
    await waitFor(() => expect(asked.some((p) => p.startsWith("/v1/indexes/two-first/"))).toBe(true), slow);
  });
});
