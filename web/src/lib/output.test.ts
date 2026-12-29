import { describe, expect, it } from "vitest";
import { blocksOf, changeRequest, checklist, QUESTION_LIMIT, ticked, titleFrom } from "./output";

describe("a saved result", () => {
  it("reads headings, lists, tables and code, and keeps an escaped bar inside its cell", () => {
    expect(blocksOf("# Plan\n\n- one\n- two\n\n| a | b |\n|---|---|\n| x \\| y | 2 |\n\n```sh\nls\n```")).toEqual([
      { is: "heading", level: 1, text: "Plan" },
      { is: "list", ordered: false, items: ["one", "two"] },
      { is: "table", rows: [["a", "b"], ["x | y", "2"]] },
      { is: "code", language: "sh", code: "ls" },
    ]);
  });

  it("ticks one box and leaves every other line as it was", () => {
    const text = "Pack:\n- [ ] tent\n- [x] map";
    expect(ticked(text, 1, true)).toBe("Pack:\n- [x] tent\n- [x] map");
    expect(ticked(text, 2, false)).toBe("Pack:\n- [ ] tent\n- [ ] map");
    expect(checklist(text).filter((l) => l.item)).toHaveLength(2);
  });

  it("asks for a change only when the whole text fits in one question", () => {
    expect(changeRequest("Shorter", "Plan", "Go north.")).toContain("```\nGo north.\n```");
    expect(changeRequest("Shorter", "Plan", "a".repeat(QUESTION_LIMIT))).toBeNull();
  });

  it("names a result after the first line of the answer, without marks", () => {
    expect(titleFrom("\n## Trip plan [S1]\nmore")).toBe("Trip plan");
  });
});
