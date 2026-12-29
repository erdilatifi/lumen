import { describe, expect, it } from "vitest";
import { inline, textBlocks , ticked } from "./markdown";
import { nearChanges } from "./near-changes";
import { pageAddresses } from "./project-files";

describe("textBlocks", () => {
  it("reads headings, lists, checklists and tables", () => {
    expect(textBlocks("# One\nline a\nline b\n\n- [ ] do\n- [x] done\n\n1. first\n2. second\n\n| A | B |\n| --- | :-: |\n| x \\| y | - |")).toEqual([
      { type: "heading", level: 1, text: "One" },
      { type: "paragraph", text: "line a\nline b" },
      { type: "list", ordered: false, items: [{ text: "do", done: false }, { text: "done", done: true }] },
      { type: "list", ordered: true, items: [{ text: "first" }, { text: "second" }] },
      { type: "table", rows: [["A", "B"], ["x | y", "-"]] },
    ]);
  });

  it("keeps every word of text it does not know", () => {
    expect(textBlocks("#nospace\n***\n<b>x</b>")).toEqual([{ type: "paragraph", text: "#nospace\n***\n<b>x</b>" }]);
  });
});

it("marks strong words and code only when they are closed", () => {
  expect(inline("a **b** `c` **d")).toEqual([{ text: "a " }, { text: "b", style: "strong" }, { text: " " }, { text: "c", style: "code" }, { text: " **d" }]);
});

it("hides lines far from a change and counts them", () => {
  const same = (text: string) => ({ change: "same" as const, text });
  const added = { change: "added" as const, text: "new" };
  expect(nearChanges([same("1"), same("2"), same("3"), same("4"), added])).toEqual([{ hidden: 2 }, same("3"), same("4"), added]);
});

it("takes each web address once and names what is not one", () => {
  expect(pageAddresses("https://a.org/x#top https://a.org/x\nfile:///etc/passwd")).toEqual({ pages: ["https://a.org/x"], wrong: ["file:///etc/passwd"] });
});

describe("ticking a box", () => {
  it("changes that line only and leaves boxes inside code alone", () => {
    const text = "- [ ] tent\n```\n- [ ] not a box\n```\n1. [ ] map";
    expect(ticked(text, 1, true)).toBe("- [ ] tent\n```\n- [ ] not a box\n```\n1. [x] map");
  });
});
