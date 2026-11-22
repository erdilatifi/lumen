import { describe, expect, it } from "vitest";
import type { EventOf, QueryEvent } from "@/api/types";
import { DEFAULT_ABSTAIN, PROVISIONAL_PREFIX, display, finalAnswer } from "./final-answer";

function done(over: Partial<EventOf<"done">>): EventOf<"done"> {
  return {
    type: "done",
    trace_id: "t",
    answer: "draft. extra.",
    verified_answer: null,
    abstained: false,
    confidence: 0.5,
    coverage: null,
    generator: "mock",
    timings: {} as EventOf<"done">["timings"],
    ...over,
  };
}

describe("finalAnswer", () => {
  it("shows only the checked text of a verified answer", () => {
    const answer = finalAnswer([done({ status: "verified", verified_answer: "draft." })]);
    expect(answer).toEqual({ ok: true, status: "verified", text: "draft." });
    expect(display(answer)).toBe("draft.");
  });

  it("never falls back to the draft when a verified answer kept nothing", () => {
    expect(finalAnswer([done({ status: "verified" })])).toEqual({ ok: true, status: "verified", text: "" });
  });

  it("prefixes a provisional answer", () => {
    const answer = finalAnswer([done({ status: "provisional" })]);
    expect(display(answer)).toBe(`${PROVISIONAL_PREFIX}\n\ndraft. extra.`);
  });

  it("treats a done without status as provisional, or abstained when it says so", () => {
    expect(finalAnswer([done({})])).toMatchObject({ status: "provisional" });
    expect(finalAnswer([done({ abstained: true })])).toEqual({ ok: true, status: "abstained", text: DEFAULT_ABSTAIN });
  });

  it("shows the abstain notice, not the draft", () => {
    const abstain: QueryEvent = { type: "abstain", reason: "unsupported_answer", confidence: 0.1, message: "Too weak." };
    expect(finalAnswer([abstain, done({ status: "abstained", abstained: true })])).toEqual({
      ok: true,
      status: "abstained",
      text: "Too weak.",
    });
  });

  it("fails on an error event even when a done follows", () => {
    const error: QueryEvent = { type: "error", message: "boom" };
    expect(finalAnswer([error, done({ status: "verified", verified_answer: "x" })])).toEqual({
      ok: false,
      reason: "failed",
      message: "generation failed: boom",
    });
  });

  it("fails on a failed done", () => {
    expect(finalAnswer([done({ status: "failed", error: "cut" })])).toMatchObject({ ok: false, reason: "failed" });
  });

  it("is incomplete without a done", () => {
    expect(finalAnswer([])).toMatchObject({ ok: false, reason: "incomplete" });
  });
});
