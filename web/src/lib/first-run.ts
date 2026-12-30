import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ApiError } from "@/api/backend";
import { backend } from "@/api/backend-context";
import type { ConnectionView, NewConnection, Project, ProviderStatus, Settings } from "@/api/types";
import { FIRST_RUN_WORDS } from "@/text/first-run";

export interface KeyProvider {
  name: string;
  label: string;
  base_url?: string;
  usual?: string;
}

export const KEY_PROVIDERS: KeyProvider[] = [
  { name: "openai", label: FIRST_RUN_WORDS.openai, base_url: "https://api.openai.com/v1" },
  { name: "anthropic", label: FIRST_RUN_WORDS.anthropic, usual: "claude-opus-5-5" },
  { name: "gemini", label: FIRST_RUN_WORDS.googleGemini, usual: "gemini-3.5-flash-lite" },
  { name: "groq", label: FIRST_RUN_WORDS.groq, usual: "qwen/qwen3.8-27b" },
  { name: "openrouter", label: FIRST_RUN_WORDS.openrouter, usual: "nvidia/nemotron-3-ultra-550b-a55b:free" },
];

export type Readiness = { step: "unknown" } | { step: "connect" } | { step: "privacy"; provider: string } | { step: "ready" };

const labelOf = (name: string) => KEY_PROVIDERS.find((p) => p.name === name)?.label ?? name;

function onlineProvider(connections: ConnectionView[], settings: Settings): string | undefined {
  const connected = connections.find((c) => c.status === "working" && c.method !== "local");
  if (connected) return connected.label;
  const fromKey = (settings.providers as unknown as ProviderStatus[]).find((p) => !p.local && p.has_key && !p.named_only);
  return fromKey && labelOf(fromKey.name);
}

async function readiness({ id, llm_policy }: Project): Promise<Readiness> {
  if (llm_policy === "no_llm") return { step: "unknown" };
  if ((await backend().projectModels(id)).length) return { step: "ready" };
  const provider = llm_policy === "local_only" && onlineProvider(...(await Promise.all([backend().connections(), backend().settings()])));
  return provider ? { step: "privacy", provider } : { step: "connect" };
}

const KEY = "readiness";

export function useReadiness(project: Project | undefined): Readiness {
  const found = useQuery({
    queryKey: [KEY, project?.id, project?.llm_policy],
    queryFn: () => readiness(project!),
    enabled: !!project && project.status !== "archived",
    retry: false,
  });
  return found.data ?? { step: "unknown" };
}

export function useCheckAgain() {
  const client = useQueryClient();
  return () => client.invalidateQueries({ queryKey: [KEY] });
}

export async function connect(wanted: NewConnection): Promise<ConnectionView> {
  const made = await backend().addConnection(wanted);
  if (made.status === "working") return made;
  await backend().removeConnection(made.id).catch(() => undefined);
  throw new ApiError(422, { detail: made.problem ?? FIRST_RUN_WORDS.thisModelDidNot });
}
