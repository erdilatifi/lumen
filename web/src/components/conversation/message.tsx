import { ChevronLeft, ChevronRight, FileOutput, Pencil, Quote, RotateCcw, ScrollText } from "lucide-react";
import { useRef, useState, type FormEvent, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { AnswerText } from "@/components/answer";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/input";
import { submitsQuestion } from "@/lib/ask-form";
import { answerText, blocks, CHECKED, isIncomplete, NOT_CHECKED, NOT_FOUND, pieces, provenance, provenanceNotes, questionText, unsearchedNote, usedFacts, type ChatMessage, type Step } from "@/lib/chat";
import { useApp } from "@/state/app";
import { CopyButton } from "./copy-button";
import { MessageSources } from "./sources";
import { UsedMemories } from "./used-memories";
import { MESSAGE_TEXT } from "@/text/message";

function Versions({ step, onChoose }: { step: Step; onChoose: (id: string) => void }) {
  const { versions, message } = step;
  if (versions.length < 2) return null;
  const at = versions.indexOf(message.id);
  const what = message.role === "user" ? "question" : "answer";
  return (
    <div role="group" aria-label={MESSAGE_TEXT.versionsOf(what)} className="flex items-center text-xs text-muted">
      <Button size="icon" variant="ghost" className="size-7" aria-label={MESSAGE_TEXT.earlier(what)} disabled={at === 0} onClick={() => onChoose(versions[at - 1]!)}><ChevronLeft /></Button>
      <span className="tabular font-mono text-[0.6875rem]">{MESSAGE_TEXT.position(at + 1, versions.length)}</span>
      <Button size="icon" variant="ghost" className="size-7" aria-label={MESSAGE_TEXT.later(what)} disabled={at === versions.length - 1} onClick={() => onChoose(versions[at + 1]!)}><ChevronRight /></Button>
    </div>
  );
}

function EditQuestion({ text, onAsk, onClose }: { text: string; onAsk: (text: string) => void; onClose: () => void }) {
  const [value, setValue] = useState(text);
  const submit = (e: { preventDefault: () => void }) => {
    e.preventDefault();
    if (value.trim()) onAsk(value.trim());
  };
  return (
    <form onSubmit={(e: FormEvent) => submit(e)} className="space-y-2">
      <Textarea
        autoFocus
        aria-label={MESSAGE_TEXT.editYourQuestion}
        value={value}
        rows={3}
        onChange={(e) => setValue(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            onClose();
          } else if (submitsQuestion(e)) submit(e);
        }}
      />
      <div className="flex flex-wrap items-center gap-2">
        <Button type="submit" size="sm" disabled={!value.trim()}>{MESSAGE_TEXT.askAgain}</Button>
        <Button type="button" size="sm" variant="ghost" onClick={onClose}>{MESSAGE_TEXT.cancel}</Button>
        <span className="text-xs text-faint">{MESSAGE_TEXT.theEarlierAnswerIs}</span>
      </div>
    </form>
  );
}

export function QuestionMessage({ step, busy, onChoose, onEdit }: { step: Step; busy: boolean; onChoose: (id: string) => void; onEdit: (text: string) => void }) {
  const [editing, setEditing] = useState(false);
  const edit = useRef<HTMLButtonElement>(null);
  const close = () => {
    flushSync(() => setEditing(false));
    edit.current?.focus();
  };
  const text = questionText(step.message);
  return (
    <article aria-label={MESSAGE_TEXT.yourQuestion} className="border-l border-fg pl-4">
      {editing ? (
        <EditQuestion text={text} onClose={close} onAsk={(t) => (setEditing(false), onEdit(t))} />
      ) : (
        <>
          <p className="whitespace-pre-wrap break-words text-[1.0625rem] leading-7">{text}</p>
          <div className="-ml-2.5 mt-1 flex flex-wrap items-center">
            <Button ref={edit} size="sm" variant="ghost" disabled={busy} onClick={() => setEditing(true)}><Pencil />{" "}{MESSAGE_TEXT.edit}</Button>
            <CopyButton text={text} />
            <Versions step={step} onChoose={onChoose} />
          </div>
        </>
      )}
    </article>
  );
}

function Written({ text, streaming, active, onCite }: { text: string; streaming: boolean; active: string | null; onCite: (tag: string) => void }) {
  const parts = pieces(text);
  return (
    <div className="space-y-3 break-words">
      {parts.map((p, i) =>
        "code" in p ? (
          <figure key={i} className="border border-line bg-surface">
            <figcaption className="flex items-center justify-between border-b border-line pl-3">
              <span className="font-mono text-[0.6875rem] text-faint">{p.language || "code"}</span>
              <CopyButton text={p.code} />
            </figcaption>
            <pre tabIndex={0} className="overflow-x-auto p-3 font-mono text-xs leading-5">{p.code}</pre>
          </figure>
        ) : (
          <AnswerText key={i} answer={p.prose} claims={{}} streaming={streaming && i === parts.length - 1} activeTag={active} onCite={onCite} />
        ),
      )}
    </div>
  );
}

