import { Link, useParams } from "@tanstack/react-router";
import { ArrowLeft } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useRepositories } from "@/api/agent";
import { lacksProof } from "@/api/backend-context";
import { useAddRepository, useChangeCommands, useRemoveRepository, useRepository } from "@/api/repository";
import type { Repository } from "@/api/types";
import { Exact } from "@/components/exact";
import { ProofNeeded } from "@/components/proof-needed";
import { TaskCopyList } from "@/components/task-copies";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ErrorNote, SectionTitle, Skeleton } from "@/components/ui/misc";
import { REPOSITORIES } from "@/text/repository";

const written = (argv: string[]) => argv.map((word) => (/^[^\s"']+$/.test(word) ? word : JSON.stringify(word))).join(" ");

function Commands({ repository, unproven }: { repository: string; unproven: boolean }) {
  const detail = useRepository(repository);
  const change = useChangeCommands(repository);
  if (!detail.data) return detail.error ? <ErrorNote error={detail.error} /> : <Skeleton className="h-16" />;
  const { confirmed, suggested } = detail.data;
  const allowed = new Set(confirmed.map(({ argv }) => JSON.stringify(argv)));
  const open = suggested.filter(({ argv }) => !allowed.has(JSON.stringify(argv)));
  return (
    <div className="space-y-4">
      <div className="space-y-2">
        <h3 className="text-sm">{REPOSITORIES.confirmed}</h3>
        <p className="text-xs text-muted">{confirmed.length ? REPOSITORIES.confirmedAbout : REPOSITORIES.noneConfirmed}</p>
        <ul aria-label={REPOSITORIES.confirmed} className="space-y-1">
          {confirmed.map(({ id, argv }) => (
            <li key={id} className="flex flex-wrap items-center gap-3">
              <code className="min-w-0 flex-1 break-all text-xs"><Exact text={written(argv)} /></code>
              <Button size="sm" variant="ghost" aria-label={REPOSITORIES.withdrawNamed(written(argv))} disabled={change.isPending} onClick={() => change.mutate({ withdraw: id })}>
                {REPOSITORIES.withdraw}
              </Button>
            </li>
          ))}
        </ul>
      </div>
      {open.length > 0 && (
        <div className="space-y-2">
          <h3 className="text-sm">{REPOSITORIES.found}</h3>
          <ul aria-label={REPOSITORIES.found} className="space-y-1">
            {open.map(({ argv, found_in }) => (
              <li key={JSON.stringify(argv)} className="flex flex-wrap items-center gap-3">
                <code className="min-w-0 flex-1 break-all text-xs"><Exact text={written(argv)} /></code>
                <span className="text-xs text-muted">{REPOSITORIES.foundIn(found_in)}</span>
                <Button size="sm" variant="outline" aria-label={REPOSITORIES.allowNamed(written(argv))} disabled={unproven || change.isPending} onClick={() => change.mutate({ confirm: argv })}>
                  {REPOSITORIES.allow}
                </Button>
              </li>
            ))}
          </ul>
        </div>
      )}
      <ErrorNote error={change.error} />
    </div>
  );
}

function RepositoryCard({ project, repository, unproven }: { project: string; repository: Repository; unproven: boolean }) {
  const remove = useRemoveRepository(project, repository.id);
  return (
    <li className="space-y-4 border border-line p-4">
      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1">
          <h2 className="break-all font-mono text-sm">{repository.path}</h2>
          <p className="text-xs text-muted">{REPOSITORIES.branch(repository.main_branch)}</p>
        </div>
        <Button size="sm" variant="ghost" aria-label={REPOSITORIES.removeNamed(repository.path)} disabled={remove.isPending} onClick={() => remove.mutate()}>
          {REPOSITORIES.remove}
        </Button>
      </div>
      <ErrorNote error={remove.error} />
      <Commands repository={repository.id} unproven={unproven} />
    </li>
  );
}

function AddRepository({ project, unproven }: { project: string; unproven: boolean }) {
  const add = useAddRepository(project);
  const [path, setPath] = useState("");
  const submit = (e: FormEvent) => {
    e.preventDefault();
    add.mutate(path.trim(), { onSuccess: () => setPath("") });
  };
  return (
    <div className="space-y-2">
      <form onSubmit={submit} className="flex flex-wrap gap-2">
        <Input aria-label={REPOSITORIES.path} className="min-w-0 flex-1" placeholder={REPOSITORIES.pathExample} value={path} onChange={(e) => setPath(e.target.value)} />
        <Button type="submit" disabled={!path.trim() || unproven || add.isPending}>{REPOSITORIES.add}</Button>
      </form>
      <ErrorNote error={add.error} />
    </div>
  );
}

function CodePage({ project }: { project: string }) {
  const repositories = useRepositories(project);
  const unproven = lacksProof();
  return (
    <div className="mx-auto max-w-[1120px] space-y-8 px-4 py-6 sm:px-6">
      <Link to="/projects/$id" params={{ id: project }} className="inline-flex items-center gap-2 text-xs text-muted hover:text-fg">
        <ArrowLeft className="size-3.5" /> {REPOSITORIES.project}
      </Link>
      <header className="space-y-2 border-b border-line-strong pb-4">
        <h1 className="text-2xl font-light tracking-tight">{REPOSITORIES.title}</h1>
        <p className="text-sm text-muted">{REPOSITORIES.about}</p>
      </header>
      {unproven && <ProofNeeded />}
      <section aria-label={REPOSITORIES.list} className="space-y-4">
        <SectionTitle>{REPOSITORIES.list}</SectionTitle>
        <ErrorNote error={repositories.error} />
        {repositories.data?.length === 0 && <p className="text-sm text-muted">{REPOSITORIES.none}</p>}
        {!!repositories.data?.length && (
          <>
            <ul className="space-y-4">
              {repositories.data.map((repository) => (
                <RepositoryCard key={repository.id} project={project} repository={repository} unproven={unproven} />
              ))}
            </ul>
            <p className="text-xs text-muted">{REPOSITORIES.removed}</p>
          </>
        )}
        <AddRepository project={project} unproven={unproven} />
      </section>
      <TaskCopyList project={project} />
    </div>
  );
}

export default function RepositoryScreen() {
  const { id = "" } = useParams({ strict: false });
  return <CodePage key={id} project={id} />;
}
