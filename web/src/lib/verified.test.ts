import { describe, expect, it } from "vitest";
import type { ClaimCheck, Verdict } from "@/api/types";
import { verifiedText, withheldCount } from "./verified";

function claim(sentence_index: number, start: number, end: number, verdict: Verdict): ClaimCheck {
  return { sentence_index, start, end, verdict, text: "", cited: [], evidence: [], nli_score: 0, unmatched: [] } as unknown as ClaimCheck;
}

describe("verifiedText", () => {
  const answer = "Alpha is true. Beta is wrong.\n\nGamma holds.";
  const claims = [claim(0, 0, 14, "supported"), claim(1, 15, 29, "unsupported"), claim(2, 31, 43, "supported")];

  it("keeps only supported sentences and their paragraph breaks", () => {
    expect(verifiedText(answer, claims)).toBe("Alpha is true.\n\nGamma holds.");
  });

  it("counts the withheld sentences", () => {
    expect(withheldCount(claims)).toBe(1);
  });
});
