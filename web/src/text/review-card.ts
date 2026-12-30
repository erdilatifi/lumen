export const REVIEW_CARD_TEXT = {
  claimToReview: "Claim to review",
  claim: "claim",
  sources: "Sources",
  source: "Source",
  showMeWhere: "Show me where",
  clear: "clear",
  yourLabel: "Your label",
  doTheSourcesSupport: "Do the sources support the claim?",
  evidenceShown: "Evidence shown",
  wasTheEvidenceAmong: "Was the evidence among the sources shown?",
  thisSentenceHoldsSeveral: "This sentence holds several claims and only some are supported",
  saveLabel: "Save label",
  sourceCount: (n: number) => `sources · ${n}`,
  marked: (source: string, start: number, end: number) => `Marked ${source} · characters ${start}–${end}`,
};

export const REVIEW_CARD_WORDS = {
  evidenceShown: "Evidence shown",
};
