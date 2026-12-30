import { ApiError } from "@/api/backend";
import type { Fact } from "@/api/types";

export const STATEMENT_LIMIT = 2_000;
export const EVERYWHERE = "everywhere";
const NAME_CHARS = 60;

export const KINDS: Record<Fact["kind"], string> = {
  fact: "Fact",
  preference: "Preference",
  decision: "Decision",
  instruction: "Instruction",
  way_of_working: "Way of working",
};

export const LEVELS = ["Noticed", "Suggested", "Confirmed", "Confirmed, with a source"];

export const ORIGINS: Record<Fact["origin"], string> = {
  user: "You",
  conversation: "A conversation",
  document: "A document",
  tool: "A tool",
  import: "An import",
};

export const STATUSES: Record<Fact["status"], string> = {
  active: "In use",
  replaced: "Replaced",
  revoked: "No longer used",
  expired: "Out of date",
};

export interface FactChoice {
  words: string;
  project: string;
  level: string;
  origin: string;
  old: boolean;
}

export const NO_CHOICE: FactChoice = { words: "", project: "", level: "", origin: "", old: false };

const plain = (text: string) => text.toLowerCase().split(/\s+/).filter(Boolean).join(" ");

export const isFiltered = ({ words, project, level, origin }: FactChoice) => Boolean(plain(words) || project || level || origin);

export function countLine(facts: Fact[], found: Fact[], choice: FactChoice) {
  const active = facts.filter((fact) => fact.status === "active").length;
  if (isFiltered(choice)) return `${found.length} of ${choice.old ? facts.length : active} shown`;
  const old = facts.length - active;
  return `${active} in memory${old > 0 ? `, ${old} no longer used` : ""}`;
}

export function factProblem(error: unknown) {
  if (!(error instanceof ApiError)) return error;
  if (error.status === 404) return "This is no longer in memory. Load the page again.";
  if (error.status !== 409) return error;
  if (error.message.includes("already says this")) return "Lumen already has another entry that says this.";
  if (error.message.includes("remote model")) return "This must stay on this computer. The change would allow it to leave, so it was not saved.";
  return "This cannot be changed like that now. Load the page again to see how it is kept.";
}

export function chosenFacts(facts: Fact[], choice: FactChoice) {
  const words = plain(choice.words);
  return facts.filter(
    (fact) =>
      (choice.old || fact.status === "active") &&
      (!choice.project || (fact.project_id ?? EVERYWHERE) === choice.project) &&
      (!choice.level || String(fact.level) === choice.level) &&
      (!choice.origin || fact.origin === choice.origin) &&
      plain(fact.statement).includes(words),
  );
}

export const shortName = (statement: string) => (statement.length > NAME_CHARS ? `${statement.slice(0, NAME_CHARS).trimEnd()}…` : statement);

export const label = "grid min-w-0 gap-1.5 text-xs text-muted";

export type RowAction = "change" | "forget";
export const buttonId = (action: RowAction, fact: string) => `${action}-${fact}`;
