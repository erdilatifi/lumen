import { Download, History, Pencil, Printer, Sparkles, Trash2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useMutation } from "@tanstack/react-query";
import { backend } from "@/api/backend-context";
import { ApiError } from "@/api/backend";
import { useAddVersion, useDeleteOutput, useOutput } from "@/api/outputs";
import type { OutputText } from "@/api/types";
import { CopyButton } from "@/components/conversation/copy-button";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/input";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import { changeRequest, download, KIND_LABEL, madeBy, ticked } from "@/lib/output";
import { OutputBody } from "./body";
import { Versions } from "./versions";

export const TICK_WAIT_MS = 800;

const MOVED = "This result changed while you were working. The newest text is shown now.";

function Sources({ shown }: { shown: OutputText }) {
  if (!shown.sources.length) return null;
  return (
    <section aria-label="Sources" className="space-y-1">
      <h3 className="label-mono">Sources</h3>
      <ul className="text-xs text-muted">
        {shown.sources.map((s) => <li key={s.tag}>{s.tag} {s.name ?? "this source is no longer known"}</li>)}
      </ul>
    </section>
  );
}

function useTicks(shown: OutputText | undefined, add: ReturnType<typeof useAddVersion>) {
  const [draft, setDraft] = useState<string>();
  const waiting = useRef<string | undefined>(undefined);
  const base = useRef("");
  const sending = useRef(Promise.resolve());
  const timer = useRef<number | undefined>(undefined);
  const send = useRef(add.mutateAsync);
  useEffect(() => {
    send.current = add.mutateAsync;
  });
  const flush = useCallback(() => {
    window.clearTimeout(timer.current);
    sending.current = sending.current.then(async () => {
      const content = waiting.current;
      if (content === undefined) return;
      waiting.current = undefined;
      try {
        base.current = (await send.current({ content, after: base.current })).version.id;
      } catch {
        waiting.current = undefined;
      }
      if (waiting.current === undefined) setDraft(undefined);
    });
  }, []);
  useEffect(() => flush, [flush]);
  const tick = (line: number, done: boolean) => {
    if (!shown) return;
    if (draft === undefined) base.current = shown.version.id;
    const content = ticked(draft ?? shown.content, line, done);
    setDraft(content);
    waiting.current = content;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, TICK_WAIT_MS);
  };
  return { content: draft ?? shown?.content ?? "", tick, unsaved: draft !== undefined };
}

type Edit = { text: string; after: string };

const unsavedEdits = new Map<string, Edit>();

function useEdit(id: string) {
  const [editing, setEditing] = useState(() => unsavedEdits.get(id));
  const keep = (next: Edit | undefined) => {
    if (next) unsavedEdits.set(id, next);
    else unsavedEdits.delete(id);
    setEditing(next);
  };
  return [editing, keep] as const;
}

