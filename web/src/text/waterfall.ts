export const WATERFALL_TEXT = {
  stageTimings: "Stage timings",
  budget: (ms: number) => `budget ${ms} ms (p95)`,
  total: (time: string) => `Total ${time}. BM25 runs alongside embedding and dense search; verification trails the stream and is off the critical path. Red values exceed the stage budget.`,
};
