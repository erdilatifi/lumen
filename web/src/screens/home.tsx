import { useNavigate, useSearch } from "@tanstack/react-router";
import { BookOpen, CircleHelp, Columns3, FileText, Globe, ListChecks, Sparkles, type LucideIcon } from "lucide-react";
import { backend } from "@/api/backend-context";
import { useOutputs, useProjects, useStarters } from "@/api/outputs";
import type { Output, Starter } from "@/api/types";
import { OutputView } from "@/components/output/output-view";
import { StarterForm } from "@/components/starter-form";
import { ErrorNote, SectionTitle, Skeleton } from "@/components/ui/misc";
import { kindName } from "@/lib/markdown";
import { timeAgo } from "@/lib/utils";
import { AskScreen } from "./ask";
import { Welcome } from "./welcome";
import { HOME_TEXT } from "@/text/home";

const DEFAULT_PROJECT = "default";
const RECENT = 8;

const ICON: Record<string, LucideIcon> = {
  "ask-documents": CircleHelp,
  "research-topic": Globe,
  "compare-files": Columns3,
  "write-report": FileText,
  "learn-subject": BookOpen,
  "plan-project": ListChecks,
};

function StarterCard({ starter, onOpen }: { starter: Starter; onOpen: () => void }) {
  const Icon = ICON[starter.id] ?? Sparkles;
  return (
    <li>
      <button type="button" onClick={onOpen} className="flex h-full w-full flex-col items-start gap-2 border border-line bg-surface p-4 text-left transition-colors hover:border-fg hover:bg-raised">
        <Icon aria-hidden className="size-5 stroke-[1.5] text-muted" />
        <span className="text-sm font-medium">{starter.title}</span>
        <span className="text-xs leading-5 text-muted">{starter.summary}</span>
      </button>
    </li>
  );
}

function Results({ outputs, onOpen }: { outputs: Output[]; onOpen: (id: string) => void }) {
  return (
    <section>
      <SectionTitle>{HOME_TEXT.yourResults}</SectionTitle>
      <ul className="divide-y divide-line border border-line">
        {outputs.slice(0, RECENT).map((output) => (
          <li key={output.id}>
            <button type="button" onClick={() => onOpen(output.id)} className="flex w-full flex-wrap items-baseline justify-between gap-x-4 gap-y-1 px-4 py-2.5 text-left text-sm hover:bg-raised">
              <span className="min-w-0 break-words">{output.title}</span>
              <span className="text-xs text-faint">{kindName[output.kind]} · {timeAgo(output.updated_at)}</span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

function LiveHome() {
  const { project = DEFAULT_PROJECT, starter: chosen, result } = useSearch({ from: "/" });
  const navigate = useNavigate();
  const starters = useStarters();
  const projects = useProjects();
  const outputs = useOutputs(project);
  const open = (search: { starter?: string; result?: string; project?: string }, replace = false) => void navigate({ to: "/", search: { project: project === DEFAULT_PROJECT ? undefined : project, ...search }, replace });
  const starter = starters.data?.find((s) => s.id === chosen);
  return (
    <div className="mx-auto max-w-4xl px-4 py-8 sm:px-8 sm:py-12">
      {result ? (
        <OutputView key={result} id={result} onBack={() => open({})} />
      ) : starter ? (
        <StarterForm
          key={starter.id}
          starter={starter}
          project={project}
          projects={projects.data ?? []}
          onProject={(id) => open({ starter: starter.id, project: id === DEFAULT_PROJECT ? undefined : id }, true)}
          onBack={() => open({})}
          onMade={(id) => open({ result: id }, true)}
        />
      ) : (
        <div className="space-y-10">
          <header>
            <h1 className="text-2xl font-semibold tracking-tight">{HOME_TEXT.whatDoYouWant}</h1>
            <p className="mt-1 text-sm text-muted">{HOME_TEXT.eachOfTheseEnds}</p>
          </header>
          <Welcome project={projects.data?.find((p) => p.id === project)} projects={projects.data ?? []} onProject={(id) => open({ project: id })} />
          <ErrorNote error={starters.error} />
          {starters.isPending ? (
            <Skeleton className="h-64" />
          ) : (
            <ul aria-label={HOME_TEXT.waysToStart} className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
              {starters.data?.map((s) => <StarterCard key={s.id} starter={s} onOpen={() => open({ starter: s.id })} />)}
            </ul>
          )}
          {!!outputs.data?.length && <Results outputs={outputs.data} onOpen={(id) => open({ result: id })} />}
        </div>
      )}
    </div>
  );
}

export function HomeScreen() {
  return backend().mode === "replay" ? <AskScreen /> : <LiveHome />;
}
