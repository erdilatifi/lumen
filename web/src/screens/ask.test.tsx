import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ClaimCheck, EventOf, QueryEvent, SentenceLineage } from "@/api/types";
import { PROVISIONAL_PREFIX } from "@/lib/final-answer";
import { useApp } from "@/state/app";
import { finish, reduce, type AskState } from "@/lib/use-ask";
import { AnswerPanel } from "./ask";

vi.mock("@tanstack/react-router", () => ({
  useNavigate: () => vi.fn(),
  Link: ({ to, hash, children }: { to: string; hash?: string; children: string }) => <a href={hash ? `${to}#${hash}` : to}>{children}</a>,
}));
vi.mock("@/api/backend-context", () => ({ backend: () => ({ mode: "replay" }) }));

const start: AskState = { status: "retrieving", query: "q", retrieval: null, answer: "", claims: {}, citations: {}, abstain: null, done: null, final: null, error: null, events: [] };
const retrieval = { type: "retrieval", trace_id: "t", hits: [], sources: [], signals: {}, timings: {} } as unknown as QueryEvent;
const draft = "Kept sentence. Dropped sentence.";
const tokens: QueryEvent = { type: "token", text: draft };
const check = (sentence_index: number, sentence: string, start: number, verdict: ClaimCheck["verdict"]): QueryEvent =>
  ({ type: "claim_check", sentence_index, sentence, start, end: start + sentence.length, cited: [], verdict, score: 0.5, evidence: [], unmatched: [] }) as unknown as QueryEvent;
const done = (over: Partial<EventOf<"done">>): QueryEvent =>
  ({ type: "done", trace_id: "t", answer: draft, verified_answer: null, abstained: false, confidence: 0.5, coverage: null, generator: "mock", timings: { total_ms: 1 }, ...over }) as QueryEvent;
const run = (events: QueryEvent[]) => events.reduce(reduce, start);
const show = (state: AskState, onRetry = vi.fn()) =>
  render(<AnswerPanel state={state} activeTag={null} setActiveTag={() => {}} setFocus={() => {}} onRetry={onRetry} />);

afterEach(cleanup);

