import { QueryClient } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "@/api/backend";
import type { QueryEvent } from "@/api/types";
import { answerText, type ChatMessage } from "./chat";
import { begin, follow, leave, LOST, problemOf, startRun, stopRun, useRuns, withRun, type Ask, type Run } from "./chat-runs";

const ask = vi.fn();
vi.mock("@/api/backend-context", () => ({ backend: () => ({ mode: "live", ask }) }));

const done = (over: object = {}) =>
  ({ type: "done", trace_id: "t", answer: "raw", verified_answer: null, abstained: false, confidence: 1, coverage: null, generator: "m", timings: {}, status: "verified", ...over }) as unknown as QueryEvent;
const start: QueryEvent = { type: "started", mode: "auto", question_id: "q", message_id: "a" };
const play = (...events: QueryEvent[]) => events.reduce(follow, begin({ query: "why?", mode: "auto", parentId: "p", stored: 0 }, 1));
const stored = (run: Run): ChatMessage[] => [run.question, { ...run.answer, status: "stopped" }];

describe("a run of one answer", () => {
  it("takes the ids of the stored messages", () => {
    const run = play(start);
    expect([run.question.id, run.question.parent_id, run.answer.id, run.answer.parent_id]).toEqual(["q", "p", "a", "q"]);
  });

  it("shows the labelled sections and not the raw text of the model", () => {
    const sections = [{ label: "checked" as const, text: "sure" }, { label: "unchecked" as const, text: "maybe" }];
    const run = play(start, { type: "retrieval" } as QueryEvent, { type: "token", text: "draft" }, { type: "sections", basis: "mixed", sections }, done());
    expect(run.answer).toMatchObject({ status: "done", answer_kind: "model", trace_ids: ["t"], parts: sections.map((s) => ({ type: "section", ...s })) });
  });

  it("names the files that were not searched and does not say that nothing was found", () => {
    const refused: QueryEvent = { type: "abstain", reason: "no_evidence", confidence: 0, message: "raw" };
    const run = play(start, refused, { type: "sections", basis: "incomplete", sections: [], unsearched: ["Old files"] }, done({ status: "abstained", abstained: true }));
    expect(run.answer).toMatchObject({ status: "done", answer_kind: null, parts: [{ type: "unsearched", collections: ["Old files"] }] });
    expect(answerText(run.answer)).toBe("Lumen found no answer, but it could not search Old files. The answer may be there.");
    const partly = play(start, { type: "sections", basis: "checked", sections: [{ label: "checked", text: "Warm soil." }], unsearched: ["Old files"] }, done());
    expect(answerText(partly.answer)).toBe("Warm soil.\n\nLumen could not search Old files. There may be more about this in there.");
  });

  it("names both files that disagree with their dates and says what only others wrote", () => {
    const provenance = {
      origins: [{ document_id: "d", name: "contract.md", date: { kind: "dated" as const, at: 0 }, owner: "mine" as const }],
      disagreements: [{
        first: { document_id: "d", name: "contract.md", date: { kind: "dated" as const, at: 0 }, text: "The deposit is 500 euros." },
        second: { document_id: "e", name: "mail.md", date: { kind: "changed" as const, at: 86_400_000 }, text: "The deposit is 700 euros." },
      }],
      only_from_others: ["The deposit is 700 euros."],
    };
    const run = play(start, { type: "sections", basis: "checked", sections: [{ label: "checked", text: "It is 500 euros." }], provenance }, done());
    expect(answerText(run.answer)).toBe(
      'It is 500 euros.\n\nTwo files disagree.\n- contract.md (dated 1970-01-01): "The deposit is 500 euros."\n- mail.md (changed 1970-01-02): "The deposit is 700 euros."\n\nThis rests only on files from others:\n- The deposit is 700 euros.',
    );
  });

  it("puts no model label on a reply that was not searched or written by a model", () => {
    const run = play(start, { type: "token", text: "Remembered." }, done({ trace_id: "", status: "provisional" }));
    expect(run.answer).toMatchObject({ status: "done", answer_kind: null, trace_ids: [], parts: [{ type: "text", text: "Remembered." }] });
  });

  it("never calls an answer checked that was not verified", () => {
    expect(play(start, { type: "token", text: "x" }, done({ status: "provisional" })).answer.answer_kind).toBe("model");
  });

  it("keeps what was written when it is stopped, lost or refused", () => {
    const run = play(start, { type: "token", text: "half" });
    expect(leave(run, { status: "stopped" })).toMatchObject({ active: false, answer: { status: "stopped", parts: [{ text: "half" }] } });
    expect(play(start, { type: "token", text: "half" }, done({ status: "failed" })).answer).toMatchObject({ status: "failed", parts: [{ text: "half" }] });
    expect(leave(play(start, done()), { status: "failed" }).answer.status).toBe("done");
    expect(problemOf(new TypeError("network"))).toBe(LOST);
    expect(problemOf(new ApiError(503, { type: "/problems/no-model-connected", title: "x" }))).toContain("No AI model is set up yet");
  });
});

