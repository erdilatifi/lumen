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
