import { describe, expect, it } from "vitest";
import { ApiError } from "@/api/backend";
import type { ChatEvent, ChatMessage } from "./chat";
import { begin, follow, leave, LOST, problemOf, withRun, type Run } from "./chat-runs";

const done = (over: object = {}) =>
  ({ type: "done", trace_id: "t", answer: "raw", verified_answer: null, abstained: false, confidence: 1, coverage: null, generator: "m", timings: {}, status: "verified", ...over }) as unknown as ChatEvent;
const start: ChatEvent = { type: "started", question_id: "q", message_id: "a" };
const play = (...events: ChatEvent[]) => events.reduce(follow, begin({ query: "why?", mode: "auto", parentId: "p", stored: 0 }, 1));
const stored = (run: Run): ChatMessage[] => [run.question, { ...run.answer, status: "stopped" }];

describe("a run of one answer", () => {
  it("takes the ids of the stored messages", () => {
    const run = play(start);
    expect([run.question.id, run.question.parent_id, run.answer.id, run.answer.parent_id]).toEqual(["q", "p", "a", "q"]);
  });

  it("shows the labelled sections and not the raw text of the model", () => {
    const sections = [{ label: "checked" as const, text: "sure" }, { label: "unchecked" as const, text: "maybe" }];
    const run = play(start, { type: "retrieval" } as ChatEvent, { type: "token", text: "draft" }, { type: "sections", basis: "mixed", sections }, done());
    expect(run.answer).toMatchObject({ status: "done", answer_kind: "model", trace_ids: ["t"], parts: sections.map((s) => ({ type: "section", ...s })) });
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
