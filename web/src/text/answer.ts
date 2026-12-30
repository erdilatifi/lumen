export const ANSWER_TEXT = {
  notALinkThis: "Not a link: this address is not in a cited source",
  thisSourceContainsText: "This source contains text addressed to an assistant",
  withheldTheSourcesDo: "Withheld: the sources do not fully support this sentence",
  staleTheSupportingDocument: "Stale: the supporting document is superseded or past its validity date",
  contradictedTheCitedSource: "Contradicted: the cited source says something different",
  stale: "stale",
  reviewed: "reviewed",
  contradicted: "contradicted",
  showSource: (tag: string) => `Show source ${tag}`,
  showSuspectSource: (tag: string) => `Show source ${tag}, which contains text addressed to an assistant`,
  changedAfter: (state: string) => `${state}: the source changed after this answer`,
};

export const ANSWER_WORDS = {
  verifiedByReviewOn: (v1: string | number) => `Verified by review on ${v1}`,
};
