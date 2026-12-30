import { useState } from "react";
import { backend, signedInByApp, storedApiKey } from "@/api/backend-context";
import { useActions, useAnswerAction, useUndoAction } from "@/api/queries";
import type { ActionView, AnswerChoice, QuestionView, Shown } from "@/api/types";
import { Exact } from "@/components/exact";
import { KeyForm } from "@/components/key-prompt";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ErrorNote, SectionTitle } from "@/components/ui/misc";
import { timeAgo } from "@/lib/utils";
import { lineEndings } from "@/lib/visible";
import { ACTIONS_LIST_TEXT } from "@/text/actions-list";
import { ACTIONS_LIST_WORDS } from "@/text/actions-list";

const ANSWER_LABEL: Record<AnswerChoice, string> = {
  no: "No",
  once: "Yes, once",
  for_task: "Yes, for this task",
  for_project: "Yes, for this project",
};

const REASON_LABEL: Record<QuestionView["reason"], string> = {
  not_allowed_yet: ACTIONS_LIST_WORDS.notAllowedYet,
  allowance_expired: ACTIONS_LIST_WORDS.anEarlierYesHas,
  outside_text_was_read: ACTIONS_LIST_WORDS.textFromOutsideWas,
  outcome_unknown: ACTIONS_LIST_WORDS.anEarlierTryMay,
  always_asked: ACTIONS_LIST_WORDS.thisIsAlwaysAsked,
  tool_has_no_class: ACTIONS_LIST_WORDS.nobodyHasSaidHow,
};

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
          {ACTIONS_LIST_TEXT.notText(shown.size, shown.sha256)}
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
      {ACTIONS_LIST_TEXT.lineEndings(labels[0], was, labels[1], will)}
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
            <Content label={ACTIONS_LIST_TEXT.now} text={question.before ?? "(no file)"} />
            <Content label={ACTIONS_LIST_TEXT.after} text={question.after ?? "(no file)"} />
          </>
        ) : (
          <Content label={ACTIONS_LIST_TEXT.exactContent} text={question.content} />
        )}
      </div>
      <EndingsNote labels={["Now", "After"]} before={question.before ?? null} after={question.after ?? null} />
      {question.expired && <p className="text-xs text-unsupported">{ACTIONS_LIST_TEXT.thisQuestionHasExpired}</p>}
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
            {ACTIONS_LIST_TEXT.theFileChangedAfter}
          </p>
          <div className="flex flex-wrap gap-3">
            <Content label={ACTIONS_LIST_TEXT.thereNow} text={told.now ?? "(no file)"} />
            <Content label={ACTIONS_LIST_TEXT.wouldBeRestored} text={told.saved ?? "(no file)"} />
          </div>
          <EndingsNote labels={[ACTIONS_LIST_WORDS.thereNow, ACTIONS_LIST_WORDS.wouldBeRestored]} before={textOf(told.now)} after={textOf(told.saved)} />
          <div className="flex gap-2">
            <Button size="sm" variant="danger" disabled={undo.isPending || unproven} onClick={() => run(told.state)}>
              {ACTIONS_LIST_TEXT.undoAnyway}
            </Button>
            <Button size="sm" variant="outline" onClick={() => setDismissed(true)}>
              {ACTIONS_LIST_TEXT.keepTheFile}
            </Button>
          </div>
        </div>
      ) : (
        <Button size="sm" variant="outline" disabled={undo.isPending || unproven} onClick={() => run()}>
          {ACTIONS_LIST_TEXT.undo}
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
            <Exact text={action.tool} />{ACTIONS_LIST_TEXT.askedBy(action.asked_by)}
          </span>
        </span>
        <Badge tone={action.state === "waiting" ? "partial" : action.state === "done" ? "supported" : "neutral"}>{action.state}</Badge>
        <span className="font-mono text-[0.6875rem] text-faint">{timeAgo(action.created_at)}</span>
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
    <section aria-label={ACTIONS_LIST_TEXT.actions}>
      <SectionTitle>{ACTIONS_LIST_TEXT.actions}</SectionTitle>
      <ErrorNote error={actions.error} />
      {needsProof && (
        <div className="mb-3 space-y-2">
          <p className="text-xs text-muted">
            {ACTIONS_LIST_TEXT.toSayYesOr}{" "}<code className="font-mono">lumen key create &lt;name&gt;</code>{" "}{ACTIONS_LIST_TEXT.onTheComputerThe}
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
