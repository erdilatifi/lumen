import { problemOf } from "./chat-runs";

const KIND = /^(not found|invalid input|conflict|configuration|model|storage|llm policy|forbidden|upstream): /;

const stopped = (error: unknown) => error instanceof DOMException && error.name === "AbortError";

export function said(error: unknown): Error | null {
  if (!error || stopped(error)) return null;
  const text = problemOf(error).replace(KIND, "");
  return new Error(text.charAt(0).toUpperCase() + text.slice(1));
}
