export const CHARTS_TEXT = {
  p95LatencyLogScale: "p95 latency (log scale)",
  filledPointsAreOn: "Filled points are on the Pareto frontier: no other configuration is both better and faster. Vertical bars are bootstrap 95% intervals.",
  riskAgainstCoverageAs: "Risk against coverage as the abstention threshold moves",
  coverageShareOfQuestions: "coverage (share of questions answered)",
  paretoOf: (metric: string) => `Pareto chart of ${metric} against p95 latency`,
  pointTitle: (name: string, quality: string, latency: string) => `${name}: ${quality} at ${latency}`,
  targetRisk: (percent: string) => `target risk ${percent}%`,
};
