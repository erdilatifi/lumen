import { useState } from "react";
import { backend, signedInByApp, storedApiKey } from "@/api/backend-context";
import { useActions, useAnswerAction, useUndoAction } from "@/api/queries";
import type { ActionView, AnswerChoice, QuestionView, Shown } from "@/api/types";
import { KeyForm } from "@/components/key-prompt";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ErrorNote, SectionTitle } from "@/components/ui/misc";
import { timeAgo } from "@/lib/utils";
import { lineEndings, visible } from "@/lib/visible";

const ANSWER_LABEL: Record<AnswerChoice, string> = {
  no: "No",
  once: "Yes, once",
  for_task: "Yes, for this task",
  for_project: "Yes, for this project",
};

const REASON_LABEL: Record<QuestionView["reason"], string> = {
  not_allowed_yet: "Not allowed yet",
  allowance_expired: "An earlier yes has expired",
  outside_text_was_read: "Text from outside was read in this task",
  outcome_unknown: "An earlier try may or may not have happened",
  always_asked: "This is always asked",
  tool_has_no_class: "Nobody has said how risky this tool is",
};

function Exact({ text }: { text: string }) {
  return visible(text).map((piece, i) =>
    piece.hidden ? (
      <mark key={i} title="A character you cannot see" className="mx-px rounded-sm bg-unsupported/20 px-0.5 text-unsupported">
        {piece.text}
      </mark>
    ) : (
      piece.text
    ),
  );
}

function Content({ label, text }: { label: string; text: string | Shown }) {
  const shown: Shown = typeof text === "string" ? { kind: "text", text } : text;
  return (
    <figure className="min-w-0 flex-1 basis-60">
      <figcaption className="label-mono mb-1 text-muted">{label}</figcaption>
      {shown.kind === "text" ? (
        <pre tabIndex={0} aria-label={label} className="max-h-64 overflow-auto whitespace-pre-wrap break-all border border-line p-2 text-xs">
          <Exact text={shown.text} />
        </pre>
      ) : (
        <p aria-label={label} className="break-all border border-unsupported p-2 text-xs">
          Not text: {shown.size} bytes, SHA-256 {shown.sha256}
        </p>
      )}
    </figure>
  );
}

const textOf = (shown: Shown | null | undefined) => (shown?.kind === "text" ? shown.text : null);

function EndingsNote({ labels, before, after }: { labels: [string, string]; before: string | null; after: string | null }) {
  const was = lineEndings(before ?? "");
  const will = lineEndings(after ?? "");
  if (!was || !will || was === will) return null;
  return (
    <p className="text-xs text-unsupported">
      Line endings differ. {labels[0]}: {was}. {labels[1]}: {will}.
    </p>
  );
}

export function Question({ id, question, unproven }: { id: string; question: QuestionView; unproven: boolean }) {
  const answer = useAnswerAction();
  const changes = question.before != null || question.after != null;
  return (
    <div className="space-y-3">
      <p className="text-xs text-muted">{REASON_LABEL[question.reason]}</p>
      <div className="flex flex-wrap gap-3">
        {changes ? (
          <>
            <Content label="Now" text={question.before ?? "(no file)"} />
            <Content label="After" text={question.after ?? "(no file)"} />
          </>
        ) : (
          <Content label="Exact content" text={question.content} />
        )}
      </div>
      <EndingsNote labels={["Now", "After"]} before={question.before ?? null} after={question.after ?? null} />
      {question.expired && <p className="text-xs text-unsupported">This question has expired. Only No can be given.</p>}
      <div className="flex flex-wrap gap-2">
        {question.answers.map((choice) => (
          <Button
            key={choice}
            size="sm"
            variant={choice === "no" ? "outline" : "subtle"}
            disabled={answer.isPending || ((question.expired || unproven) && choice !== "no")}
            onClick={() => answer.mutate({ id, answer: choice })}
          >
            {ANSWER_LABEL[choice]}
          </Button>
        ))}
      </div>
      <ErrorNote error={answer.error} />
    </div>
  );
}

function UndoControls({ id, unproven }: { id: string; unproven: boolean }) {
  const undo = useUndoAction();
  const [dismissed, setDismissed] = useState(false);
  const told = !dismissed && undo.data?.outcome === "changed_since" ? undo.data : null;
  const run = (seen?: string) => {
    setDismissed(false);
    undo.mutate({ id, seen });
  };
  return (
    <div className="space-y-2">
      {told ? (
        <div className="space-y-2">
          <p role="status" className="text-xs">
            The file changed after this action. Undoing replaces what is there now.
          </p>
          <div className="flex flex-wrap gap-3">
            <Content label="There now" text={told.now ?? "(no file)"} />
            <Content label="Would be restored" text={told.saved ?? "(no file)"} />
          </div>
          <EndingsNote labels={["There now", "Would be restored"]} before={textOf(told.now)} after={textOf(told.saved)} />
          <div className="flex gap-2">
            <Button size="sm" variant="danger" disabled={undo.isPending || unproven} onClick={() => run(told.state)}>
              Undo anyway
            </Button>
            <Button size="sm" variant="outline" onClick={() => setDismissed(true)}>
              Keep the file
            </Button>
          </div>
        </div>
      ) : (
        <Button size="sm" variant="outline" disabled={undo.isPending || unproven} onClick={() => run()}>
          Undo
        </Button>
      )}
      <ErrorNote error={undo.error} />
    </div>
  );
}

function Item({ action, unproven }: { action: ActionView; unproven: boolean }) {
  return (
    <li className="space-y-3 px-4 py-3">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
        <span className="min-w-0 flex-1 basis-60">
          <span className="block break-all text-sm">
            <Exact text={action.target} />
          </span>
          <span className="mt-1 block text-xs text-muted">
            <Exact text={action.tool} />, asked by {action.asked_by}
          </span>
        </span>
        <Badge tone={action.state === "waiting" ? "partial" : action.state === "done" ? "supported" : "neutral"}>{action.state}</Badge>
        <span className="font-mono text-[11px] text-faint">{timeAgo(action.created_at)}</span>
      </div>
      {action.note && (
        <p className="whitespace-pre-wrap break-all text-xs text-muted">
          <Exact text={action.note} />
        </p>
      )}
      {action.question && <Question id={action.id} question={action.question} unproven={unproven} />}
      {action.can_undo && <UndoControls id={action.id} unproven={unproven} />}
    </li>
  );
}

export function ActionsList() {
  const actions = useActions();
  if (!actions.data?.length) return <ErrorNote error={actions.error} />;
  const waitingFirst = [...actions.data].sort((a, b) => Number(!a.question) - Number(!b.question));
  const unproven = backend().mode !== "replay" && !signedInByApp() && !storedApiKey();
  const needsProof = unproven && actions.data.some((action) => action.question || action.can_undo);
  return (
    <section aria-label="Actions">
      <SectionTitle>Actions</SectionTitle>
      <ErrorNote error={actions.error} />
      {needsProof && (
        <div className="mb-3 space-y-2">
          <p className="text-xs text-muted">
            To say yes or to undo, this browser needs a key. Run <code className="font-mono">lumen key create &lt;name&gt;</code> on the computer the server runs on and enter the key here. No needs none.
          </p>
          <KeyForm />
        </div>
      )}
      <ul className="brackets panel divide-y divide-line">
        {waitingFirst.map((action) => (
          <Item key={action.id} action={action} unproven={unproven} />
        ))}
      </ul>
    </section>
  );
}
