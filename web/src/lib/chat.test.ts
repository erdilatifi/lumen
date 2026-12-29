import { describe, expect, it } from "vitest";
import { answerText, blocks, NOT_CHECKED, NOT_FOUND, pieces, titleFrom, visiblePath, withoutTags, type ChatMessage } from "./chat";

const message = (id: string, parent_id: string | null, over: Partial<ChatMessage> = {}): ChatMessage => ({
  id, parent_id, role: "user", status: "done", answer_kind: null, parts: [{ type: "text", text: id }], trace_ids: [], created_at: 1, ...over,
});
const ids = (messages: ChatMessage[], chosen?: Record<string, string>) => visiblePath(messages, chosen).map((s) => s.message.id);

describe("the visible path", () => {
  const all = [message("q1", null), message("a1", "q1"), message("a2", "q1"), message("q2", "a1"), message("a3", "q2")];

  it("ends at the newest message, also on an older version", () => {
    expect(ids(all)).toEqual(["q1", "a1", "q2", "a3"]);
    expect(ids([...all, message("edited", null)])).toEqual(["edited"]);
  });

  it("follows the version that was chosen", () => {
    expect(ids(all, { q1: "a2" })).toEqual(["q1", "a2"]);
    expect(visiblePath(all, { q1: "a2" })[1]!.versions).toEqual(["a1", "a2"]);
  });

  it("shows a message whose parent is gone and survives a circle", () => {
    expect(ids([message("late", "lost")])).toEqual(["late"]);
    expect(ids([message("x", "y"), message("y", "x")])).toEqual([]);
  });
});

describe("the text of a message", () => {
  it("leaves out parts it does not know", () => {
    const parts = [{ type: "text", text: "seen" }, { type: "output", text: "unknown" }];
    expect(blocks(message("a", null, { parts }))).toEqual([{ text: "seen", unchecked: false }]);
  });

  it("copies an answer without source marks and says what was not checked", () => {
    const parts = [{ type: "section", label: "checked", text: "Warm soil [S1]." }, { type: "section", label: "unchecked", text: "Also sun." }];
    expect(answerText(message("a", "q", { answer_kind: "model", parts }))).toBe(`Warm soil.\n\n${NOT_CHECKED}:\nAlso sun.`);
    expect(answerText(message("a", "q", { answer_kind: "not_found" }))).toBe(NOT_FOUND);
    expect(withoutTags("a [S1][S12] b")).toBe("a b");
  });

  it("splits code from prose, also while the code is still being written", () => {
    expect(pieces("Run\n```sh\nls\n```\nthen")).toEqual([{ prose: "Run" }, { code: "ls", language: "sh" }, { prose: "then" }]);
    expect(pieces("```\nhalf")).toEqual([{ code: "half", language: "" }]);
  });
});

it("makes a title of the first words of a question", () => {
  expect(titleFrom("  What do\nbeans need? ")).toBe("What do beans need?");
  const long = titleFrom("tomato ".repeat(40));
  expect(long).toMatch(/ tomato…$/);
  expect(Array.from(long).length).toBeLessThanOrEqual(61);
});
