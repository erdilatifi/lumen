import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate, useSearch } from "@tanstack/react-router";
import { AlertDialog } from "radix-ui";
import { useState } from "react";
import { backend } from "@/api/backend-context";
import { keys, useLearned, useProjects } from "@/api/queries";
import type { Learned } from "@/api/types";
import { LearningAlarm } from "@/components/learning-alarm";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/input";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import { day } from "@/lib/utils";
import { LEARNED } from "@/text/learned";

function Reset({ onReset }: { onReset: () => void }) {
  return (
    <AlertDialog.Root>
      <AlertDialog.Trigger asChild>
        <Button size="sm" variant="outline">{LEARNED.reset}</Button>
      </AlertDialog.Trigger>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-40 bg-black/60" />
        <AlertDialog.Content className="fixed left-1/2 top-[8vh] z-50 max-h-[84vh] w-[min(520px,calc(100vw-32px))] -translate-x-1/2 overflow-y-auto border border-line-strong bg-bg p-5">
          <AlertDialog.Title className="text-base">{LEARNED.resetTitle}</AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-sm text-muted">{LEARNED.resetWhy}</AlertDialog.Description>
          <div className="mt-4 flex flex-wrap justify-end gap-2">
            <AlertDialog.Cancel asChild>
              <Button variant="outline">{LEARNED.keep}</Button>
            </AlertDialog.Cancel>
            <AlertDialog.Action asChild>
              <Button onClick={onReset}>{LEARNED.forget}</Button>
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

function Change({ change, onUndo, busy }: { change: Learned["changes"][number]; onUndo: () => void; busy: boolean }) {
  const percent = (share: number) => Math.round(share * 100);
  const happened = change.action === "promoted" ? LEARNED.promoted : change.by_lumen ? LEARNED.undoneByLumen : LEARNED.undone;
  return (
    <li className="space-y-1 border-t border-line py-3 text-sm">
      <p>{happened(day(change.at))}</p>
      {change.action === "promoted" && (
        <p className="text-muted">
          {LEARNED.why(percent(change.score_before), percent(change.score_after))}
          {change.comparisons != null && ` ${LEARNED.comparisons(change.comparisons)}`}
        </p>
      )}
      {change.can_undo && (
        <Button size="sm" variant="outline" disabled={busy} onClick={onUndo}>{LEARNED.undo}</Button>
      )}
    </li>
  );
}

function ProjectLearning({ id }: { id: string }) {
  const client = useQueryClient();
  const { data, error, isPending } = useLearned(id);
  const keep = (next: Learned) => client.setQueryData(keys.learned(id), next);
  const toggle = useMutation({ mutationFn: (enabled: boolean) => backend().setLearning(id, enabled), onSuccess: keep });
  const reset = useMutation({ mutationFn: () => backend().resetLearning(id), onSuccess: keep });
  const undo = useMutation({
    mutationFn: (order: string) => backend().undoRanking(id, order),
    onSettled: () => client.invalidateQueries({ queryKey: keys.learned(id) }),
  });

  if (isPending) return <Skeleton className="h-32" />;
  if (!data) return <ErrorNote error={error} />;
  const { signals, trial, changes, alarm } = data;
  return (
    <div className="space-y-3">
      {alarm && <LearningAlarm alarm={alarm} />}
      {!data.available && <p className="text-sm text-muted">{LEARNED.serverOff}</p>}
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={data.enabled} disabled={toggle.isPending} onChange={(e) => toggle.mutate(e.target.checked)} />
        {LEARNED.on}
      </label>
      {!data.enabled && <p className="text-sm text-muted">{LEARNED.off}</p>}
      <p className="text-xs text-muted">
        {signals.signals
          ? [LEARNED.signals(signals.signals, signals.more), LEARNED.strength(signals.strong, signals.medium, signals.weak), signals.latest != null && LEARNED.latest(day(signals.latest))].filter(Boolean).join(" · ")
          : LEARNED.noSignals}
      </p>
      {trial && <p className="text-sm">{LEARNED.trial(day(trial.since))}</p>}
      <ErrorNote error={toggle.error ?? reset.error ?? undo.error} />
      {changes.length ? (
        <ul aria-label={LEARNED.changes}>
          {changes.map((change) => <Change key={change.id} change={change} busy={undo.isPending} onUndo={() => undo.mutate(change.order_id)} />)}
        </ul>
      ) : (
        <p className="text-sm text-muted">{LEARNED.noChanges}</p>
      )}
      <Reset onReset={() => reset.mutate()} />
    </div>
  );
}

export function LearnedSection() {
  const projects = useProjects();
  const search = useSearch({ strict: false }) as { project?: string };
  const navigate = useNavigate();
  const [chosen, setChosen] = useState(search.project);
  const list = projects.data ?? [];
  const id = list.find((p) => p.id === chosen)?.id ?? list[0]?.id;
  const choose = (next: string) => {
    setChosen(next);
    void navigate({ to: "/memory", search: { project: next }, replace: true });
  };
  return (
    <section aria-labelledby="learned" className="space-y-3 border-t border-line-strong pt-6">
      <h2 id="learned" className="text-lg font-light">{LEARNED.title}</h2>
      <p className="text-sm text-muted">{LEARNED.caption}</p>
      {id ? (
        <>
          <label className="grid max-w-xs gap-1 text-xs text-muted">
            {LEARNED.project}
            <Select value={id} onChange={(e) => choose(e.target.value)}>
              {list.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
            </Select>
          </label>
          <ProjectLearning key={id} id={id} />
        </>
      ) : (
        !projects.isPending && <p className="text-sm text-muted">{LEARNED.noProjects}</p>
      )}
    </section>
  );
}
