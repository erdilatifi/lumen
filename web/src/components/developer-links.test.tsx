import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import recorded from "../../public/replay/traces/01a1d971b76b77a0928391954c4f0f31.json";
import { reduce, type AskState } from "@/lib/use-ask";
import type { QueryEvent } from "@/api/types";
import { AnswerPanel } from "@/screens/ask";
import { useApp } from "@/state/app";
import { CorpusField } from "./corpus-field";
import { TraceDrawer } from "./trace-drawer";

vi.mock("@tanstack/react-router", () => ({ useNavigate: () => vi.fn() }));

const start: AskState = { status: "retrieving", query: "q", retrieval: null, answer: "", claims: {}, citations: {}, abstain: null, done: null, final: null, error: null, events: [] };
const answered = [
  { type: "retrieval", trace_id: "t", hits: [], sources: [], signals: {}, timings: {} },
  { type: "done", trace_id: "t", answer: "a", verified_answer: null, abstained: false, confidence: 0.5, coverage: null, generator: "mock", timings: { total_ms: 1 } },
].reduce((state, event) => reduce(state, event as unknown as QueryEvent), start);

const show = (ui: ReactNode) =>
  render(<QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{ui}</QueryClientProvider>);

const links = [
  {
    place: "under an answer",
    name: "Observatory",
    ui: () => <AnswerPanel state={answered} activeTag={null} setActiveTag={() => {}} setFocus={() => {}} onRetry={() => {}} />,
  },
  { place: "in the trace panel", name: "Replay in Observatory", ui: () => <TraceDrawer /> },
  {
    place: "on the corpus field",
    name: "observatory",
    ui: () => <CorpusField indexId="index" state={start} activeTag={null} onPickTag={() => {}} />,
  },
];

describe("links to the Observatory", () => {
  beforeEach(() => {
    localStorage.clear();
    useApp.setState(useApp.getInitialState(), true);
    useApp.setState({ traceId: recorded.id });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    vi.stubGlobal("fetch", vi.fn(async (path: string) => (path === `/v1/traces/${recorded.id}` ? new Response(JSON.stringify(recorded)) : new Response("null", { status: 404 }))));
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it.each(links)("appears $place only while Developer tools is switched on", { timeout: 20_000 }, async ({ name, ui, place }) => {
    show(ui());
    if (place === "in the trace panel") await screen.findByText(/^Sources (used|in context)$/, {}, { timeout: 8000 });
    expect(screen.queryByRole("button", { name })).toBeNull();
    act(() => useApp.getState().setDeveloperTools(true));
    expect(screen.getByRole("button", { name })).toBeInTheDocument();
  });
});
