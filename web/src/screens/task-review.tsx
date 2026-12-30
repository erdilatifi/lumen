import { Link, useParams } from "@tanstack/react-router";
import { ArrowLeft, GitBranch, GitPullRequest } from "lucide-react";
import { AlertDialog } from "radix-ui";
import { useState, type FormEvent } from "react";
import { ApiError } from "@/api/backend";
import { lacksProof } from "@/api/backend-context";
import { useCommit, usePush, useTakeBack, useTaskChanges } from "@/api/repository";
import type { TaskChanges } from "@/api/types";
import { CopyButton } from "@/components/conversation/copy-button";
import { ChangedFile, type Refused } from "@/components/diff/changed-file";
import { Exact } from "@/components/exact";
import { ProofNeeded } from "@/components/proof-needed";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/input";
import { Empty, ErrorNote, SectionTitle, Skeleton } from "@/components/ui/misc";
import { REVIEW } from "@/text/repository";

const short = (commit: string) => commit.slice(0, 10);

function Checks({ checks }: Pick<TaskChanges, "checks">) {
  return (
    <section aria-label={REVIEW.proof} className="space-y-3">
      <SectionTitle>{REVIEW.proof}</SectionTitle>
      {checks.length === 0 && <p className="text-sm text-muted">{REVIEW.noProof}</p>}
      <ul className="space-y-2">
        {checks.map(({ command, passed, current, exit_code }) => (
          <li key={JSON.stringify(command)} className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <code className="min-w-0 flex-1 basis-60 break-all text-xs">
              <Exact text={command.join(" ")} />
            </code>
            <Badge tone={!passed ? "unsupported" : current ? "supported" : "neutral"}>{!passed ? REVIEW.failed(exit_code) : current ? REVIEW.passed : REVIEW.old}</Badge>
            {!passed && !current && <Badge>{REVIEW.old}</Badge>}
          </li>
        ))}
      </ul>
    </section>
  );
}

function RefusalNote({ task, refused }: { task: string; refused: Refused }) {
  const back = useTakeBack(task);
  if (back.data) return <p role="status" className="text-sm">{back.data.outcome === "ended" ? REVIEW.tookBack : REVIEW.changedSince}</p>;
  return (
    <div className="space-y-2">
      <div className="flex flex-wrap items-center gap-3">
        <p role="status" className="min-w-0 break-all text-sm">{REVIEW.refused(refused.path)}</p>
        <Button size="sm" variant="outline" disabled={back.isPending} onClick={() => back.mutate(refused.action)}>
          {REVIEW.takeBack}
        </Button>
      </div>
      <ErrorNote error={back.error} />
    </div>
  );
}

function Commit({ changes, unproven }: { changes: TaskChanges; unproven: boolean }) {
  const commit = useCommit(changes.task_id);
  const [message, setMessage] = useState("");
  const submit = (e: FormEvent) => {
    e.preventDefault();
    commit.mutate({ content: changes.content, message: message.trim() }, { onSuccess: () => setMessage("") });
  };
  return (
    <form aria-label={REVIEW.commit} onSubmit={submit} className="space-y-3">
      <SectionTitle>{REVIEW.commit}</SectionTitle>
      <p className="break-all text-xs text-muted">{REVIEW.commitAbout(changes.branch)}</p>
      <Textarea aria-label={REVIEW.message} placeholder={REVIEW.message} rows={3} value={message} onChange={(e) => setMessage(e.target.value)} />
      <Button type="submit" disabled={!message.trim() || unproven || commit.isPending}>
        {REVIEW.commitNow}
      </Button>
      <ErrorNote error={commit.error} />
    </form>
  );
}