export function OutputPanel({ id, readOnly, onAsk, onGone }: { id: string; readOnly?: boolean; onAsk?: (question: string) => void; onGone: () => void }) {
  const found = useOutput(id);
  const shown = found.data;
  const add = useAddVersion(id);
  const remove = useDeleteOutput();
  const ticks = useTicks(shown, add);
  const [editing, setEditing] = useEdit(id);
  const [history, setHistory] = useState(false);
  const [asking, setAsking] = useState<string>();
  const [tooLong, setTooLong] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const exported = useMutation({
    mutationFn: async (format: "markdown" | "word" | "csv") => download(shown!.output.title, format, await backend().exportOutput(id, format)),
  });

  if (found.error) return <div className="p-4"><ErrorNote error={found.error} /></div>;
  if (!shown) return <div className="p-4"><Skeleton className="h-48" /></div>;

  const { output, version, notice } = shown;
  const moved = add.error instanceof ApiError && add.error.status === 409;
  const save = () => {
    if (!editing) return;
    add.mutate({ content: editing.text, after: editing.after }, { onSuccess: () => setEditing(undefined) });
  };
  const ask = () => {
    const question = changeRequest(asking ?? "", output.title, ticks.content);
    if (!question) return setTooLong(true);
    setAsking(undefined);
    onAsk?.(question);
  };

  return (
    <article aria-label={output.title} className="space-y-4 p-4">
      <header className="space-y-1">
        <h2 className="text-lg font-medium wrap-anywhere">{output.title}</h2>
        <p className="text-xs text-muted">{KIND_LABEL[output.kind]} · version {version.number} by {madeBy(version)}</p>
        {notice && <p role="note" className="border-l-2 border-dashed border-line-strong pl-3 text-xs">{notice}</p>}
      </header>
      <div className="-ml-2.5 flex flex-wrap items-center gap-y-1">
        {!readOnly && !editing && (
          <Button size="sm" variant="ghost" disabled={ticks.unsaved} onClick={() => (add.reset(), setEditing({ text: ticks.content, after: version.id }))}><Pencil /> Edit</Button>
        )}
        {!readOnly && onAsk && !editing && (
          <Button size="sm" variant="ghost" aria-expanded={asking !== undefined} onClick={() => (setTooLong(false), setAsking(asking === undefined ? "" : undefined))}><Sparkles /> Ask Lumen to change this</Button>
        )}
        <Button size="sm" variant="ghost" aria-expanded={history} onClick={() => setHistory(!history)}><History /> Versions</Button>
        <CopyButton text={ticks.content} />
        <Button size="sm" variant="ghost" disabled={exported.isPending || ticks.unsaved} onClick={() => exported.mutate("markdown")}><Download /> Markdown</Button>
        <Button size="sm" variant="ghost" disabled={exported.isPending || ticks.unsaved} onClick={() => exported.mutate("word")}><Download /> Word</Button>
        {(output.kind === "table" || output.kind === "checklist") && (
          <Button size="sm" variant="ghost" disabled={exported.isPending || ticks.unsaved} onClick={() => exported.mutate("csv")}><Download /> CSV</Button>
        )}
        <Button size="sm" variant="ghost" onClick={() => window.print()}><Printer /> Print</Button>
        {!readOnly && <Button size="sm" variant="ghost" onClick={() => setConfirming(true)}><Trash2 /> Delete</Button>}
      </div>
      {confirming && (
        <div role="group" aria-label="Delete this result?" className="flex flex-wrap items-center gap-2 border border-line-strong p-3 text-sm">
          <span className="min-w-0 flex-1">Delete this result and its versions?</span>
          <Button size="sm" variant="danger" disabled={remove.isPending} onClick={() => remove.mutate(id, { onSuccess: onGone })}>Delete result</Button>
          <Button size="sm" variant="ghost" autoFocus onClick={() => setConfirming(false)}>Keep it</Button>
        </div>
      )}
      {asking !== undefined && (
        <form className="space-y-2" onSubmit={(e) => (e.preventDefault(), asking.trim() && ask())}>
          <Textarea autoFocus aria-label="What should Lumen change?" rows={2} value={asking} onChange={(e) => (setTooLong(false), setAsking(e.target.value))} />
          <div className="flex flex-wrap items-center gap-2">
            <Button type="submit" size="sm" disabled={!asking.trim()}>Ask in this chat</Button>
            <span className="text-xs text-muted">Nothing changes here until you use the answer as a new version.</span>
          </div>
          {tooLong && <p role="alert" className="text-xs text-unsupported">This text is too long to send with your request. Nothing was sent.</p>}
        </form>
      )}
      <ErrorNote error={exported.error ?? remove.error ?? (moved ? undefined : add.error)} />
      {moved && <p role="alert" className="border-l-2 border-unsupported pl-3 text-sm">{MOVED}{editing ? " Your text is still in the box; copy what you need before you close it." : ""}</p>}
      {editing ? (
        <form className="space-y-2" onSubmit={(e) => (e.preventDefault(), save())}>
          <Textarea autoFocus aria-label="Text of the result" rows={16} className="font-mono text-xs" value={editing.text} onChange={(e) => setEditing({ ...editing, text: e.target.value })} />
          <div className="flex flex-wrap items-center gap-2">
            <Button type="submit" size="sm" disabled={add.isPending || moved}>Save as new version</Button>
            <Button type="button" size="sm" variant="ghost" onClick={() => (add.reset(), setEditing(undefined))}>Cancel</Button>
          </div>
        </form>
      ) : (
        <OutputBody kind={output.kind} content={ticks.content} onTick={readOnly ? undefined : ticks.tick} />
      )}
      <Sources shown={shown} />
      {history && <Versions id={id} current={output.current_version_id} readOnly={readOnly} />}
      {createPortal(
        <div className="print-sheet" aria-hidden>
          <h1>{output.title}</h1>
          {notice && <p>{notice}</p>}
          <OutputBody kind={output.kind} content={ticks.content} />
          <Sources shown={shown} />
        </div>,
        document.body,
      )}
    </article>
  );
}
