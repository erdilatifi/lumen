import { describe, expect, it } from "vitest";
import type { EventOf, QueryEvent } from "@/api/types";
import { finish, reduce, type AskState } from "./use-ask";

const start: AskState = { status: "retrieving", query: "q", retrieval: null, answer: "", claims: {}, citations: {}, abstain: null, done: null, final: null, error: null, events: [] };
const retrieval = { type: "retrieval", trace_id: "t", hits: [], sources: [] } as unknown as QueryEvent;
const done = (over: Partial<EventOf<"done">>) =>
  ({ type: "done", trace_id: "t", answer: "Draft. Extra.", verified_answer: null, abstained: false, confidence: 0.5, coverage: null, generator: "mock", timings: {}, ...over }) as EventOf<"done">;
const run = (events: QueryEvent[]) => events.reduce(reduce, start);

describe("reduce", () => {
  it("settles a verified answer on its checked text and keeps the draft", () => {
    const s = run([retrieval, { type: "token", text: "Draft. Extra." }, done({ status: "verified", verified_answer: "Draft." })]);
    expect(s.status).toBe("done");
    expect(s.final).toEqual({ ok: true, status: "verified", text: "Draft." });
    expect(s.answer).toBe("Draft. Extra.");
  });

  it("passes the events of a conversation through without ending the answer", () => {
    const s = run([
      { type: "started", mode: "auto", conversation_id: "c" },
      retrieval,
      { type: "context", messages: 2, withheld: 0 },
      { type: "sections", basis: "model", sections: [{ label: "unchecked", title: "From the model, not checked", text: "Hi." }] },
      done({ status: "provisional", answer: "Hi." }),
    ]);
    expect(s.status).toBe("done");
    expect(s.events.map((e) => e.type)).toEqual(["started", "retrieval", "context", "sections", "done"]);
  });

  it("treats an error as terminal", () => {
    const s = run([retrieval, { type: "error", message: "boom" }, done({ status: "verified", verified_answer: "x" })]);
    expect(s.status).toBe("error");
    expect(s.error).toBe("boom");
    expect(s.done).toBeNull();
  });

  it("turns a failed done into an error", () => {
    const s = run([retrieval, done({ status: "failed", error: "cut" })]);
    expect(s.status).toBe("error");
    expect(s.error).toBe("generation failed: cut");
  });

  it("marks a stream that ends without done as incomplete", () => {
    expect(finish(run([retrieval, { type: "token", text: "Dra" }])).status).toBe("incomplete");
    expect(finish(start).status).toBe("incomplete");
    const settled = run([retrieval, done({ status: "provisional" })]);
    expect(finish(settled)).toBe(settled);
  });
});
