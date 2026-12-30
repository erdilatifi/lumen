import { FALLBACK_WORDS } from "@/text/fallback";

export function fallbackHint(generator: string | null | undefined, developerTools: boolean) {
  if (generator === "extractive (provider unavailable)") {
    return developerTools
      ? FALLBACK_WORDS.noAiModelAnswered
      : FALLBACK_WORDS.noAiModelAnswered2;
  }
  if (generator === "extractive (no_llm)") {
    return FALLBACK_WORDS.noAiModelMay;
  }
  if (generator === "extractive (spending_limit)") {
    return FALLBACK_WORDS.yourSpendingLimitFor;
  }
  if (generator === "extractive (llm_policy)") {
    return FALLBACK_WORDS.thisCollectionStaysOn;
  }
  return null;
}

const command = /(lumen serve|\.env\.example|\.env)/;

export function hintParts(hint: string) {
  return hint.split(command).map((text, i) => ({ text, code: i % 2 === 1 }));
}
