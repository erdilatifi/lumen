import { Link } from "@tanstack/react-router";
import { Trash2 } from "lucide-react";
import { AlertDialog } from "radix-ui";
import { useState } from "react";
import { useRemoveTaskCopy, useTaskCopies } from "@/api/agent";
import { lacksProof } from "@/api/backend-context";
import type { TaskCopy, TaskCopyRemoval } from "@/api/types";
import { KeyForm } from "@/components/key-prompt";
import { Button } from "@/components/ui/button";
import { ErrorNote, SectionTitle } from "@/components/ui/misc";
import { fileSize, timeAgo } from "@/lib/utils";
import { REVIEW } from "@/text/repository";

const LOST: { key: "changed" | "ignored" | "hidden" | "commits"; label: string }[] = [
  { key: "changed", label: "Changed files" },
  { key: "ignored", label: "Files git ignores" },
  { key: "hidden", label: "Files hidden from git" },
  { key: "commits", label: "Commits you do not have" },
];

function Work({ kept }: { kept: TaskCopyRemoval }) {
  return (
    <div className="max-h-[40vh] space-y-3 overflow-y-auto">
      {LOST.filter(({ key }) => kept[key].length > 0).map(({ key, label }) => (
        <div key={key} className="space-y-1">
          <p className="text-xs text-muted">{label}</p>
          <ul aria-label={label} className="space-y-0.5 font-mono text-xs break-all">
            {kept[key].map((name) => (
              <li key={name}>{name}</li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}

function Copy({ project, copy }: { project: string; copy: TaskCopy }) {
  const [open, setOpen] = useState(false);
  const remove = useRemoveTaskCopy(project, copy.task_id);
  const kept = remove.data?.removed === false ? remove.data : undefined;
  const unproven = !!kept && lacksProof();
  const change = (next: boolean) => {
    setOpen(next);
    if (!next) remove.reset();
  };
  const started = copy.created_at ? timeAgo(copy.created_at) : copy.branch;
  return (
    <li className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-line py-2">
      <span className="min-w-0 flex-1 break-all text-sm">Task from {started}</span>
      <span className="tabular text-xs text-muted">{fileSize(copy.bytes)}</span>
      <Button asChild size="sm" variant="ghost">
        <Link to="/tasks/$id/changes" params={{ id: copy.task_id }}>{REVIEW.open}</Link>
      </Button>
      {copy.running ? (
        <span className="text-xs text-muted">running</span>
      ) : (
        <AlertDialog.Root open={open} onOpenChange={change}>
          <AlertDialog.Trigger asChild>
            <Button size="sm" variant="ghost" aria-label={`Remove the copy of the task from ${started}`}>
              <Trash2 /> Remove
            </Button>
          </AlertDialog.Trigger>
          <AlertDialog.Portal>
            <AlertDialog.Overlay className="fixed inset-0 z-40 bg-black/60" />
            <AlertDialog.Content className="fixed left-1/2 top-[8vh] z-50 max-h-[84vh] w-[min(520px,calc(100vw-32px))] -translate-x-1/2 space-y-3 overflow-y-auto border border-line-strong bg-bg p-5">
              <AlertDialog.Title className="text-base">{kept ? "This copy holds work that is nowhere else" : "Remove this working copy?"}</AlertDialog.Title>
              <AlertDialog.Description className="text-sm text-muted">
                {kept ? "Nothing was removed. If you remove it now, this work is lost for good." : "Lumen first looks for work that is only in this copy. Your own checkout is not touched."}
              </AlertDialog.Description>
              {kept && <Work kept={kept} />}
              {unproven && (
                <div className="space-y-2">
                  <p className="text-xs text-muted">
                    To remove work this browser needs a key. Run <code className="font-mono">lumen key create &lt;name&gt;</code> on the computer the server runs on and enter the key here.
                  </p>
                  <KeyForm />
                </div>
              )}
              <ErrorNote error={remove.error} />
              <div className="flex flex-wrap justify-end gap-2">
                <AlertDialog.Cancel asChild>
                  <Button variant="outline">Keep it</Button>
                </AlertDialog.Cancel>
                <Button disabled={remove.isPending || unproven} onClick={() => remove.mutate(!!kept, { onSuccess: (done) => done.removed && setOpen(false) })}>
                  {kept ? "Remove it and this work" : "Remove"}
                </Button>
              </div>
            </AlertDialog.Content>
          </AlertDialog.Portal>
        </AlertDialog.Root>
      )}
    </li>
  );
}

export function TaskCopyList({ project }: { project: string }) {
  const copies = useTaskCopies(project);
  if (!copies.data?.copies.length) return null;
  return (
    <section aria-labelledby="task-copies" className="space-y-3">
      <SectionTitle>
        <span id="task-copies">Working copies</span>
      </SectionTitle>
      <p className="text-xs text-muted">Each task on a repository works in a copy of its own. Together they use {fileSize(copies.data.bytes)} on this computer.</p>
      <ul aria-label="Working copies of this project" className="border-t border-line">
        {copies.data.copies.map((copy) => (
          <Copy key={copy.task_id} project={project} copy={copy} />
        ))}
      </ul>
    </section>
  );
}
