const UNSEEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Zs}\p{Default_Ignorable_Code_Point}\u2800]/gu;

export type Piece = { text: string; hidden: boolean };

const named = (char: string) => `U+${char.codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")}`;

export type LineEndings = "Windows (CRLF)" | "Unix (LF)" | "mixed";

export function lineEndings(text: string): LineEndings | null {
  const windows = text.includes("\r\n");
  const unix = /(^|[^\r])\n/.test(text);
  if (windows && unix) return "mixed";
  if (windows) return "Windows (CRLF)";
  return unix ? "Unix (LF)" : null;
}

export function visible(text: string): Piece[] {
  const pieces: Piece[] = [];
  let shown = 0;
  const windows = lineEndings(text) === "Windows (CRLF)";
  for (const found of text.matchAll(UNSEEN)) {
    const char = found[0];
    if (char === " " || char === "\n" || char === "\t") continue;
    if (windows && char === "\r" && text[found.index + 1] === "\n") continue;
    if (found.index > shown) pieces.push({ text: text.slice(shown, found.index), hidden: false });
    pieces.push({ text: named(char), hidden: true });
    shown = found.index + char.length;
  }
  if (shown < text.length) pieces.push({ text: text.slice(shown), hidden: false });
  return pieces;
}
