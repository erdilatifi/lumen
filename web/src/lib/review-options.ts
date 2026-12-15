import type { EvidenceShown, JudgementReason, ReviewLabel } from "@/api/types";

export const DISPUTE_REASONS: { value: JudgementReason; label: string; hint: string }[] = [
  { value: "wrong_source", label: "Wrong source", hint: "the cited passage is not where this comes from" },
  { value: "missing_evidence", label: "Missing evidence", hint: "no passage supports it" },
  { value: "misread", label: "Misread", hint: "the passage says something else" },
  { value: "outdated", label: "Outdated", hint: "the passage was true once" },
  { value: "other", label: "Other", hint: "none of these" },
];

export const LABELS: { value: ReviewLabel; label: string; hint: string }[] = [
  { value: "supported", label: "Supported", hint: "the sources say this" },
  { value: "unsupported", label: "Unsupported", hint: "the sources do not say this" },
  { value: "contradicted", label: "Contradicted", hint: "the sources say the opposite" },
  { value: "unsure", label: "Unsure", hint: "cannot tell" },
];

export const EVIDENCE_ANSWERS: { value: EvidenceShown; label: string }[] = [
  { value: "yes", label: "Yes" },
  { value: "partly", label: "Partly" },
  { value: "no", label: "No" },
];

export function reasonLabel(reason: JudgementReason | null | undefined) {
  return DISPUTE_REASONS.find((r) => r.value === reason)?.label ?? null;
}
