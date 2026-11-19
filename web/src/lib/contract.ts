import type { RiskContract } from "@/api/types";
import { percent } from "./utils";

const DAY_MS = 86_400_000;

export function contractHeadline(c: RiskContract) {
  return c.threshold == null
    ? `No guarantee at ${percent(c.target_risk)} wrong answers`
    : `At most ${percent(c.target_risk)} of answers wrong, with ${percent(c.confidence)} confidence`;
}

export function recalibrationDue(c: RiskContract, now = Date.now()) {
  const due = Date.parse(c.created_at) + c.recalibrate_after_days * DAY_MS;
  return { due: new Date(due), overdue: now >= due };
}