const Note = ({ children }: { children: ReactNode }) => <p className="text-xs text-muted">{children}</p>;

function progress(message: ChatMessage, here: boolean) {
  if (!here) return "This answer is being written in another window and is not checked yet.";
  return blocks(message).length ? "Writing, not checked yet…" : "Looking for an answer…";
}

export function AnswerMessage({
  step,
  here,
  busy,
  onChoose,
  onAgain,
  onKeep,
}: {
  step: Step;
  here: boolean;
  busy: boolean;
  onChoose: (id: string) => void;
  onAgain: () => void;
  onKeep?: () => void;
}) {
  const { message } = step;
  const developerTools = useApp((s) => s.developerTools);
  const openTrace = useApp((s) => s.openTrace);
  const [showSources, setShowSources] = useState(false);
  const [tag, setTag] = useState<string | null>(null);
  const streaming = message.status === "streaming";
  const incomplete = isIncomplete(message);
  const written = incomplete ? [] : blocks(message);
  const note = unsearchedNote(message);
  const copied = answerText(message);
  const trace = message.trace_ids[0];
  const cites = !!trace && written.some((b) => /\[S\d+\]/.test(b.text));
  const mixed = written.some((b) => b.unchecked) && written.some((b) => !b.unchecked);
  const cite = (picked: string) => {
    setTag(picked);
    setShowSources(true);
  };
  return (
    <article aria-label={MESSAGE_TEXT.answer} aria-busy={streaming} className="space-y-3">
      {streaming && <p className="label-mono animate-pulse-soft text-muted">{progress(message, here)}</p>}
      {message.answer_kind === "not_found" ? (
        <p className="border border-line bg-surface p-3 text-sm">{(developerTools && written[0]?.text) || NOT_FOUND}</p>
      ) : (
        written.map((b, i) =>
          mixed && b.unchecked ? (
            <section key={i} aria-label={NOT_CHECKED} className="space-y-2 border-l-2 border-dashed border-line-strong pl-4">
              <p className="text-xs font-medium text-muted">{NOT_CHECKED}</p>
              <Written text={b.text} streaming={false} active={tag} onCite={cite} />
            </section>
          ) : (
            <Written key={i} text={b.text} streaming={streaming && here} active={tag} onCite={cite} />
          ),
        )
      )}
      {message.status === "stopped" && <Note>{written.length ? MESSAGE_TEXT.notFinishedThisPart : MESSAGE_TEXT.notFinishedNothingWas}</Note>}
      {message.status === "failed" && written.length > 0 && <Note>{MESSAGE_TEXT.thisPartWasWritten}</Note>}
      {message.status === "failed" && (
        <p role="alert" className="border-l-2 border-unsupported pl-3 text-sm text-unsupported">{message.problem ?? "Something went wrong while this answer was written."}</p>
      )}
      {message.status === "done" && message.answer_kind === "checked" && <Note>{CHECKED}.</Note>}
      {message.status === "done" && message.answer_kind === "model" && !mixed && <Note>{NOT_CHECKED}.</Note>}
      {provenanceNotes(message).map((n) => <p key={n} className="whitespace-pre-line border-l-2 border-line-strong pl-3 text-sm">{n}</p>)}
      {!streaming && <UsedMemories ids={usedFacts(message)} />}
      {note && (incomplete ? <p className="border border-line bg-surface p-3 text-sm">{note}</p> : <Note>{note}</Note>)}
      {!streaming && (
        <div className="-ml-2.5 flex flex-wrap items-center">
          {copied && <CopyButton text={copied} />}
          {onKeep && message.status === "done" && !incomplete && message.answer_kind !== "not_found" && (
            <Button size="sm" variant="ghost" disabled={busy} onClick={onKeep}><FileOutput />{" "}{MESSAGE_TEXT.saveAsResult}</Button>
          )}
          <Button size="sm" variant="ghost" disabled={busy} onClick={onAgain}><RotateCcw />{" "}{MESSAGE_TEXT.tryAgain}</Button>
          {cites && (
            <Button size="sm" variant="ghost" aria-expanded={showSources} onClick={() => setShowSources(!showSources)}><Quote /> {showSources ? MESSAGE_TEXT.hideSources : MESSAGE_TEXT.sources}</Button>
          )}
          {trace && developerTools && <Button size="sm" variant="ghost" onClick={() => openTrace(trace)}><ScrollText />{" "}{MESSAGE_TEXT.trace}</Button>}
          <Versions step={step} onChoose={onChoose} />
        </div>
      )}
      {showSources && trace && <MessageSources trace={trace} origins={provenance(message)?.origins} active={tag} onPick={setTag} />}
    </article>
  );
}
