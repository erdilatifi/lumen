export const COMPARE_TEXT = {
  whatChanged: "What changed",
  changedLines: "Changed lines",
  n1Line: "1 line",
  summary: (from: number, to: number, added: number, removed: number) => `From version ${from} to version ${to}: ${added} lines added, ${removed} removed.`,
  hiddenLines: (lines: string) => `${lines} without a change`,
  manyLines: (n: number) => `${n} lines`,
};
