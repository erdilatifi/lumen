import type { ClaimCheck, RepairRecord } from "@/api/types";

export function repairedOnly(repairs: RepairRecord[] | undefined): RepairRecord[] {
  return (repairs ?? []).filter((r) => r.outcome === "repaired" && !!r.text);
}

export function verifiedText(answer: string, claims: ClaimCheck[], repairs?: RepairRecord[]): string {
  const chars = Array.from(answer);
  const repaired = new Map(repairedOnly(repairs).map((r) => [r.sentence_index, r.text as string]));
  const kept = claims
    .filter((c) => c.verdict === "supported" || repaired.has(c.sentence_index))
    .sort((a, b) => a.start - b.start);
  let out = "";
  let previousEnd: number | null = null;
  for (const c of kept) {
    if (previousEnd !== null) {
      const gap = chars.slice(previousEnd, c.start).join("");
      out += gap.includes("\n\n") ? "\n\n" : gap.includes("\n") ? "\n" : " ";
    }
    out += c.verdict === "supported" ? chars.slice(c.start, c.end).join("").trim() : repaired.get(c.sentence_index)!;
    previousEnd = c.end;
  }
  return out;
}

export function withheldCount(claims: ClaimCheck[], repairs?: RepairRecord[]): number {
  const repaired = new Set(repairedOnly(repairs).map((r) => r.sentence_index));
  return claims.filter((c) => c.verdict !== "supported" && !repaired.has(c.sentence_index)).length;
}

export type Piece = { text: string; repair: RepairRecord | null };

export function correctedPieces(text: string, repairs: RepairRecord[] | undefined): Piece[] {
  const found = repairedOnly(repairs)
    .map((r) => ({ r, at: text.indexOf(r.text as string) }))
    .filter((f) => f.at >= 0)
    .sort((a, b) => a.at - b.at);
  const out: Piece[] = [];
  let cursor = 0;
  for (const { r, at } of found) {
    if (at < cursor) continue;
    if (at > cursor) out.push({ text: text.slice(cursor, at), repair: null });
    out.push({ text: r.text as string, repair: r });
    cursor = at + (r.text as string).length;
  }
  if (cursor < text.length) out.push({ text: text.slice(cursor), repair: null });
  return out;
}
