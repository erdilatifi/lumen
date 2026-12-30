import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Trash2 } from "lucide-react";
import { AlertDialog } from "radix-ui";
import { useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { keys } from "@/api/queries";
import type { ErasePreview, ProjectErased } from "@/api/types";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import { ERASE_PROJECT_TEXT } from "@/text/erase-project";
import { ERASE_PROJECT_WORDS } from "@/text/erase-project";

function counted(count: number, one: string) {
  return `${count} ${one}${count === 1 ? "" : "s"}`;
}

function Lines({ label, lines }: { label: string; lines: string[] }) {
  if (lines.length === 0) return null;
  return (
    <ul aria-label={label} className="space-y-1 text-xs text-muted wrap-anywhere">
      {lines.map((line) => (
        <li key={line}>{line}</li>
      ))}
    </ul>
  );
}

function Confirm({ id, preview, onErased }: { id: string; preview: ErasePreview; onErased: (done: ProjectErased) => void }) {
  const [typed, setTyped] = useState("");
  const [left, setLeft] = useState<string[]>([]);
  const client = useQueryClient();
  const erase = useMutation({
    mutationFn: () =>
      backend().eraseProject(id, {
        name: typed,
        seen: preview.seen,
        collections: preview.collections.map((c) => c.id).filter((c) => !left.includes(c)),
      }),
    onSuccess: onErased,
    onError: () => client.invalidateQueries({ queryKey: ["erase-preview", id] }),
  });
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (typed === preview.name && !erase.isPending) erase.mutate();
  };
  return (
    <form onSubmit={submit} className="mt-3 space-y-3">
      <p className="text-sm">
        {[
          counted(preview.conversations, "conversation"),
          counted(preview.outputs, "result"),
          counted(preview.facts, "fact"),
          counted(preview.actions, "action"),
        ].join(", ")}
      </p>
      {preview.collections.length > 0 && (
        <fieldset className="space-y-1.5">
          <legend className="text-xs text-muted">{ERASE_PROJECT_TEXT.collectionsUsedOnlyBy}</legend>
          {preview.collections.map((c) => (
            <label key={c.id} className="flex items-baseline gap-2 text-sm">
              <input
                type="checkbox"
                checked={!left.includes(c.id)}
                onChange={(e) => setLeft(e.target.checked ? left.filter((kept) => kept !== c.id) : [...left, c.id])}
              />
              <span className="wrap-anywhere">{c.name}</span>
              <span className="text-xs text-muted">{counted(c.documents, "file")}</span>
            </label>
          ))}
        </fieldset>
      )}
      <Lines
        label={ERASE_PROJECT_TEXT.collectionsThatStay}
        lines={preview.used_elsewhere.map((c) =>
          c.only_by_deleted_projects
            ? ERASE_PROJECT_WORDS.staysADeletedProject(c.name)
            : ERASE_PROJECT_WORDS.staysAnotherProjectUses(c.name),
        )}
      />
      <Lines label={ERASE_PROJECT_TEXT.foldersLeftAlone} lines={preview.folders.map((folder) => ERASE_PROJECT_WORDS.yourFilesInAre(folder))} />
      <Lines label={ERASE_PROJECT_TEXT.whatMayStillHold} lines={preview.kept} />
      <label className="grid gap-1.5 text-xs text-muted">
        {ERASE_PROJECT_TEXT.typeTheProjectName}
        <Input value={typed} onChange={(e) => setTyped(e.target.value)} autoComplete="off" />
      </label>
      <ErrorNote error={erase.error} />
      <div className="flex flex-wrap justify-end gap-2">
        <AlertDialog.Cancel asChild>
          <Button variant="outline">{ERASE_PROJECT_TEXT.keepTheProject}</Button>
        </AlertDialog.Cancel>
        <Button type="submit" disabled={typed !== preview.name || erase.isPending}>
          {ERASE_PROJECT_TEXT.eraseForGood}
        </Button>
      </div>
    </form>
  );
}

