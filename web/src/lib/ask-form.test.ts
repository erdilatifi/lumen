import { describe, expect, it } from "vitest";
import { submitsQuestion, listedChoice } from "./ask-form";

describe("listedChoice", () => {
  it("drops an index chosen in another collection", () => {
    expect(listedChoice("a", [{ id: "a" }, { id: "b" }])).toBe("a");
    expect(listedChoice("a", [{ id: "c" }])).toBe("");
    expect(listedChoice("a", undefined)).toBe("");
  });
});

describe("submitsQuestion", () => {
  const key = (over: object) => ({ key: "Enter", shiftKey: false, nativeEvent: { isComposing: false }, ...over });

  it("submits on a plain Enter only", () => {
    expect(submitsQuestion(key({}))).toBe(true);
    expect(submitsQuestion(key({ shiftKey: true }))).toBe(false);
    expect(submitsQuestion(key({ key: "a" }))).toBe(false);
  });

  it("leaves the Enter that confirms an input method composition alone", () => {
    expect(submitsQuestion(key({ nativeEvent: { isComposing: true } }))).toBe(false);
  });
});
