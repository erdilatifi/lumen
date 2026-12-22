import type { Calibration } from "@/api/types";

export function riskShare(kind: Calibration["risk_kind"]) {
  return kind === "selective" ? "of answered questions" : "of all questions";
}