function Push({ changes, commit, address, unproven }: { changes: TaskChanges; commit: string; address: string; unproven: boolean }) {
  const push = usePush(changes.task_id);
  const [open, setOpen] = useState(false);
  const done = push.variables?.commit === commit ? push.data : undefined;
  if (done)
    return (
      <div className="space-y-2">
        <p role="status" className="break-all text-sm">{REVIEW.pushed(done.branch)}</p>
        {done.compare_page ? (
          <Button asChild variant="outline" size="sm">
            <a href={done.compare_page} target="_blank" rel="noreferrer"><GitPullRequest /> {REVIEW.openRequest}</a>
          </Button>
        ) : (
          <p className="text-xs text-muted">{REVIEW.openAtHost}</p>
        )}
      </div>
    );
  const change = (next: boolean) => {
    setOpen(next);
    if (!next) push.reset();
  };
  return (
    <AlertDialog.Root open={open} onOpenChange={change}>
      <AlertDialog.Trigger asChild>
        <Button variant="outline" disabled={unproven}><GitBranch /> {REVIEW.push}</Button>
      </AlertDialog.Trigger>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-40 bg-black/60" />
        <AlertDialog.Content className="fixed left-1/2 top-[8vh] z-50 max-h-[84vh] w-[min(520px,calc(100vw-32px))] -translate-x-1/2 space-y-3 overflow-y-auto border border-line-strong bg-bg p-5">
          <AlertDialog.Title className="text-base">{REVIEW.pushTitle}</AlertDialog.Title>
          <AlertDialog.Description className="text-sm text-muted">{REVIEW.pushAbout}</AlertDialog.Description>
          <dl className="grid gap-x-4 gap-y-1 text-xs sm:grid-cols-[auto_1fr]">
            <dt className="text-muted">{REVIEW.to}</dt>
            <dd className="break-all font-mono"><Exact text={address} /></dd>
            <dt className="text-muted">{REVIEW.branch}</dt>
            <dd className="break-all font-mono">{changes.branch}</dd>
            <dt className="text-muted">{REVIEW.what}</dt>
            <dd className="break-all font-mono">{short(commit)}</dd>
          </dl>
          <ErrorNote error={push.error} />
          <div className="flex flex-wrap justify-end gap-2">
            <AlertDialog.Cancel asChild>
              <Button variant="outline">{REVIEW.keep}</Button>
            </AlertDialog.Cancel>
            <Button disabled={push.isPending} onClick={() => push.mutate({ commit, address }, { onSuccess: () => setOpen(false) })}>
              {REVIEW.pushNow}
            </Button>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

function Commits({ changes, unproven }: { changes: TaskChanges; unproven: boolean }) {
  const newest = changes.commits[0];
  if (!newest) return null;
  const fetch = `git fetch "${changes.folder}" ${changes.branch}:${changes.branch}`;
  return (
    <section aria-label={REVIEW.commits} className="space-y-3">
      <SectionTitle>{REVIEW.commits}</SectionTitle>
      <ul className="space-y-1">
        {changes.commits.map(({ id, title }) => (
          <li key={id} className="break-words text-sm">
            <code className="mr-2 text-xs text-muted">{short(id)}</code>
            <Exact text={title} />
          </li>
        ))}
      </ul>
      {!changes.uncommitted && <p className="text-xs text-muted">{REVIEW.allCommitted}</p>}
      {changes.remote && !changes.running && <Push changes={changes} commit={newest.id} address={changes.remote} unproven={unproven} />}
      {!changes.remote && (
        <div className="space-y-2">
          <p className="text-xs text-muted">{REVIEW.noRemote}</p>
          <code className="block break-all border border-line p-2 text-xs">{fetch}</code>
          <CopyButton text={fetch} />
        </div>
      )}
    </section>
  );
}

function Review({ changes }: { changes: TaskChanges }) {
  const [refused, setRefused] = useState<Refused>();
  const unproven = lacksProof();
  return (
    <>
      <Link to="/projects/$id/code" params={{ id: changes.project_id }} className="inline-flex items-center gap-2 text-xs text-muted hover:text-fg">
        <ArrowLeft className="size-3.5" /> {REVIEW.back}
      </Link>
      <header className="space-y-3 border-b border-line-strong pb-4">
        <h1 className="text-2xl font-light tracking-tight">{REVIEW.title}</h1>
        <dl className="grid gap-x-4 gap-y-1 text-xs sm:grid-cols-[auto_1fr]">
          <dt className="text-muted">{REVIEW.branch}</dt>
          <dd className="break-all font-mono">{changes.branch}</dd>
          <dt className="text-muted">{REVIEW.base}</dt>
          <dd className="break-all font-mono">{REVIEW.baseIs(short(changes.base_commit), changes.main_branch)}</dd>
          <dt className="text-muted">{REVIEW.folder}</dt>
          <dd className="break-all font-mono">{changes.folder}</dd>
        </dl>
      </header>
      {changes.running && <p role="status" className="text-sm">{REVIEW.running}</p>}
      {unproven && !changes.running && <ProofNeeded />}
      <Checks checks={changes.checks} />
      <section aria-label={REVIEW.files} className="space-y-3">
        <SectionTitle>{REVIEW.files}</SectionTitle>
        {refused && <RefusalNote key={refused.action} task={changes.task_id} refused={refused} />}
        {changes.files.length === 0 && <p className="text-sm text-muted">{REVIEW.noFiles}</p>}
        <ul className="border-t border-line">
          {changes.files.map((file) => (
            <ChangedFile key={file.path} changes={changes} file={file} unproven={unproven} onRefused={setRefused} />
          ))}
        </ul>
      </section>
      {changes.left_out.length > 0 && (
        <section aria-label={REVIEW.leftOut} className="space-y-2">
          <SectionTitle>{REVIEW.leftOut}</SectionTitle>
          <p className="text-xs text-muted">{REVIEW.leftOutAbout}</p>
          <ul className="space-y-0.5 break-all font-mono text-xs">
            {changes.left_out.map((path) => (
              <li key={path}><Exact text={path} /></li>
            ))}
          </ul>
        </section>
      )}
      {changes.uncommitted && !changes.running && <Commit changes={changes} unproven={unproven} />}
      <Commits changes={changes} unproven={unproven} />
    </>
  );
}

function ReviewPage({ id }: { id: string }) {
  const { data, error, isPending } = useTaskChanges(id);
  const missing = error instanceof ApiError && error.status === 404;
  return (
    <div className="mx-auto max-w-[1120px] space-y-8 px-4 py-6 sm:px-6">
      {missing ? (
        <Empty icon={<GitBranch />} title={REVIEW.missingTitle}>{REVIEW.missing}</Empty>
      ) : (
        <>
          <ErrorNote error={error} />
          {data ? <Review changes={data} /> : isPending && <Skeleton className="h-72" />}
        </>
      )}
    </div>
  );
}

export default function TaskReviewScreen() {
  const { id = "" } = useParams({ strict: false });
  return <ReviewPage key={id} id={id} />;
}
