import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { FlaskConical, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { backend } from "@/api/backend-context";
import { keys, useProjectCollections } from "@/api/queries";
import type { LlmPolicy, Project } from "@/api/types";
import { ConnectModel } from "@/components/connect-model";
import { Button } from "@/components/ui/button";
import { ErrorNote } from "@/components/ui/misc";
import { EXAMPLE_QUESTIONS, isExample, makeExample, removeExample } from "@/lib/example";
import { useCheckAgain, useReadiness } from "@/lib/first-run";
import { allowsMore, DEFAULT_PROJECT, privacyChoices } from "@/lib/project";
import { said } from "@/lib/said";
import { WELCOME_TEXT } from "@/text/welcome";

const panel = "space-y-4 border border-line-strong p-4 sm:p-5";
const ANSWERS = [...privacyChoices("local_only")].sort((a, b) => Number(b.value === "remote_allowed") - Number(a.value === "remote_allowed"));

function PrivacyQuestion({ project, provider, onAnswered }: { project: Project; provider: string; onAnswered: (policy: LlmPolicy) => void }) {
  const client = useQueryClient();
  const linked = useProjectCollections(project.id);
  const stricter = (linked.data?.collections ?? []).filter((c) => allowsMore("remote_allowed", c.llm_policy));
  const answering = useMutation({
    mutationFn: (llm_policy: LlmPolicy) => backend().updateProject(project.id, { llm_policy }),
    onSuccess: async (saved) => {
      onAnswered(saved.llm_policy);
      await client.invalidateQueries({ queryKey: keys.projects });
    },
  });
  return (
    <section aria-labelledby="privacy-question" className={panel}>
      <div>
        <h2 id="privacy-question" className="text-base font-medium">{WELCOME_TEXT.sendsParts(provider)}</h2>
        <p className="mt-1 text-sm text-muted">{WELCOME_TEXT.projectNamed(project.name)}</p>
      </div>
      <ul className="grid gap-2 sm:grid-cols-3">
        {ANSWERS.map(({ value, label, hint }) => (
          <li key={value}>
            <button type="button" disabled={answering.isPending} onClick={() => answering.mutate(value)} className="h-full w-full border border-line-strong p-3 text-left hover:border-fg hover:bg-raised disabled:opacity-50">
              <span className="block text-sm">{label}</span>
              <span className="mt-0.5 block text-xs text-muted">{hint}</span>
            </button>
          </li>
        ))}
      </ul>
      {!!stricter.length && <p className="text-xs text-muted">{WELCOME_TEXT.stricter(stricter.map((c) => c.display_name).join(", "))}</p>}
      <ErrorNote error={said(answering.error)} />
    </section>
  );
}

function ExampleOffer({ made, onProject }: { made: Project | undefined; onProject: (id: string) => void }) {
  const client = useQueryClient();
  const controller = useRef(new AbortController());
  useEffect(() => {
    controller.current = new AbortController();
    return () => controller.current.abort();
  }, []);
  const making = useMutation({
    mutationFn: () => makeExample(controller.current.signal),
    onSuccess: onProject,
    onSettled: () => client.invalidateQueries({ queryKey: keys.projects }),
  });
  return (
    <section aria-label={WELCOME_TEXT.example} className="space-y-2">
      <div className="flex flex-wrap items-center gap-3">
        <Button variant="outline" disabled={making.isPending} onClick={() => making.mutate()}><FlaskConical /> {made ? WELCOME_TEXT.openTheExample : WELCOME_TEXT.tryWithAnExample}</Button>
        <p role="status" className="text-xs text-muted">{making.isPending ? WELCOME_TEXT.readingTheExampleFiles : WELCOME_TEXT.aSmallProjectWith}</p>
      </div>
      <ErrorNote error={said(making.error)} />
    </section>
  );
}

function ExampleProject({ project, ready, onRemoved }: { project: Project; ready: boolean; onRemoved: () => void }) {
  const client = useQueryClient();
  const removing = useMutation({
    mutationFn: (ownFilesToo: boolean) => removeExample(project.id, ownFilesToo),
    onSuccess: ({ ownFiles }) => {
      if (!ownFiles) onRemoved();
    },
    onSettled: () => Promise.all([keys.projects, keys.collections].map((queryKey) => client.invalidateQueries({ queryKey }))),
  });
  const ownFiles = removing.data?.ownFiles ?? 0;
  return (
    <section aria-labelledby="example-project" className={panel}>
      <div>
        <h2 id="example-project" className="text-base font-medium">{WELCOME_TEXT.thisIsTheExample}</h2>
        <p className="mt-1 text-sm text-muted">{WELCOME_TEXT.itsFilesAreInvented}</p>
      </div>
      {ready && (
        <ul aria-label={WELCOME_TEXT.questionsToTry} className="space-y-1.5">
          {EXAMPLE_QUESTIONS.map((ask) => (
            <li key={ask}><Link to="/chat" search={{ project: project.id, ask }} className="text-sm underline underline-offset-4 hover:text-muted">{ask}</Link></li>
          ))}
        </ul>
      )}
      {ownFiles > 0 && <p role="alert" className="text-sm">{WELCOME_TEXT.youAdded(ownFiles === 1 ? WELCOME_TEXT.aFile : WELCOME_TEXT.manyFiles(ownFiles))}</p>}
      <div className="flex flex-wrap items-center gap-3">
        <Button variant={ownFiles ? "danger" : "outline"} disabled={removing.isPending} onClick={() => removing.mutate(ownFiles > 0)}><Trash2 /> {removing.isPending ? WELCOME_TEXT.removing : ownFiles ? WELCOME_TEXT.removeAllOfIt : WELCOME_TEXT.removeTheExample}</Button>
        <p className="text-xs text-muted">{WELCOME_TEXT.removesTheExampleFiles}</p>
      </div>
      <ErrorNote error={said(removing.error)} />
    </section>
  );
}

function ProjectWelcome({ project, projects, onProject }: { project: Project; projects: Project[]; onProject: (id: string | undefined) => void }) {
  const readiness = useReadiness(project);
  const checkAgain = useCheckAgain();
  const [notice, setNotice] = useState<string | null>(null);
  const [stays, setStays] = useState(false);
  const [connected, setConnected] = useState(false);
  const step = readiness.step === "privacy" && stays ? "connect" : readiness.step;
  const example = isExample(project);
  const made = projects.find((p) => isExample(p) && p.status === "active");
  return (
    <>
      {step === "connect" && (
        <section aria-labelledby="connect-a-model" className={panel}>
          <div>
            <h2 id="connect-a-model" className="text-base font-medium">{WELCOME_TEXT.firstConnectAModel}</h2>
            <p className="mt-1 text-sm text-muted">
              {stays || project.llm_policy === "ask_each_time" ? WELCOME_TEXT.thisProjectSendsNothing : WELCOME_TEXT.lumenNeedsAModel}
            </p>
          </div>
          <ConnectModel
            onConnected={(kept) => {
              setNotice(kept);
              setConnected(true);
              void checkAgain();
            }}
          />
        </section>
      )}
      {step === "privacy" && readiness.step === "privacy" && <PrivacyQuestion project={project} provider={readiness.provider} onAnswered={(policy) => setStays(policy !== "remote_allowed")} />}
      {step === "ready" && connected && (
        <p role="status" className="border border-line-strong p-4 text-sm">
          {WELCOME_TEXT.yourModelWorks}{" "}<Link to="/chat" search={{ project: project.id }} className="underline underline-offset-4">{WELCOME_TEXT.askAFirstQuestion}</Link>{" "}{WELCOME_TEXT.orChooseAWay}
        </p>
      )}
      {notice && <p role="status" className="text-xs text-muted">{notice}</p>}
      {example ? (
        <ExampleProject project={project} ready={step === "ready"} onRemoved={() => onProject(undefined)} />
      ) : (
        (step === "ready" || step === "privacy") && project.id === DEFAULT_PROJECT && <ExampleOffer made={made} onProject={onProject} />
      )}
    </>
  );
}

export function Welcome({ project, projects, onProject }: { project: Project | undefined; projects: Project[]; onProject: (id: string | undefined) => void }) {
  return project ? <ProjectWelcome key={project.id} project={project} projects={projects} onProject={onProject} /> : null;
}
