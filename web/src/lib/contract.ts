import type { RiskContract } from "@/api/types";
import { percent } from "./utils";
import { CONTRACT_WORDS } from "@/text/contract";

const DAY_MS = 86_400_000;

export function contractHeadline(c: RiskContract) {
  return c.threshold == null
    ? CONTRACT_WORDS.noGuaranteeAtWrong(percent(c.target_risk))
    : CONTRACT_WORDS.atMostOfAnswers(percent(c.target_risk), percent(c.confidence));
}

export function recalibrationDue(c: RiskContract, now = Date.now()) {
  const due = Date.parse(c.created_at) + c.recalibrate_after_days * DAY_MS;
  return { due: new Date(due), overdue: now >= due };
}
