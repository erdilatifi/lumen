import { useState } from "react";
import { useRefuse, useTaskFile } from "@/api/repository";
import type { TaskChanges, TaskFile } from "@/api/types";
import { FileDiff } from "@/components/diff/file-diff";
import { Exact } from "@/components/exact";
import { Button } from "@/components/ui/button";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import { REVIEW } from "@/text/repository";

export interface Refused {
  action: string;
  path: string;
}

interface ChangedFileProps {
  changes: TaskChanges;
  file: TaskFile;
  unproven: boolean;
  onRefused: (refused: Refused) => void;
}

function Parts({ changes, file, unproven, onRefused }: ChangedFileProps) {
  const shown = useTaskFile(changes.task_id, changes.content, file, true);
  const refuse = useRefuse(changes.task_id);
  const [chosen, setChosen] = useState<ReadonlySet<number>>(new Set());
  if (!shown.data) return shown.error ? <ErrorNote error={shown.error} /> : <Skeleton className="h-24" />;
  const { parts, cut, state } = shown.data;
  const decidable = file.can_be_refused && !changes.running;
  const byPart = decidable && !cut && file.change === "changed" && parts.length > 1;
  const choose = (part: number) => {
    const next = new Set(chosen);
    if (!next.delete(part)) next.add(part);
    setChosen(next);
  };
  const send = (only?: number[]) =>
    refuse.mutate({ path: file.path, state, parts: only }, { onSuccess: ({ action_id }) => onRefused({ action: action_id, path: file.path }) });
  return (
    <div className="space-y-3">
      {parts.length === 0 && <p className="text-xs text-muted">{REVIEW.noText}</p>}
      {cut && <p className="text-xs text-muted">{REVIEW.cut}</p>}
      <FileDiff parts={parts} chosen={chosen} onChoose={byPart ? choose : undefined} />
      {decidable && (
        <div className="flex flex-wrap gap-2">
          {chosen.size > 0 && (
            <Button size="sm" variant="danger" disabled={unproven || refuse.isPending} onClick={() => send([...chosen])}>
              {REVIEW.parts(chosen.size)}
            </Button>
          )}
          <Button size="sm" variant="outline" disabled={unproven || refuse.isPending} onClick={() => send()}>
            {REVIEW.whole}
          </Button>
        </div>
      )}
      <ErrorNote error={refuse.error} />
    </div>
  );
}

export function ChangedFile(props: ChangedFileProps) {
  const { file, changes } = props;
  const [open, setOpen] = useState(false);
  return (
    <li className="border-b border-line py-2">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex w-full flex-wrap items-center gap-x-3 gap-y-1 text-left hover:text-fg">
        <span className="min-w-0 flex-1 basis-60 break-all font-mono text-xs">
          <Exact text={file.path} />
        </span>
        <span className="text-xs text-muted">{REVIEW.kinds[file.change]}</span>
        {file.added_lines != null && file.removed_lines != null && (
          <span className="tabular font-mono text-xs" aria-label={REVIEW.counts(file.added_lines, file.removed_lines)}>
            <span className="text-supported">+{file.added_lines}</span> <span className="text-unsupported">-{file.removed_lines}</span>
          </span>
        )}
      </button>
      {open && (
        <div className="pt-3">
          <Parts key={changes.content} {...props} />
        </div>
      )}
    </li>
  );
}
