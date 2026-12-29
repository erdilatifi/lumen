export function fallbackHint(generator: string | null | undefined, developerTools: boolean) {
  if (generator === "extractive (provider unavailable)") {
    return developerTools
      ? "No AI model answered, so this answer copies sentences from the sources. Check the local model server, or add a key to .env (see .env.example), restart lumen serve and allow online AI services for this collection in Settings."
      : "No AI model answered, so this answer copies sentences from your documents. Check that a model is running on this computer, or set up an online AI service and allow it for this collection in Settings.";
  }
  if (generator === "extractive (no_llm)") {
    return "No AI model may write answers for this collection, so this answer quotes cited sentences from the sources.";
  }
  if (generator === "extractive (spending_limit)") {
    return "Your spending limit for this AI service stopped the request, so this answer quotes sentences from your documents. You can change the limit in Settings.";
  }
  if (generator === "extractive (llm_policy)") {
    return "This collection stays on this computer, so no online AI model may read it. Allow online AI services for it in Settings.";
  }
  return null;
}

const command = /(lumen serve|\.env\.example|\.env)/;

export function hintParts(hint: string) {
  return hint.split(command).map((text, i) => ({ text, code: i % 2 === 1 }));
}
