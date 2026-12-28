import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useApp } from "@/state/app";
import CorpusScreen from "./corpus";

vi.mock("@tanstack/react-router", () => ({ useSearch: () => ({}) }));

const slow = { timeout: 8000 };
const collection = (id: string) => ({ id, name: id, llm_policy: "local_only", document_count: 1, default_index_id: null });
const document = (id: string) => ({ id: `doc-${id}`, uri: `${id}.md`, char_len: 10, revision: 1 });

function answer(path: string): unknown {
  if (path === "/v1/collections") return [collection("one"), collection("two")];
  const documents = path.match(/^\/v1\/collections\/(\w+)\/documents$/);
  if (documents) return [document(documents[1]!)];
  const detail = path.match(/^\/v1\/documents\/doc-(\w+)$/);
  if (detail) return { document: document(detail[1]!), text: `text of ${detail[1]}`, chunks: [] };
  return [];
}

describe("CorpusScreen", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("forgets the open document when the collection changes", async () => {
    vi.stubGlobal("fetch", vi.fn(async (path: string) => new Response(JSON.stringify(answer(path)))));
    useApp.setState({ collection: "one" });
    render(
      <QueryClientProvider client={new QueryClient()}>
        <CorpusScreen />
      </QueryClientProvider>,
    );
    fireEvent.click(await screen.findByRole("button", { name: /one\.md/ }, slow));
    await screen.findByText("text of one", {}, slow);
    act(() => useApp.getState().setCollection("two"));
    await screen.findByRole("button", { name: /two\.md/ }, slow);
    expect(screen.queryByText("text of one")).toBeNull();
    expect(screen.getByText("Pick a document")).toBeInTheDocument();
  });

  it("forgets what one collection refused when the collection changes", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async (path: string, init?: RequestInit) =>
        init?.method === "POST"
          ? new Response(JSON.stringify({ title: "that folder is empty" }), { status: 400 })
          : new Response(JSON.stringify(answer(path))),
      ),
    );
    useApp.setState({ collection: "one" });
    render(
      <QueryClientProvider client={new QueryClient()}>
        <CorpusScreen />
      </QueryClientProvider>,
    );
    fireEvent.mouseDown(await screen.findByRole("tab", { name: "Add files" }, slow), { button: 0 });
    fireEvent.change(screen.getByPlaceholderText(/rust-book/), { target: { value: "empty" } });
    fireEvent.click(screen.getByRole("button", { name: /^Add$/ }));
    await screen.findByText(/that folder is empty/, {}, slow);
    act(() => useApp.getState().setCollection("two"));
    await waitFor(() => expect(screen.queryByText(/that folder is empty/)).toBeNull(), slow);
  });

  it("shows an interrupted job and index as such and says what to do", async () => {
    const job = { id: "j", kind: "ingest", status: "interrupted", progress: 0.4, message: "interrupted: x", updated_at: 0 };
    const index = { id: "i", pipeline: "p", chunker: "c", embedder: "e", dim: 4, backend: "flat", chunk_count: 1, status: "interrupted" };
    vi.stubGlobal(
      "fetch",
      vi.fn(async (path: string) => {
        if (path.startsWith("/v1/jobs")) return new Response(JSON.stringify([job]));
        if (path === "/v1/collections/one/indexes") return new Response(JSON.stringify([index]));
        return new Response(JSON.stringify(answer(path)));
      }),
    );
    useApp.setState({ collection: "one", developerTools: true });
    render(
      <QueryClientProvider client={new QueryClient()}>
        <CorpusScreen />
      </QueryClientProvider>,
    );
    fireEvent.mouseDown(await screen.findByRole("tab", { name: "Add files" }, slow), { button: 0 });
    expect((await screen.findByText("interrupted", {}, slow)).className).toContain("unsupported");
    fireEvent.mouseDown(screen.getByRole("tab", { name: "Index variants" }), { button: 0 });
    expect(await screen.findByTitle(/ingest the source again/, {}, slow)).toHaveTextContent("interrupted");
  });
});
