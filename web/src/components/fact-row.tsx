import { useMutation, useQueryClient } from "@tanstack/react-query";
import { AlertDialog } from "radix-ui";
import { useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { refreshChats } from "@/api/conversations";
import { useRefreshFacts } from "@/api/queries";
import type { CorrectFact, Fact, Project } from "@/api/types";
import { Button } from "@/components/ui/button";
import { Select, Textarea } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { buttonId, factProblem, KINDS, label, LEVELS, ORIGINS, shortName, STATEMENT_LIMIT, STATUSES } from "@/lib/facts";
import { timeAgo } from "@/lib/utils";
import { FACT_ROW_TEXT } from "@/text/fact-row";
import { FACT_ROW_WORDS } from "@/text/fact-row";

export function KindOptions() {
  return Object.entries(KINDS).map(([value, name]) => <option key={value} value={value}>{name}</option>);
}

function ChangeFact({ fact, projects, onClose }: { fact: Fact; projects: Project[]; onClose: () => void }) {
  const refresh = useRefreshFacts();
  const [statement, setStatement] = useState(fact.statement);
  const [kind, setKind] = useState(fact.kind);
  const [project, setProject] = useState(fact.project_id ?? "");
  const changes: CorrectFact = {
    ...(statement.trim() === fact.statement ? {} : { statement: statement.trim() }),
    ...(kind === fact.kind ? {} : { kind }),
    ...(project === (fact.project_id ?? "") ? {} : { project_id: project || null }),
  };
  const save = useMutation({
    mutationFn: () => backend().correctFact(fact.id, changes),
    onSuccess: async () => {
      onClose();
      await refresh();
    },
  });
  const ready = statement.trim() !== "" && Object.keys(changes).length > 0;
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (ready && !save.isPending) save.mutate();
  };
  return (
    <form aria-label={FACT_ROW_TEXT.changeNamed(shortName(fact.statement))} onSubmit={submit} className="mt-3 space-y-3">
      <label className={label}>
        {FACT_ROW_TEXT.text}
        <Textarea autoFocus value={statement} onChange={(e) => setStatement(e.target.value)} maxLength={STATEMENT_LIMIT} rows={3} />
      </label>
      <div className="grid gap-3 sm:grid-cols-2">
        <label className={label}>
          {FACT_ROW_TEXT.kind}
          <Select value={kind} onChange={(e) => setKind(e.target.value as Fact["kind"])}>
            <KindOptions />
          </Select>
        </label>
        <label className={label}>
          {FACT_ROW_TEXT.countsIn}
          <Select value={project} onChange={(e) => setProject(e.target.value)}>
            <option value="">{FACT_ROW_TEXT.everywhere}</option>
            {projects.filter((p) => p.status === "active" || p.id === fact.project_id).map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </Select>
        </label>
      </div>
      <p className="text-xs text-muted">{FACT_ROW_TEXT.newTextCountsAs}</p>
      <ErrorNote error={factProblem(save.error)} />
      <div className="flex gap-2">
        <Button type="submit" size="sm" disabled={!ready || save.isPending}>{FACT_ROW_TEXT.save}</Button>
        <Button type="button" size="sm" variant="ghost" onClick={onClose}>{FACT_ROW_TEXT.cancel}</Button>
      </div>
    </form>
  );
}

export function FactRow({ fact, projects, onForget, onDone }: { fact: Fact; projects: Project[]; onForget: () => void; onDone: () => void }) {
  const refresh = useRefreshFacts();
  const [changing, setChanging] = useState(false);
  const keep = useMutation({
    mutationFn: () => (fact.status === "expired" ? backend().correctFact(fact.id, { expires_at: null }) : backend().confirmFact(fact.id)),
    onSuccess: () => {
      onDone();
      return refresh();
    },
  });
  const name = shortName(fact.statement);
  const place = fact.project_id ? (projects.find((p) => p.id === fact.project_id)?.name ?? "A project") : "Everywhere";
  const close = () => {
    setChanging(false);
    onDone();
  };
  return (
    <li className="border-b border-line px-3 py-3">
      <div className="flex flex-wrap items-start gap-x-4 gap-y-2">
        <div className="min-w-0 flex-1 basis-64">
          <p className="text-[0.9375rem] whitespace-pre-wrap wrap-anywhere">{fact.statement}</p>
          <p className="mt-1 text-xs text-muted">
            {[...(fact.status === "active" ? [] : [STATUSES[fact.status]]), LEVELS[fact.level], KINDS[fact.kind], place, `From: ${ORIGINS[fact.origin].toLowerCase()}`, ...(fact.local_only ? [FACT_ROW_WORDS.staysOnThisComputer] : []), timeAgo(fact.updated_at)].join(" · ")}
          </p>
        </div>
        <div className="flex">
          {fact.status === "active" && fact.level < 2 && (
            <Button size="sm" variant="outline" aria-label={FACT_ROW_TEXT.confirmNamed(name)} disabled={keep.isPending} onClick={() => keep.mutate()}>{FACT_ROW_TEXT.confirm}</Button>
          )}
          {fact.status === "expired" && (
            <Button size="sm" variant="outline" aria-label={FACT_ROW_TEXT.againNamed(name)} disabled={keep.isPending} onClick={() => keep.mutate()}>{FACT_ROW_TEXT.useAgain}</Button>
          )}
          {(fact.status === "active" || fact.status === "expired") && (
            <Button id={buttonId("change", fact.id)} size="sm" variant="ghost" aria-label={FACT_ROW_TEXT.changeNamed(name)} aria-expanded={changing} onClick={() => (changing ? close() : setChanging(true))}>{FACT_ROW_TEXT.change}</Button>
          )}
          <Button id={buttonId("forget", fact.id)} size="sm" variant="ghost" aria-label={FACT_ROW_TEXT.forgetNamed(name)} onClick={onForget}>{FACT_ROW_TEXT.forget}</Button>
        </div>
      </div>
      <ErrorNote error={factProblem(keep.error)} />
      {changing && <ChangeFact fact={fact} projects={projects} onClose={close} />}
    </li>
  );
}

export function ForgetDialog({ fact, onClose, onForgotten, onClosed }: { fact: Fact; onClose: () => void; onForgotten: (cleaned: boolean, answers: number) => void; onClosed: () => void }) {
  const refresh = useRefreshFacts();
  const client = useQueryClient();
  const forget = useMutation({
    mutationFn: () => backend().forgetFact(fact.id),
    onSuccess: async ({ log_cleaned, answers }) => {
      await Promise.all([refresh(), refreshChats(client)]);
      onForgotten(log_cleaned, answers);
    },
  });
  return (
    <AlertDialog.Root open onOpenChange={(open) => !open && !forget.isPending && onClose()}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-40 bg-black/60" />
        <AlertDialog.Content
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            onClosed();
          }}
          className="fixed left-1/2 top-[20vh] z-50 w-[min(460px,calc(100vw-32px))] -translate-x-1/2 border border-line-strong bg-bg p-5"
        >
          <AlertDialog.Title className="text-base">{FACT_ROW_TEXT.forgetThis}</AlertDialog.Title>
          <p className="mt-2 max-h-40 overflow-y-auto border-l border-line-strong pl-3 text-sm wrap-anywhere">{fact.statement}</p>
          <AlertDialog.Description className="mt-3 text-sm text-muted">
            {FACT_ROW_TEXT.removedForGood([...fact.statement].length < 8 ? FACT_ROW_TEXT.itIsSoShort : FACT_ROW_TEXT.itsWordsAreTaken)}
          </AlertDialog.Description>
          <ErrorNote error={factProblem(forget.error)} />
          <div className="mt-5 flex flex-wrap justify-end gap-2">
            <AlertDialog.Cancel asChild>
              <Button variant="outline">{FACT_ROW_TEXT.keepIt}</Button>
            </AlertDialog.Cancel>
            <Button variant="danger" disabled={forget.isPending} onClick={() => forget.mutate()}>{FACT_ROW_TEXT.forget}</Button>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}
