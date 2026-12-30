import { ArrowLeft, Download, FileDiff, Pencil, Printer, RotateCcw, Sparkles, Square, Trash2 } from "lucide-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { createPortal, flushSync } from "react-dom";
import { backend } from "@/api/backend-context";
import { useChange, useDeleteOutput, useKeepResult, useNotes, useOutput, useVersions } from "@/api/outputs";
import type { OutputText, OutputVersion } from "@/api/types";
import { CopyButton } from "@/components/conversation/copy-button";
import { Button } from "@/components/ui/button";
import { Input, Select, Textarea } from "@/components/ui/input";
import { Empty, ErrorNote, Skeleton } from "@/components/ui/misc";
import { save } from "@/lib/chat-export";
import { checkNote, kindName, ticked } from "@/lib/markdown";
import { said } from "@/lib/said";
import { timeAgo } from "@/lib/utils";
import { Compare } from "./compare";
import { OutputBody } from "./output-text";
import { OUTPUT_VIEW_TEXT } from "@/text/output-view";
import { OUTPUT_VIEW_WORDS } from "@/text/output-view";

export const TICK_WAIT_MS = 800;

type Edit = { text: string; after: string };

const draftKey = (id: string) => ["output-draft", id];

function useDrafts() {
  const client = useQueryClient();
  return {
    get: (id: string) => client.getQueryData<Edit>(draftKey(id)),
    set: (id: string, edit: Edit) => {
      client.setQueryDefaults(draftKey(id), { gcTime: Infinity });
      client.setQueryData(draftKey(id), edit);
    },
    drop: (id: string) => client.removeQueries({ queryKey: draftKey(id) }),
  };
}

function PrintSheet({ children }: { children: ReactNode }) {
  const [printing, setPrinting] = useState(false);
  useEffect(() => {
    const before = () => flushSync(() => setPrinting(true));
    const after = () => setPrinting(false);
    window.addEventListener("beforeprint", before);
    window.addEventListener("afterprint", after);
    return () => {
      window.removeEventListener("beforeprint", before);
      window.removeEventListener("afterprint", after);
    };
  }, []);
  return printing ? createPortal(<div className="print-sheet" aria-hidden>{children}</div>, document.body) : null;
}

const focus = (heading: HTMLElement | null) => heading?.focus();

const writer = (version: OutputVersion) => (version.made_by === "model" ? "AI model" : "you");

const checkName: Record<OutputVersion["checked"], string> = { checked: "checked", partly_checked: "partly checked", not_checked: "not checked" };

function Editor({ shown, onDone }: { shown: OutputText; onDone: () => void }) {
  const drafts = useDrafts();
  const [edit, setEdit] = useState<Edit>(() => drafts.get(shown.output.id) ?? { text: shown.content, after: shown.version.id });
  const { text } = edit;
  const change = (value: string) => {
    const next = { ...edit, text: value };
    drafts.set(shown.output.id, next);
    setEdit(next);
  };
  const close = () => {
    drafts.drop(shown.output.id);
    onDone();
  };
  const saving = useChange((content: string) => backend().addOutputVersion(shown.output.id, edit.after, content), close);
  return (
    <form
      className="space-y-3"
      onSubmit={(e: FormEvent) => {
        e.preventDefault();
        saving.mutate(text);
      }}
    >
      <Textarea autoFocus aria-label={OUTPUT_VIEW_TEXT.textOfTheResult} value={text} onChange={(e) => change(e.target.value)} className="min-h-[50vh] resize-y font-mono text-[0.8125rem] leading-6" />
      <ErrorNote error={said(saving.error)} />
      <div className="flex flex-wrap items-center gap-2">
        <Button type="submit" size="sm" disabled={saving.isPending || text === shown.content || !text.trim()}>{OUTPUT_VIEW_TEXT.saveAsANew}</Button>
        <Button type="button" size="sm" variant="ghost" onClick={close}>{OUTPUT_VIEW_TEXT.cancel}</Button>
        <span className="text-xs text-faint">{OUTPUT_VIEW_TEXT.kept(shown.version.number)}</span>
      </div>
    </form>
  );
}

