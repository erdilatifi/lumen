import { describe, expect, it } from "vitest";
import { visible } from "./visible";

describe("visible", () => {
  it("names every character a person cannot see", () => {
    const shown = visible("pay\u202E gpj.exe\u200B\u00A0now\u2028\r\u{E0041}");
    expect(shown.filter((p) => p.hidden).map((p) => p.text)).toEqual(["U+202E", "U+200B", "U+00A0", "U+2028", "U+000D", "U+E0041"]);
    expect(shown.filter((p) => !p.hidden).map((p) => p.text)).toEqual(["pay", " gpj.exe", "now"]);
  });

  it("leaves ordinary text whole", () => {
    expect(visible("a\tb c\nÎ”Î¿ÎºÎ¹Î¼Î® ðŸ™‚")).toEqual([{ text: "a\tb c\nÎ”Î¿ÎºÎ¹Î¼Î® ðŸ™‚", hidden: false }]);
    expect(visible("")).toEqual([]);
  });

  it("treats a Windows line end as a line end and marks a lone return", () => {
    expect(visible("a\r\nb")).toEqual([{ text: "a\r\nb", hidden: false }]);
    expect(visible("a\rb\r\n").filter((piece) => piece.hidden)).toEqual([{ text: "U+000D", hidden: true }]);
    expect(visible("a\r\nb\n").filter((piece) => piece.hidden)).toHaveLength(1);
  });
});
