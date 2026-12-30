export const WATERFALL_TEXT = {
  stageTimings: "Stage timings",
  budget: (ms: number) => `budget ${ms} ms (p95)`,
  total: (time: string) => `Total ${time}. BM25 runs alongside embedding and dense search; verification trails the stream and is off the critical path. Red values exceed the stage budget.`,
};

export const WATERFALL_WORDS = {
  embedQuery: "Embed query",
  denseSearch: "Dense search",
  bm: "BM25",
  fusion: "Fusion",
  rerank: "Rerank",
  pack: "Pack",
  firstToken: "First token",
  generate: "Generate",
  verifyTrails: "Verify (trails)",
};
