const urlPattern = /https?:\/\/[^\s<>()[\]"'`]*[^\s<>()[\]"'`.,;:!?]/g;

export type Piece = { text: string; url?: string; live?: boolean };

export function liveUrls(spans: string[]): Set<string> {
  return new Set(spans.flatMap((t) => Array.from(t.matchAll(urlPattern), (m) => m[0])));
}

export function linkPieces(text: string, live: Set<string>): Piece[] {
  const out: Piece[] = [];
  let last = 0;
  for (const m of text.matchAll(urlPattern)) {
    if (m.index > last) out.push({ text: text.slice(last, m.index) });
    out.push({ text: m[0], url: m[0], live: live.has(m[0]) });
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push({ text: text.slice(last) });
  return out;
}
