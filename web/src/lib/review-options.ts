import type { EvidenceShown, JudgementReason, ReviewLabel } from "@/api/types";
import { REVIEW_OPTIONS_WORDS } from "@/text/review-options";

export const DISPUTE_REASONS: { value: JudgementReason; label: string; hint: string }[] = [
  { value: "wrong_source", label: REVIEW_OPTIONS_WORDS.wrongSource, hint: REVIEW_OPTIONS_WORDS.theCitedPassageIs },
  { value: "missing_evidence", label: REVIEW_OPTIONS_WORDS.missingEvidence, hint: REVIEW_OPTIONS_WORDS.noPassageSupportsIt },
  { value: "misread", label: REVIEW_OPTIONS_WORDS.misread, hint: REVIEW_OPTIONS_WORDS.thePassageSaysSomething },
  { value: "outdated", label: REVIEW_OPTIONS_WORDS.outdated, hint: REVIEW_OPTIONS_WORDS.thePassageWasTrue },
  { value: "other", label: REVIEW_OPTIONS_WORDS.other, hint: REVIEW_OPTIONS_WORDS.noneOfThese },
];

export const LABELS: { value: ReviewLabel; label: string; hint: string }[] = [
  { value: "supported", label: REVIEW_OPTIONS_WORDS.supported, hint: REVIEW_OPTIONS_WORDS.theSourcesSayThis },
  { value: "unsupported", label: REVIEW_OPTIONS_WORDS.unsupported, hint: REVIEW_OPTIONS_WORDS.theSourcesDoNot },
  { value: "contradicted", label: REVIEW_OPTIONS_WORDS.contradicted, hint: REVIEW_OPTIONS_WORDS.theSourcesSayThe },
  { value: "unsure", label: REVIEW_OPTIONS_WORDS.unsure, hint: REVIEW_OPTIONS_WORDS.cannotTell },
];

export const EVIDENCE_ANSWERS: { value: EvidenceShown; label: string }[] = [
  { value: "yes", label: REVIEW_OPTIONS_WORDS.yes },
  { value: "partly", label: REVIEW_OPTIONS_WORDS.partly },
  { value: "no", label: REVIEW_OPTIONS_WORDS.no },
];

export function reasonLabel(reason: JudgementReason | null | undefined) {
  return DISPUTE_REASONS.find((r) => r.value === reason)?.label ?? null;
}
