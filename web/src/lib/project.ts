import type { LlmPolicy, Project } from "@/api/types";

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
  { value: "local_only", label: "Only on this computer", hint: "No online model may be used." },
  { value: "ask_each_time", label: "Ask each time", hint: "Nothing goes online unless you agree. Lumen cannot ask yet, so only models on this computer are used." },
  { value: "remote_allowed", label: "Allow online models", hint: "Text from this project may be sent to an online model." },
];

const NO_WRITING: PrivacyChoice = { value: "no_llm", label: "No AI writing", hint: "No model writes answers, here or online." };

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
