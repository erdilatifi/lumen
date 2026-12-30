import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync("src/styles.css", "utf8");

const themes = [...css.matchAll(/\{[^{}]*--bg: #[^{}]*\}/g)].map(([block]) =>
  Object.fromEntries([...block.matchAll(/--([a-z-]+): (#[0-9a-f]{6});/g)].map(([, name, hex]) => [name, hex])),
);

const light = (hex: string) =>
  [1, 3, 5]
    .map((at) => parseInt(hex.slice(at, at + 2), 16) / 255)
    .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
    .reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i]!, 0);

const ratio = (a: string, b: string) => (Math.max(light(a), light(b)) + 0.05) / (Math.min(light(a), light(b)) + 0.05);

describe("contrast in both themes", () => {
  it("finds the two themes", () => {
    expect(themes).toHaveLength(2);
  });

  it.each(["fg", "muted", "faint"])("keeps %s text readable on every ground", (name) => {
    for (const theme of themes)
      for (const ground of ["bg", "surface", "raised"]) expect(ratio(theme[name]!, theme[ground]!)).toBeGreaterThanOrEqual(4.5);
  });

  it("keeps the edge of a form field visible on every ground", () => {
    for (const theme of themes)
      for (const ground of ["bg", "surface", "raised"]) expect(ratio(theme.control!, theme[ground]!)).toBeGreaterThanOrEqual(3);
  });

  it.each(["supported", "partial", "unsupported", "dense", "keyword"])("keeps %s status text readable on every ground", (name) => {
    for (const theme of themes)
      for (const ground of ["bg", "surface", "raised"]) expect(ratio(theme[name]!, theme[ground]!)).toBeGreaterThanOrEqual(4.5);
  });

  it.each(["src/screens/ask.tsx", "src/components/conversation/composer.tsx"])("draws the question box in %s with the form edge", (file) => {
    const form = /<form\b[\s\S]*?className=[^\n]*/.exec(readFileSync(file, "utf8"))?.[0];
    expect(form).toContain("border-control");
  });
});
