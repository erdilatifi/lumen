export function fallbackHint(generator: string | null | undefined) {
  if (generator === "extractive (provider unavailable)") {
    return "No LLM answered, so this answer copies sentences from the sources. Run lumen mock-llm for an offline stand-in, or add a key to .env (see .env.example), restart lumen serve and allow hosted models for this collection in Settings.";
  }
  if (generator === "extractive (no_llm)") {
    return "No AI model may write answers for this collection, so this answer quotes cited sentences from the sources.";
  }
  if (generator === "extractive (llm_policy)") {
    return "This collection stays on this computer, so no online AI model may read it. Allow online AI services for it in Settings.";
  }
  return null;
}

const command = /(lumen mock-llm|lumen serve|\.env\.example|\.env)/;

export function hintParts(hint: string) {
  return hint.split(command).map((text, i) => ({ text, code: i % 2 === 1 }));
}
