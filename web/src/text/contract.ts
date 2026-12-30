export const CONTRACT_WORDS = {
  noGuaranteeAtWrong: (v1: string | number) => `No guarantee at ${v1} wrong answers`,
  atMostOfAnswers: (v1: string | number, v2: string | number) => `At most ${v1} of answers wrong, with ${v2} confidence`,
};