function AskForChange({ shown, onDone }: { shown: OutputText; onDone: (made: OutputText) => void }) {
  const [request, setRequest] = useState("");
  const controller = useRef<AbortController>(null);
  const changing = useChange(
    (wish: string) => {
      controller.current = new AbortController();
      return backend().reviseOutput(shown.output.id, shown.version.id, wish, controller.current.signal);
    },
    (made) => {
      setRequest("");
      onDone(made);
    },
  );
  return (
    <form
      aria-label={OUTPUT_VIEW_TEXT.askTheAiModel}
      className="space-y-2 border-t border-line pt-4"
      onSubmit={(e: FormEvent) => {
        e.preventDefault();
        if (request.trim()) changing.mutate(request.trim());
      }}
    >
      <label htmlFor="change" className="text-sm font-medium">{OUTPUT_VIEW_TEXT.askTheAiModel}</label>
      <div className="flex flex-wrap gap-2">
        <Input id="change" className="min-w-48 flex-1" maxLength={4000} placeholder={OUTPUT_VIEW_TEXT.makeTheSummaryShorter} value={request} disabled={changing.isPending} onChange={(e) => setRequest(e.target.value)} />
        {changing.isPending ? (
          <Button type="button" variant="subtle" onClick={() => controller.current?.abort()}><Square />{" "}{OUTPUT_VIEW_TEXT.stop}</Button>
        ) : (
          <Button type="submit" variant="outline" disabled={!request.trim()}><Sparkles />{" "}{OUTPUT_VIEW_TEXT.change}</Button>
        )}
      </div>
      <p role="status" className="text-xs text-muted">{changing.isPending ? OUTPUT_VIEW_TEXT.writingANewVersion : OUTPUT_VIEW_TEXT.itWritesANew}</p>
      <ErrorNote error={said(changing.error)} />
    </form>
  );
}

function Sources({ shown }: { shown: OutputText }) {
  if (!shown.sources?.length) return null;
  return (
    <section aria-label={OUTPUT_VIEW_TEXT.sources} className="space-y-1">
      <h2 className="label-mono">{OUTPUT_VIEW_TEXT.sources}</h2>
      <ul className="text-xs text-muted">
        {shown.sources.map((s, i) => <li key={i}>{`${s.tag} ${s.name ?? OUTPUT_VIEW_WORDS.thisSourceIsNo}`}</li>)}
      </ul>
    </section>
  );
}

function useTicks(shown: OutputText | undefined) {
  const [draft, setDraft] = useState<string>();
  const [failed, setFailed] = useState<Error>();
  const waiting = useRef<string>(undefined);
  const base = useRef("");
  const sending = useRef(Promise.resolve());
  const timer = useRef<number>(undefined);
  const keep = useKeepResult();
  const latest = useRef({ keep, id: shown?.output.id });
  useEffect(() => {
    latest.current = { keep, id: shown?.output.id };
  });
  const flush = useCallback(() => {
    window.clearTimeout(timer.current);
    sending.current = sending.current.then(async () => {
      const content = waiting.current;
      const { id } = latest.current;
      if (content === undefined || !id) return;
      waiting.current = undefined;
      try {
        const made = await backend().addOutputVersion(id, base.current, content);
        base.current = made.version.id;
        latest.current.keep(made);
      } catch (error) {
        waiting.current = undefined;
        setFailed(error as Error);
      }
      if (waiting.current === undefined) setDraft(undefined);
    });
  }, []);
  useEffect(() => flush, [flush]);
  const tick = (index: number, done: boolean) => {
    if (!shown) return;
    if (draft === undefined) base.current = shown.version.id;
    const content = ticked(draft ?? shown.content, index, done);
    setFailed(undefined);
    setDraft(content);
    waiting.current = content;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, TICK_WAIT_MS);
  };
  return { content: draft ?? shown?.content ?? "", tick, unsaved: draft !== undefined, failed };
}