describe("a run beside the stored messages", () => {
  it("shows the live answer once, and the stored one when it is over", () => {
    const run = play(start, { type: "token", text: "live" });
    expect(withRun([], run).map((m) => m.id)).toEqual(["q", "a"]);
    expect(withRun(stored(run), run)[1]).toBe(run.answer);
    const over = leave(run, { status: "failed" });
    expect(withRun(stored(run), over)[1]!.status).toBe("stopped");
  });

  it("drops a question the server never stored once newer messages arrive", () => {
    const refused = leave(play(), { status: "failed", problem: "no" });
    expect(withRun([], refused)).toHaveLength(2);
    expect(withRun(stored(play(start)), refused).map((m) => m.id)).toEqual(["q", "a"]);
  });
});

describe("asking", () => {
  const client = new QueryClient();
  const asked: Ask = { query: "Beans?", mode: "auto", parentId: "before", stored: 2 };
  const token = (text: string): QueryEvent => ({ type: "token", text });
  const answer = () => useRuns.getState().runs.c!;
  beforeEach(() => {
    useRuns.setState({ runs: {} });
    ask.mockReset();
  });

  it("sends the conversation, the place in it and the way to answer", async () => {
    ask.mockImplementation(async function* () { yield start; yield token("Hi"); yield done(); });
    await startRun(client, "c", asked);
    expect(ask).toHaveBeenCalledWith({ collection: "", query: "Beans?", conversation_id: "c", mode: "auto", parent_id: "before" }, expect.any(AbortSignal));
    expect(answer()).toMatchObject({ active: false, answer: { status: "done" } });
  });

  it("asks for memory only when told to and keeps what the answer used", async () => {
    const used: QueryEvent = { type: "memory", facts: ["f1", "f2"] };
    const sections: QueryEvent = { type: "sections", basis: "model", sections: [{ label: "unchecked", text: "Beans." }] };
    ask.mockImplementation(async function* () { yield start; yield used; yield token("Bea"); yield token("ns"); yield sections; yield done(); });
    await startRun(client, "c", { ...asked, memory: true });
    expect(ask).toHaveBeenCalledWith(expect.objectContaining({ memory: true }), expect.any(AbortSignal));
    expect(answer().answer.parts).toContainEqual({ type: "memory", facts: ["f1", "f2"] });
    expect(answerText(answer().answer)).toBe("Beans.");
  });

  it("stops on request and asks nothing twice at once", async () => {
    ask.mockImplementation(async function* (_: unknown, signal: AbortSignal) {
      yield start;
      yield token("Warm");
      await new Promise((_, reject) => signal.addEventListener("abort", () => reject(new DOMException("", "AbortError"))));
    });
    const running = startRun(client, "c", asked);
    await vi.waitFor(() => expect(answer().answer.parts).toHaveLength(1));
    await startRun(client, "c", asked);
    expect(ask).toHaveBeenCalledTimes(1);
    stopRun("c");
    await running;
    expect(answer().answer).toMatchObject({ status: "stopped", parts: [{ text: "Warm" }] });
  });

  it("says plainly that the connection was lost", async () => {
    ask.mockImplementation(async function* () { yield start; yield token("Warm"); });
    await startRun(client, "c", asked);
    expect(answer().answer).toMatchObject({ status: "failed", problem: LOST });
  });
});
