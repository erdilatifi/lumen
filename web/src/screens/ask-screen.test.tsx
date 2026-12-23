import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useApp } from "@/state/app";
import { AskScreen } from "./ask";

vi.mock("@tanstack/react-router", () => ({ useNavigate: () => vi.fn() }));
vi.mock("@/components/corpus-field", () => ({ CorpusField: () => null, default: () => null }));

const slow = { timeout: 8000 };
const collection = (id: string) => ({ id, name: id, llm_policy: "local_only", document_count: 1, default_index_id: null });
const index = (id: string) => ({ id, pipeline: id, chunker: id, embedder: "e", chunk_count: 1 });

function answer(path: string): unknown {
  if (path === "/v1/collections") return [collection("one"), collection("two")];
  if (path === "/v1/collections/one/indexes") return [index("one-first")];
  if (path === "/v1/collections/two/indexes") return [index("two-first")];
  return [];
}

describe("AskScreen", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("asks without the other collection's index and not while text is being composed", async () => {
    const asked: Record<string, unknown>[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (path: string, init?: RequestInit) => {
        if (init?.method === "POST") asked.push(JSON.parse(String(init.body)));
        return path.includes("/projection") ? new Response("{}", { status: 404 }) : new Response(JSON.stringify(answer(path)));
      }),
    );
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    useApp.setState({ collection: "one", developerTools: true });
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <AskScreen />
      </QueryClientProvider>,
    );
    await screen.findByRole("option", { name: /one-first/ }, slow);
    fireEvent.change(screen.getByRole("combobox", { name: "Index" }), { target: { value: "one-first" } });
    act(() => useApp.getState().setCollection("two"));
    await screen.findByRole("option", { name: /two-first/ }, slow);
    const box = screen.getByRole("textbox", { name: "Question" });
    fireEvent.change(box, { target: { value: "why" } });
    fireEvent.keyDown(box, { key: "Enter", isComposing: true });
    expect(asked).toHaveLength(0);
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(asked).toHaveLength(1), slow);
    expect(asked[0]).toMatchObject({ collection: "two", query: "why" });
    expect(asked[0]!.index_id).toBeUndefined();
  });
});
