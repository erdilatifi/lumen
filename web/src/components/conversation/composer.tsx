import { ArrowUp, Paperclip, Square, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type FormEvent, type RefObject } from "react";
import { Button } from "@/components/ui/button";
import { Select, Textarea } from "@/components/ui/input";
import { ErrorNote, Kbd } from "@/components/ui/misc";
import { submitsQuestion } from "@/lib/ask-form";
import type { AnswerMode } from "@/lib/chat-runs";
import { useAttachments } from "@/lib/use-attachments";
import { cn } from "@/lib/utils";
import { COMPOSER_TEXT } from "@/text/composer";
import { COMPOSER_WORDS } from "@/text/composer";

const MODES: { value: AnswerMode; label: string }[] = [
  { value: "auto", label: COMPOSER_WORDS.myFilesFirst },
  { value: "sources", label: COMPOSER_WORDS.onlyMyFiles },
  { value: "chat", label: COMPOSER_WORDS.onlyTheAiModel },
];

export function Composer({
  project,
  collection,
  draft,
  onDraft,
  mode,
  onMode,
  memory,
  onMemory,
  writing,
  onAsk,
  onStop,
  inputRef,
}: {
  project: string | undefined;
  collection: string | undefined;
  draft: string;
  onDraft: (text: string) => void;
  mode: AnswerMode;
  onMode: (mode: AnswerMode) => void;
  memory: boolean;
  onMemory: (memory: boolean) => void;
  writing: boolean;
  onAsk: (question: string) => void;
  onStop: () => void;
  inputRef: RefObject<HTMLTextAreaElement | null>;
}) {
  const picker = useRef<HTMLInputElement>(null);
  const action = useRef<HTMLButtonElement>(null);
  const [over, setOver] = useState(false);
  const files = useAttachments(project, collection);
  const { attached, add } = files;
  const ready = !!draft.trim() && !writing && !files.waiting;
  const submit = (e: { preventDefault: () => void }) => {
    e.preventDefault();
    if (!ready) return;
    onAsk(draft.trim());
    files.clear();
  };
  const pick = (list: FileList | null | undefined) => list?.length && add(Array.from(list));
  useEffect(() => {
    if (!writing) return;
    const stop = (e: KeyboardEvent) => e.key === "Escape" && !e.defaultPrevented && !document.querySelector("[role=dialog]") && onStop();
    window.addEventListener("keydown", stop);
    return () => window.removeEventListener("keydown", stop);
  }, [writing, onStop]);
  useLayoutEffect(() => {
    if (action.current === document.activeElement) inputRef.current?.focus();
  }, [writing, inputRef]);

  return (
    <form
      aria-label={COMPOSER_TEXT.ask}
      onSubmit={(e: FormEvent) => submit(e)}
      onDragOver={(e) => (e.preventDefault(), setOver(true))}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setOver(false);
        pick(e.dataTransfer.files);
      }}
      className={cn("border border-line-strong bg-bg p-2 transition-colors focus-within:border-fg", over && "border-dashed border-fg bg-raised")}
    >
      {(attached || files.waiting || files.error) && (
        <div className="space-y-1 border-b border-line px-2 pb-2 text-xs text-muted">
          <div role="status" className="flex items-start justify-between gap-3">
            <p className="min-w-0 break-words">
              {files.waiting
                ? COMPOSER_TEXT.readingYourFiles
                : files.failed
                  ? COMPOSER_TEXT.someFilesCouldNot
                  : attached?.names.length && !files.error
                    ? COMPOSER_WORDS.addedTo(attached.place, attached.names.join(", "))
                    : null}
              {attached?.problems.map((p) => <span key={p} className="block">{p}</span>)}
            </p>
            {!files.waiting && <Button type="button" size="icon" variant="ghost" className="size-6" aria-label={COMPOSER_TEXT.hideThisNote} onClick={files.clear}><X /></Button>}
          </div>
          <ErrorNote error={files.error} />
        </div>
      )}
      <label htmlFor="chat-question" className="sr-only">{COMPOSER_TEXT.question}</label>
      <Textarea
        id="chat-question"
        ref={inputRef}
        value={draft}
        rows={2}
        placeholder={COMPOSER_TEXT.askAQuestion}
        onChange={(e) => onDraft(e.target.value)}
        onKeyDown={(e) => {
          if (submitsQuestion(e)) submit(e);
        }}
        onPaste={(e) => {
          if (!e.clipboardData.files.length) return;
          e.preventDefault();
          pick(e.clipboardData.files);
        }}
        className="max-h-60 min-h-14 border-0 bg-transparent text-[0.9375rem] [field-sizing:content] focus-visible:ring-0"
      />
      <div className="flex flex-wrap items-center gap-2 px-1">
        <Button type="button" size="sm" variant="ghost" disabled={files.waiting} onClick={() => picker.current?.click()}><Paperclip />{" "}{COMPOSER_TEXT.addFiles}</Button>
        <input
          ref={picker}
          type="file"
          multiple
          hidden
          aria-label={COMPOSER_TEXT.filesToAdd}
          onChange={(e) => {
            pick(e.target.files);
            e.target.value = "";
          }}
        />
        <Select aria-label={COMPOSER_TEXT.answerFrom} className="h-7 w-auto text-xs" value={mode} onChange={(e) => onMode(e.target.value as AnswerMode)}>
          {MODES.map((m) => <option key={m.value} value={m.value}>{m.label}</option>)}
        </Select>
        <label className="flex items-center gap-1.5 text-xs text-muted">
          <input type="checkbox" checked={memory} onChange={(e) => onMemory(e.target.checked)} className="accent-fg" />
          {COMPOSER_TEXT.useMemory}
        </label>
        <span className="hidden text-[0.6875rem] text-faint md:inline">
          {writing ? <><Kbd>{COMPOSER_TEXT.esc}</Kbd> to stop</> : <><Kbd>{COMPOSER_TEXT.enter}</Kbd> to ask</>}
        </span>
        <div className="ml-auto">
          {writing ? (
            <Button ref={action} type="button" size="sm" variant="subtle" onClick={onStop}><Square />{" "}{COMPOSER_TEXT.stop}</Button>
          ) : (
            <Button ref={action} type="submit" size="sm" disabled={!ready}><ArrowUp />{" "}{COMPOSER_TEXT.ask}</Button>
          )}
        </div>
      </div>
    </form>
  );
}
