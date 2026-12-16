import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { EventOf, QueryEvent, Source } from "@/api/types";
import { reduce, type AskState } from "@/lib/use-ask";
import { sendSignal } from "@/lib/source-signal";
import { AnswerPanel, SourceCard } from "./ask";

const mock = vi.hoisted(() => ({ mode: "live" as "live" | "replay", signal: vi.fn(async () => {}) }));

vi.mock("@tanstack/react-router", () => ({ useNavigate: () => vi.fn() }));
vi.mock("@/api/backend-context", () => ({ backend: () => ({ mode: mock.mode, signal: mock.signal, feedback: vi.fn() }) }));

const start: AskState = { status: "retrieving", query: "q", retrieval: null, answer: "", claims: {}, citations: {}, abstain: null, done: null, final: null, error: null, events: [] };
const retrieval = { type: "retrieval", trace_id: "t", hits: [], sources: [], signals: {}, timings: {} } as unknown as QueryEvent;
const text = "The cache is shared. [S1]";
const tokens: QueryEvent = { type: "token", text };
const done = { type: "done", trace_id: "t", answer: text, verified_answer: null, abstained: false, confidence: 0.5, coverage: null, generator: "mock", timings: { total_ms: 1 }, status: "provisional" } as EventOf<"done">;
const run = (events: QueryEvent[]) => events.reduce(reduce, start);
const panel = (state: AskState, activeTag: string | null = null) =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <AnswerPanel state={state} activeTag={activeTag} setActiveTag={() => {}} setFocus={() => {}} onRetry={() => {}} />
    </QueryClientProvider>,
  );

beforeEach(() => {
  mock.mode = "live";
  mock.signal.mockClear();
});
afterEach(cleanup);

describe("source signals", () => {
  it("records opening a cited source of a finished live answer", () => {
    panel(run([retrieval, tokens, done]));
    fireEvent.click(screen.getByRole("button", { name: "Show source S1" }));
    expect(mock.signal).toHaveBeenCalledExactlyOnceWith("t", "open_source", "S1");
  });

  it("does not record closing the open source", () => {
    panel(run([retrieval, tokens, done]), "S1");
    fireEvent.click(screen.getByRole("button", { name: "Show source S1" }));
    expect(mock.signal).not.toHaveBeenCalled();
  });

  it("sends nothing before the answer is done or in replay mode", () => {
    panel(run([retrieval, tokens]));
    fireEvent.click(screen.getByRole("button", { name: "Show source S1" }));
    cleanup();
    mock.mode = "replay";
    panel(run([retrieval, tokens, done]));
    fireEvent.click(screen.getByRole("button", { name: "Show source S1" }));
    sendSignal({ done: { trace_id: "t" } }, "copy_span", "S1");
    expect(mock.signal).not.toHaveBeenCalled();
  });

  it("records copying from a source card", () => {
    const source = { tag: "S2", document_id: "d", revision: 1, chunk_ids: ["c"], start: 0, end: 5, text: "Hello", tokens: 1, score: 0.5 } as Source;
    const state = run([retrieval, tokens, done]);
    render(
      <SourceCard
        source={source}
        evidence={[]}
        active={false}
        focused={false}
        onSelect={() => sendSignal(state, "open_source", "S2")}
        onCopy={() => sendSignal(state, "copy_span", "S2")}
      />,
    );
    fireEvent.copy(screen.getByText("Hello"));
    expect(mock.signal).toHaveBeenCalledExactlyOnceWith("t", "copy_span", "S2");
  });

  it("swallows a failed send", async () => {
    mock.signal.mockRejectedValueOnce(new Error("offline"));
    expect(() => sendSignal({ done: { trace_id: "t" } }, "open_source", "S1")).not.toThrow();
    await Promise.resolve();
  });
});
