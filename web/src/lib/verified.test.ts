import { describe, expect, it } from "vitest";
import type { ClaimCheck, RepairRecord, Verdict } from "@/api/types";
import { correctedPieces, verifiedText, withheldCount } from "./verified";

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

describe("repaired sentences", () => {
  const answer = "Alpha is true. Beta is wrong.\n\nGamma holds.";
  const claims = [claim(0, 0, 14, "supported"), claim(1, 15, 29, "unsupported"), claim(2, 31, 43, "supported")];
  const repair = { sentence_index: 1, outcome: "repaired", original: "Beta is wrong.", text: "Beta is right [S1]." } as unknown as RepairRecord;
  const discarded = { sentence_index: 1, outcome: "discarded", original: "Beta is wrong.", text: null } as unknown as RepairRecord;

  it("puts a repaired sentence back in its place", () => {
    expect(verifiedText(answer, claims, [repair])).toBe("Alpha is true. Beta is right [S1].\n\nGamma holds.");
  });

  it("does not count a repaired sentence as withheld, and still counts a discarded one", () => {
    expect(withheldCount(claims, [repair])).toBe(0);
    expect(withheldCount(claims, [discarded])).toBe(1);
    expect(verifiedText(answer, claims, [discarded])).toBe("Alpha is true.\n\nGamma holds.");
  });

  it("splits a released text around the corrected sentence", () => {
    const text = verifiedText(answer, claims, [repair]);
    expect(correctedPieces(text, [repair]).map((p) => [p.text, !!p.repair])).toEqual([
      ["Alpha is true. ", false],
      ["Beta is right [S1].", true],
      ["\n\nGamma holds.", false],
    ]);
  });
});
