import { ApiError } from "@/api/backend";
import type { Fact } from "@/api/types";
import { FACTS_WORDS } from "@/text/facts";

export const STATEMENT_LIMIT = 2_000;
export const EVERYWHERE = "everywhere";
const NAME_CHARS = 60;

export const KINDS: Record<Fact["kind"], string> = {
  fact: "Fact",
  preference: "Preference",
  decision: "Decision",
  instruction: "Instruction",
  way_of_working: FACTS_WORDS.wayOfWorking,
};

export const LEVELS = ["Noticed", "Suggested", "Confirmed", "Confirmed, with a source"];

export const ORIGINS: Record<Fact["origin"], string> = {
  user: "You",
  conversation: "A conversation",
  document: "A document",
  tool: "A tool",
  import: FACTS_WORDS.anImport,
};

export const STATUSES: Record<Fact["status"], string> = {
  active: FACTS_WORDS.inUse,
  replaced: "Replaced",
  revoked: FACTS_WORDS.noLongerUsed,
  expired: FACTS_WORDS.outOfDate,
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
  return FACTS_WORDS.inMemory(active, old > 0 ? `, ${old} no longer used` : "");
}

export function factProblem(error: unknown) {
  if (!(error instanceof ApiError)) return error;
  if (error.status === 404) return FACTS_WORDS.thisIsNoLonger;
  if (error.status !== 409) return error;
  if (error.message.includes("already says this")) return FACTS_WORDS.lumenAlreadyHasAnother;
  if (error.message.includes("remote model")) return FACTS_WORDS.thisMustStayOn;
  return FACTS_WORDS.thisCannotBeChanged;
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
