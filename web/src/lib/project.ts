import type { LlmPolicy, Project } from "@/api/types";
import { PROJECT_WORDS } from "@/text/project";

export const DEFAULT_PROJECT = "default";
export const NAME_LIMIT = 200;
export const GOAL_LIMIT = 2_000;
export const INSTRUCTIONS_LIMIT = 20_000;

interface PrivacyChoice {
  value: LlmPolicy;
  label: string;
  hint: string;
}

const CHOICES: PrivacyChoice[] = [
  { value: "local_only", label: PROJECT_WORDS.onlyOnThisComputer, hint: PROJECT_WORDS.noOnlineModelMay },
  { value: "ask_each_time", label: PROJECT_WORDS.askEachTime, hint: PROJECT_WORDS.nothingGoesOnlineUnless },
  { value: "remote_allowed", label: PROJECT_WORDS.allowOnlineModels, hint: PROJECT_WORDS.textFromThisProject },
];

const NO_WRITING: PrivacyChoice = { value: "no_llm", label: PROJECT_WORDS.noAiWriting, hint: PROJECT_WORDS.noModelWritesAnswers };

export const privacyChoices = (current: LlmPolicy) => (current === NO_WRITING.value ? [...CHOICES, NO_WRITING] : CHOICES);

export const privacyLabel = (policy: LlmPolicy) => [...CHOICES, NO_WRITING].find((c) => c.value === policy)?.label ?? policy;

const STRICT_TO_LOOSE: LlmPolicy[] = ["no_llm", "local_only", "ask_each_time", "remote_allowed"];

export const allowsMore = (collection: LlmPolicy, project: LlmPolicy) => STRICT_TO_LOOSE.indexOf(collection) > STRICT_TO_LOOSE.indexOf(project);

export type ProjectDraft = Partial<Pick<Project, "name" | "goal" | "instructions" | "llm_policy">>;

export function changedFields(project: Project, draft: ProjectDraft): ProjectDraft {
  const wanted: ProjectDraft = { ...draft, ...(draft.name === undefined ? {} : { name: draft.name.trim() }) };
  return Object.fromEntries(Object.entries(wanted).filter(([field, value]) => value !== project[field as keyof ProjectDraft]));
}

export function unsentFields(draft: ProjectDraft, sent: ProjectDraft): ProjectDraft {
  return Object.fromEntries(Object.entries(draft).filter(([field, value]) => value !== sent[field as keyof ProjectDraft]));
}