function Exports({ shown, disabled }: { shown: OutputText; disabled: boolean }) {
  const exporting = useMutation({
    mutationFn: (format: "markdown" | "word" | "csv") => backend().exportOutput(shown.output.id, shown.version.id, format),
    onSuccess: ({ name, file }) => save(name, file),
  });
  const rows = shown.output.kind === "table" || shown.output.kind === "checklist";
  return (
    <>
      <Button size="sm" variant="ghost" disabled={disabled} onClick={() => exporting.mutate("markdown")}><Download />{" "}{OUTPUT_VIEW_TEXT.markdown}</Button>
      <Button size="sm" variant="ghost" disabled={disabled} onClick={() => exporting.mutate("word")}><Download />{" "}{OUTPUT_VIEW_TEXT.word}</Button>
      {rows && <Button size="sm" variant="ghost" disabled={disabled} onClick={() => exporting.mutate("csv")}><Download />{" "}{OUTPUT_VIEW_TEXT.csv}</Button>}
      <Button size="sm" variant="ghost" onClick={() => window.print()}><Printer />{" "}{OUTPUT_VIEW_TEXT.print}</Button>
      <ErrorNote error={said(exporting.error)} />
    </>
  );
}

function Remove({ id, onGone }: { id: string; onGone: () => void }) {
  const [sure, setSure] = useState(false);
  const removing = useDeleteOutput(onGone);
  if (!sure) return <Button size="sm" variant="ghost" onClick={() => setSure(true)}><Trash2 />{" "}{OUTPUT_VIEW_TEXT.delete}</Button>;
  return (
    <span className="flex flex-wrap items-center gap-1 text-xs">
      {OUTPUT_VIEW_TEXT.deleteThisResultAnd}
      <Button autoFocus size="sm" variant="danger" disabled={removing.isPending} onClick={() => removing.mutate(id)}>{OUTPUT_VIEW_TEXT.delete}</Button>
      <Button size="sm" variant="ghost" onClick={() => setSure(false)}>{OUTPUT_VIEW_TEXT.keep}</Button>
      <ErrorNote error={said(removing.error)} />
    </span>
  );
}