function Erased({ done, onClose }: { done: ProjectErased; onClose: () => void }) {
  return (
    <div className="mt-3 space-y-3">
      <p role="status" className="text-sm">
        {done.finished ? ERASE_PROJECT_TEXT.theProjectIsErased : ERASE_PROJECT_TEXT.theProjectIsNot}
      </p>
      <Lines label={ERASE_PROJECT_TEXT.whatMayStillHold} lines={done.kept} />
      <Lines label={ERASE_PROJECT_TEXT.sharedRecordsToWithdraw} lines={done.shared_records.map((record) => ERASE_PROJECT_WORDS.sharedRecordCanBe(record))} />
      <div className="flex justify-end">
        <Button onClick={onClose}>{ERASE_PROJECT_TEXT.done}</Button>
      </div>
    </div>
  );
}

export function EraseProject({ id, name, onGone }: { id: string; name: string; onGone: () => void }) {
  const [open, setOpen] = useState(false);
  const [done, setDone] = useState<ProjectErased>();
  const preview = useQuery({
    queryKey: ["erase-preview", id],
    queryFn: () => backend().erasePreview(id),
    enabled: open && !done,
    gcTime: 0,
    retry: false,
  });
  const change = (next: boolean) => {
    setOpen(next);
    if (next || !done) return;
    setDone(undefined);
    onGone();
  };
  return (
    <AlertDialog.Root open={open} onOpenChange={change}>
      <AlertDialog.Trigger asChild>
        <Button variant="outline" size="sm" aria-label={ERASE_PROJECT_TEXT.eraseNamed(name)}>
          <Trash2 />{" "}{ERASE_PROJECT_TEXT.erase}
        </Button>
      </AlertDialog.Trigger>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-40 bg-black/60" />
        <AlertDialog.Content className="fixed left-1/2 top-[8vh] z-50 max-h-[84vh] w-[min(520px,calc(100vw-32px))] -translate-x-1/2 overflow-y-auto border border-line-strong bg-bg p-5">
          <AlertDialog.Title className="text-base wrap-anywhere">{ERASE_PROJECT_TEXT.eraseNamed(name)}</AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-sm text-muted">
            {ERASE_PROJECT_TEXT.theTextOfThis}
          </AlertDialog.Description>
          {done ? (
            <Erased done={done} onClose={() => change(false)} />
          ) : preview.data ? (
            <Confirm key={preview.data.seen} id={id} preview={preview.data} onErased={setDone} />
          ) : (
            <div className="mt-3 space-y-3">
              {preview.isPending ? <Skeleton className="h-24" /> : <ErrorNote error={preview.error} />}
              <div className="flex justify-end">
                <AlertDialog.Cancel asChild>
                  <Button variant="outline">{ERASE_PROJECT_TEXT.close}</Button>
                </AlertDialog.Cancel>
              </div>
            </div>
          )}
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

export function DeletedProjects() {
  const client = useQueryClient();
  const deleted = useQuery({ queryKey: keys.deletedProjects, queryFn: () => backend().deletedProjects(), retry: false });
  if (!deleted.data?.length) return null;
  return (
    <section aria-labelledby="deleted-projects" className="space-y-3">
      <h2 id="deleted-projects" className="text-xs uppercase tracking-wide text-muted">{ERASE_PROJECT_TEXT.deletedTextStillStored}</h2>
      <ul aria-label={ERASE_PROJECT_TEXT.deletedProjects} className="border-t border-line">
        {deleted.data.map((p) => (
          <li key={p.id} className="flex items-center gap-3 border-b border-line py-2.5">
            <span className="min-w-0 flex-1 truncate text-sm">{p.name}</span>
            <EraseProject id={p.id} name={p.name} onGone={() => client.invalidateQueries({ queryKey: keys.deletedProjects })} />
          </li>
        ))}
      </ul>
    </section>
  );
}