describe("AnswerPanel", () => {
  it("labels the draft while it is being checked", () => {
    show(run([retrieval, tokens]));
    expect(screen.getByTestId("draft")).toHaveTextContent("Draft, checking…");
  });

  it("shows only the verified text and keeps withheld sentences behind an unverified control", () => {
    show(
      run([
        retrieval,
        tokens,
        check(0, "Kept sentence.", 0, "supported"),
        check(1, "Dropped sentence.", 15, "unsupported"),
        done({ status: "verified", verified_answer: "Kept sentence." }),
      ]),
    );
    expect(screen.getByTestId("verified-answer")).toHaveTextContent(/^Kept sentence\.$/);
    expect(screen.queryByText(/Dropped sentence/)).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Show 1 withheld sentence (unverified)" }));
    expect(screen.getByText(/Dropped sentence/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "What the marks mean" }).getAttribute("href")).toBe("/help#marks");
  });

  const checked = run([retrieval, tokens, check(0, "Kept sentence.", 0, "supported"), check(1, "Dropped sentence.", 15, "supported"), done({ status: "verified", verified_answer: draft })]);
  const line = (sentence_index: number, state: SentenceLineage["state"]): SentenceLineage => ({ sentence_index, sentence: "", state, reason: null, since: 1, places: [] });

  it("does not count a sentence as supported once its source changed", () => {
    render(
      <AnswerPanel state={checked} activeTag={null} setActiveTag={() => {}} setFocus={() => {}} onRetry={() => {}} lineage={{ answer_id: "t", in_chat: false, sentences: [line(0, "live"), line(1, "dirty")] }} />,
    );
    expect(screen.getByText("1 supported")).toBeInTheDocument();
    expect(screen.getByText("1 with a changed source")).toBeInTheDocument();
    expect(screen.getByLabelText("to be checked again")).toBeInTheDocument();
  });

  it("does not call a sentence supported when nothing is known about its source", () => {
    render(<AnswerPanel state={checked} activeTag={null} setActiveTag={() => {}} setFocus={() => {}} onRetry={() => {}} lineage={{ answer_id: "t", in_chat: false, sentences: [line(0, "live")] }} />);
    expect(screen.getByText("1 supported")).toBeInTheDocument();
    expect(screen.getByText("1 supported when written")).toBeInTheDocument();
    expect(screen.getByLabelText("supported when written")).toBeInTheDocument();
  });

  it("says so and calls nothing supported when it cannot find out whether the sources changed", () => {
    render(<AnswerPanel state={checked} activeTag={null} setActiveTag={() => {}} setFocus={() => {}} onRetry={() => {}} lineageFailed />);
    expect(screen.getByRole("note")).toHaveTextContent("could not find out");
    expect(screen.getByText("2 supported when written")).toBeInTheDocument();
    expect(screen.queryByText(/^\d supported$/)).toBeNull();
  });

  it("marks a sentence corrected from the source and keeps the original behind a control", () => {
    const repair = { sentence_index: 1, outcome: "repaired", original: "Dropped sentence.", text: "Right sentence [S1]." };
    show(
      run([
        retrieval,
        tokens,
        check(0, "Kept sentence.", 0, "supported"),
        check(1, "Dropped sentence.", 15, "unsupported"),
        done({ status: "verified", verified_answer: "Kept sentence. Right sentence [S1].", repairs: [repair] as never }),
      ]),
    );
    const marked = screen.getByText("Right sentence [S1].", { exact: false }).closest("[data-corrected]");
    expect(marked).not.toBeNull();
    expect(marked).toHaveTextContent("corrected");
    expect(screen.queryByText(/withheld/)).not.toBeInTheDocument();
    expect(document.querySelector("details")).not.toHaveAttribute("open");
    fireEvent.click(screen.getByText("1 sentence was corrected from the source"));
    expect(document.querySelector("details")).toHaveAttribute("open");
    expect(screen.getByText("Dropped sentence.")).toBeInTheDocument();
  });

  it("marks a provisional answer as not checked", () => {
    show(run([retrieval, tokens, done({ status: "provisional" })]));
    expect(screen.getByText("not checked")).toBeInTheDocument();
    expect(PROVISIONAL_PREFIX).toMatch(/^Unverified draft/);
  });

  it("counts a single backed sentence in the singular", () => {
    show(run([retrieval, tokens, check(0, "Kept sentence.", 0, "supported"), done({ status: "verified", verified_answer: "Kept sentence." })]));
    expect(screen.getByText("Backed by sources").nextElementSibling).toHaveTextContent(/^1 of 1 sentence$/);
  });

  it("shows what backs an answer and keeps the raw score for developer tools", () => {
    show(run([retrieval, tokens, check(0, "Kept sentence.", 0, "supported"), check(1, "Dropped sentence.", 15, "unsupported"), done({ status: "verified", verified_answer: "Kept sentence." })]));
    expect(screen.getByText("Backed by sources").nextElementSibling).toHaveTextContent("1 of 2 sentences");
    expect(screen.queryByText("Confidence")).not.toBeInTheDocument();
    expect(screen.getByText(/Other apps that use Lumen get only the checked sentences/)).toBeInTheDocument();
    cleanup();
    useApp.setState({ developerTools: true });
    show(run([retrieval, tokens, done({ status: "verified", verified_answer: draft })]));
    expect(screen.getByText("Confidence")).toBeInTheDocument();
    useApp.setState({ developerTools: false });
  });

  it("says what happened to a failed model and asks the next one only when told to", () => {
    const next = { provider: "c2", name: "mine", model: "m", local: true };
    const failed: QueryEvent = { type: "model_failed", message: "first: The provider did not accept this key.", next };
    const onRetry = vi.fn();
    show(run([retrieval, failed, { type: "error", message: "upstream: first" }]), onRetry);
    expect(screen.getByTestId("failed-model")).toHaveTextContent("first: The provider did not accept this key.");
    expect(screen.queryByText(/upstream/)).not.toBeInTheDocument();
    expect(onRetry).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Ask mine (m, on this computer)" }));
    expect(onRetry).toHaveBeenCalledWith("c2");
  });

  it("offers no model when there is no other one", () => {
    show(run([retrieval, { type: "model_failed", message: "first: gone" }, done({ status: "verified", verified_answer: draft })]));
    expect(screen.getByText("first: gone")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Ask / })).not.toBeInTheDocument();
  });

  it("shows the refusal and hides the draft of an abstained answer", () => {
    const abstain: QueryEvent = { type: "abstain", reason: "unsupported_answer", confidence: 0.1, message: "Too weak." };
    show(run([retrieval, tokens, abstain, done({ status: "abstained", abstained: true })]));
    expect(screen.getByText("Your documents do not support this answer well enough to show it.")).toBeInTheDocument();
    expect(screen.queryByText(/Kept sentence/)).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Show unverified draft" }));
    expect(screen.getByText(/Kept sentence/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Why does this happen?" }).getAttribute("href")).toBe("/help#not-found");
  });

  it("offers a retry when the stream is cut and hides the draft", () => {
    const onRetry = vi.fn();
    show(finish(run([retrieval, tokens])), onRetry);
    expect(screen.getByRole("alert")).toHaveTextContent("Connection lost before checking finished.");
    expect(screen.queryByText(/Kept sentence/)).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(onRetry).toHaveBeenCalled();
  });

  it("shows a failed answer as an error", () => {
    show(run([retrieval, tokens, done({ status: "failed", error: "cut" })]));
    expect(screen.getByRole("alert")).toHaveTextContent("generation failed: cut");
  });
});
