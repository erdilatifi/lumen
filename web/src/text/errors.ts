import { ApiError } from "@/api/backend";

export const PROBLEMS: Record<string, string> = {
  "/problems/no-model-connected": "No AI model is set up yet. Start one on this computer, or set up an online AI service, then try again.",
};

const UNREACHABLE = "Lumen is not answering. Check that it is still running, then try again.";
const INSIDE = "Something went wrong inside Lumen. Try again.";

const BY_STATUS: Record<number, string> = {
  401: "Lumen did not accept the key for this. Enter the key again.",
  403: "This is not allowed.",
  404: "This was not found.",
  409: "This clashes with what is already there.",
  413: "This is too large for Lumen to take in.",
  429: "Too many requests at once. Wait a moment, then try again.",
  502: "An outside service did not answer properly. Try again later.",
};

const label = /^(?:not found|invalid input|conflict|configuration|model|storage|llm policy|forbidden|upstream): /;
const missing = /^(action|change|claim|collection|connection|conversation|document|eval set|fact|index|job|key|message|output|project|run|source|sync|tool server|trace|version|workspace)\b/;

function said({ status, problem }: ApiError): string {
  const worded = problem.detail ?? (/^[a-z']|[.!?]$/.test(problem.title ?? "") ? problem.title! : "");
  const detail = worded.replace(label, "");
  const thing = status === 404 ? missing.exec(detail)?.[1] : undefined;
  if (thing) return `This ${thing} was not found.`;
  const sentence = detail.includes(" ") && detail !== problem.title && !/^HTTP \d/.test(detail);
  if (sentence || (detail && !problem.detail)) return detail === worded ? detail : detail.charAt(0).toUpperCase() + detail.slice(1);
  return BY_STATUS[status] ?? (status >= 500 ? INSIDE : "Lumen could not do this.");
}

export function plainError(error: unknown): string {
  if (error instanceof TypeError) return UNREACHABLE;
  if (error instanceof ApiError) return PROBLEMS[error.problem.type ?? ""] ?? said(error);
  return (error instanceof Error ? error.message : String(error)) || INSIDE;
}
