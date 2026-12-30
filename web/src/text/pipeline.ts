export const PIPELINE_WORDS = {
  retrieve: "Retrieve",
  pack: "Pack",
  passagesInBudget: (v1: string | number) => `${v1} passages in budget`,
  fitTheTokenBudget: "fit the token budget",
  generate: "Generate",
  firstToken: (v1: string | number) => `first token ${v1}`,
  answerFromThePassages: "answer from the passages only",
  verify: "Verify",
  eachSentenceAgainstIts: "each sentence against its sources",
  decide: "Decide",
};
