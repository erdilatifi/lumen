import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { CheckedClaim, ClaimCheck } from "@/api/types";
import { AnswerText } from "./answer";

const sentence = "The cache is shared across threads. [S1]";

function claim(status: ClaimCheck["status"]): ClaimCheck {
  return {
    sentence_index: 0,
    sentence,
    start: 0,
    end: sentence.length,
    cited: ["S1"],
    verdict: "unsupported",
    score: 0,
    evidence: [],
    unmatched: [],
    status,
  } as ClaimCheck;
}

afterEach(cleanup);

describe("AnswerText", () => {
  it("marks a sentence the cited source contradicts", () => {
    render(<AnswerText answer={sentence} claims={{ 0: claim("contradicted") }} streaming={false} onCite={() => {}} />);
    expect(screen.getByText("contradicted")).toBeInTheDocument();
  });

  it("marks a verdict that a reviewer decided, with the date", () => {
    const remembered = {
      ...claim("unsupported"),
      memory: { claim_id: "c1", supported: false, verified_at: Date.UTC(2026, 11, 3), checker: "supported" },
    } as CheckedClaim;
    render(<AnswerText answer={sentence} claims={{ 0: remembered }} streaming={false} onCite={() => {}} />);
    expect(screen.getByText("reviewed")).toHaveAttribute("title", "Verified by review on 2026-12-03");
  });

  it.each([
    ["dirty", "to be checked again"],
    ["withdrawn", "no longer supported"],
  ] as const)("does not show a %s sentence as supported", (state, label) => {
    const supported = { ...claim("entailed"), verdict: "supported" as const };
    render(<AnswerText answer={sentence} claims={{ 0: supported }} standing={new Map([[0, state]])} streaming={false} onCite={() => {}} />);
    expect(screen.getByLabelText(label)).toBeInTheDocument();
    expect(screen.queryByLabelText("supported")).not.toBeInTheDocument();
  });

  it("leaves an unsupported sentence unlabelled", () => {
    render(<AnswerText answer={sentence} claims={{ 0: claim("unsupported") }} streaming={false} onCite={() => {}} />);
    expect(screen.queryByText("contradicted")).not.toBeInTheDocument();
    expect(screen.queryByText("reviewed")).not.toBeInTheDocument();
  });
});