export function OutputView({ id, onBack, beside, readOnly }: { id: string; onBack: () => void; beside?: boolean; readOnly?: boolean }) {
  const [version, setVersion] = useState<string>();
  const drafts = useDrafts();
  const [wanted, setEditing] = useState(() => !!drafts.get(id));
  const editing = wanted && !readOnly;
  const [comparing, setComparing] = useState(false);
  const newest = useOutput(id);
  const found = useOutput(id, version);
  const versions = useVersions(id).data ?? [];
  const notes = useNotes(id);
  const shown = found.data;
  const ticks = useTicks(shown);
  const current = newest.data?.output.current_version_id;
  const show = (change: { version?: string; comparing?: boolean }) => {
    setVersion(change.version);
    setComparing(change.comparing ?? false);
    setEditing(false);
  };
  const restoring = useChange((earlier: string) => backend().restoreOutput(id, earlier), () => show({}));
  const back = beside ? null : <Button size="sm" variant="ghost" className="-ml-2.5" onClick={onBack}><ArrowLeft />{" "}{OUTPUT_VIEW_TEXT.home}</Button>;
  if (found.error) {
    return (
      <div className="space-y-4">
        {back}
        <Empty title={OUTPUT_VIEW_TEXT.thisResultIsNot}>{said(found.error)?.message}</Empty>
      </div>
    );
  }
  if (!shown) return <Skeleton className="h-72" />;
  const before = versions.find((v) => v.number === shown.version.number - 1);
  const latest = shown.version.id === current;
  return (
    <article aria-labelledby="result-title" className="space-y-5">
      {back}
      <header className="space-y-2">
        <h1 id="result-title" ref={focus} tabIndex={-1} className="outline-none break-words text-2xl font-semibold tracking-tight">{shown.output.title}</h1>
        <p className="text-xs text-muted">
          {OUTPUT_VIEW_TEXT.byline(kindName[shown.output.kind], shown.version.number, shown.version.made_by === "model" ? OUTPUT_VIEW_TEXT.theAiModel : OUTPUT_VIEW_TEXT.you, timeAgo(shown.version.created_at))}
        </p>
        <p className="text-xs font-medium">{checkNote(shown.version)}</p>
        {latest && notes.length > 0 && (
          <ul role="status" className="space-y-1 border-l border-line-strong pl-3 text-xs text-muted">
            {notes.map((note) => <li key={note}>{note}</li>)}
          </ul>
        )}
      </header>
      {!editing && (
        <div className="flex flex-wrap items-center gap-1 border-y border-line py-1.5">
          {versions.length > 1 && (
            <Select aria-label={OUTPUT_VIEW_TEXT.version} className="mr-1 h-7 w-auto text-xs" value={shown.version.id} onChange={(e) => show({ version: e.target.value === current ? undefined : e.target.value })}>
              {[...versions].reverse().map((v) => <option key={v.id} value={v.id}>{OUTPUT_VIEW_TEXT.versionOption(v.number, writer(v), checkName[v.checked])}</option>)}
            </Select>
          )}
          {before && (
            <Button size="sm" variant="ghost" aria-pressed={comparing} onClick={() => setComparing(!comparing)}><FileDiff /> {comparing ? OUTPUT_VIEW_TEXT.showTheText : OUTPUT_VIEW_TEXT.whatChanged}</Button>
          )}
          {latest && !readOnly && <Button size="sm" variant="ghost" disabled={ticks.unsaved} onClick={() => (setEditing(true), setComparing(false))}><Pencil />{" "}{OUTPUT_VIEW_TEXT.edit}</Button>}
          <CopyButton text={shown.output.kind === "code" ? ticks.content : `${ticks.content}\n\n${checkNote(shown.version)}`} />
          <Exports shown={shown} disabled={ticks.unsaved} />
          {!readOnly && <span className="ml-auto"><Remove id={id} onGone={onBack} /></span>}
        </div>
      )}
      {!latest && (
        <div className="flex flex-wrap items-center gap-3 text-sm">
          <span>{OUTPUT_VIEW_TEXT.thisIsAnEarlier}</span>
          <Button size="sm" variant="outline" disabled={restoring.isPending || readOnly} onClick={() => restoring.mutate(shown.version.id)}><RotateCcw />{" "}{OUTPUT_VIEW_TEXT.useThisVersionAgain}</Button>
        </div>
      )}
      {latest && comparing && before && (
        <div className="flex flex-wrap items-center gap-3 text-sm">
          <span>{OUTPUT_VIEW_TEXT.beforeKept(shown.version.made_by === "model" ? OUTPUT_VIEW_TEXT.theAiModelWrote : OUTPUT_VIEW_TEXT.youWroteThisVersion)}</span>
          <Button size="sm" variant="outline" disabled={restoring.isPending || readOnly} onClick={() => restoring.mutate(before.id)}><RotateCcw />{" "}{OUTPUT_VIEW_TEXT.goBack(before.number)}</Button>
          <Button size="sm" variant="ghost" onClick={() => setComparing(false)}>{OUTPUT_VIEW_TEXT.keepVersion(shown.version.number)}</Button>
        </div>
      )}
      <ErrorNote error={said(restoring.error ?? ticks.failed)} />
      {editing ? (
        <Editor shown={shown} onDone={() => setEditing(false)} />
      ) : comparing && before ? (
        <Compare id={id} from={before.id} to={shown.version.id} />
      ) : (
        <OutputBody kind={shown.output.kind} text={ticks.content} onTick={latest && !readOnly && shown.output.kind === "checklist" ? ticks.tick : undefined} />
      )}
      <Sources shown={shown} />
      <PrintSheet>
        <h1>{shown.output.title}</h1>
        <p>{checkNote(shown.version)}</p>
        <OutputBody kind={shown.output.kind} text={ticks.content} />
        <Sources shown={shown} />
      </PrintSheet>
      {latest && !editing && !readOnly && <AskForChange shown={shown} onDone={() => show({ comparing: true })} />}
    </article>
  );
}
