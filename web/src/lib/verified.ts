import type { ClaimCheck } from "@/api/types";

export function verifiedText(answer: string, claims: ClaimCheck[]): string {
  const chars = Array.from(answer);
  const kept = claims.filter((c) => c.verdict === "supported").sort((a, b) => a.start - b.start);
  let out = "";
  let previousEnd: number | null = null;
  for (const c of kept) {
    if (previousEnd !== null) {
      const gap = chars.slice(previousEnd, c.start).join("");
      out += gap.includes("\n\n") ? "\n\n" : gap.includes("\n") ? "\n" : " ";
    }
    out += chars.slice(c.start, c.end).join("").trim();
    previousEnd = c.end;
  }
  return out;
}

export function withheldCount(claims: ClaimCheck[]): number {
  return claims.filter((c) => c.verdict !== "supported").length;
}
