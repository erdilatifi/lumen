import { useMutation } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { ApiError } from "@/api/backend";
import { backend } from "@/api/backend-context";
import { useChange, useOutputs } from "@/api/outputs";
import type { CreateOutput, OutputKind, Preview } from "@/api/types";
import { Button } from "@/components/ui/button";
import { Input, Select } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { Sheet } from "@/components/ui/sheet";
import { kindName } from "@/lib/markdown";
import { TITLE_LIMIT, titleFrom } from "@/lib/output";
import { DEFAULT_PROJECT } from "@/lib/project";
import { said } from "@/lib/said";
import { ChangedLines } from "./compare";

const MOVED = "The result changed meanwhile. These are the differences from its newest text.";

function NewResult({ message, text, onSaved }: { message: string; text: string; onSaved: (id: string) => void }) {
  const [title, setTitle] = useState(() => titleFrom(text));
  const [kind, setKind] = useState<OutputKind>("document");
  const create = useChange((body: CreateOutput) => backend().createOutput(body), (saved) => onSaved(saved.output.id));
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (title.trim() && !create.isPending) create.mutate({ message_id: message, kind, title: title.trim() });
  };
  return (
    <form onSubmit={submit} className="space-y-3">
      <label className="grid gap-1.5 text-xs text-muted">
        Title
        <Input value={title} onChange={(e) => setTitle(e.target.value)} maxLength={TITLE_LIMIT} required autoComplete="off" />
      </label>
      <label className="grid gap-1.5 text-xs text-muted">
        Kind
        <Select value={kind} onChange={(e) => setKind(e.target.value as OutputKind)}>
          {Object.entries(kindName).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </Select>
      </label>
      <ErrorNote error={said(create.error)} />
      <Button type="submit" size="sm" disabled={!title.trim() || create.isPending}>Save result</Button>
    </form>
  );
}

function NewVersion({ message, project, onSaved }: { message: string; project?: string; onSaved: (id: string) => void }) {
  const results = useOutputs(project ?? DEFAULT_PROJECT);
  const [target, setTarget] = useState("");
  const [preview, setPreview] = useState<Preview>();
  const add = useChange((after: string) => backend().addAnswerVersion(target, after, message), (saved) => onSaved(saved.output.id));
  const look = useMutation({ mutationFn: (id: string) => backend().previewOutput(id, message), onSuccess: setPreview });
  const moved = add.error instanceof ApiError && add.error.status === 409;
  const choose = (id: string) => {
    setTarget(id);
    setPreview(undefined);
    add.reset();
    if (id) look.mutate(id);
  };
  const save = () => {
    if (!preview) return;
    add.mutate(preview.after, { onError: (error) => error instanceof ApiError && error.status === 409 && look.mutate(target) });
  };
  if (!results.data?.length) return <ErrorNote error={said(results.error)} />;
  return (
    <section aria-label="Use as a new version" className="space-y-3 border-t border-line pt-4">
      <label className="grid gap-1.5 text-xs text-muted">
        Or use it as a new version of
        <Select value={target} onChange={(e) => choose(e.target.value)}>
          <option value="">Choose a result</option>
          {results.data.map((o) => <option key={o.id} value={o.id}>{o.title}</option>)}
        </Select>
      </label>
      {moved && <p role="alert" className="text-xs">{MOVED}</p>}
      <ErrorNote error={said(look.error ?? (moved ? undefined : add.error))} />
      {preview && target && (
        <>
          <ChangedLines lines={preview.lines} />
          <div className="flex gap-2">
            <Button size="sm" disabled={add.isPending || look.isPending || preview.lines.every((l) => l.change === "same")} onClick={save}>Save as new version</Button>
            <Button size="sm" variant="ghost" onClick={() => choose("")}>Cancel</Button>
          </div>
        </>
      )}
    </section>
  );
}

export function SaveAnswer({ open, onOpenChange, message, text, project, onSaved }: { open: boolean; onOpenChange: (open: boolean) => void; message: string; text: string; project?: string; onSaved: (id: string) => void }) {
  const done = (id: string) => {
    onOpenChange(false);
    onSaved(id);
  };
  return (
    <Sheet open={open} onOpenChange={onOpenChange} side="center" title="Save as result" description="Keep this answer as a text you can edit and export" className="max-h-[76vh]">
      <div className="space-y-5 p-5">
        <NewResult message={message} text={text} onSaved={done} />
        <NewVersion message={message} project={project} onSaved={done} />
      </div>
    </Sheet>
  );
}
