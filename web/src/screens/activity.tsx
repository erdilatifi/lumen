import { History } from "lucide-react";
import { useAnswerChanges } from "@/api/queries";
import type { AnswerChanges, SentenceState } from "@/api/types";
import { ActionsList } from "@/components/actions-list";
import { Badge, type Tone } from "@/components/ui/badge";
import { Empty, ErrorNote, ScreenHeader, Skeleton } from "@/components/ui/misc";
import { day, STATE_LABEL } from "@/lib/standing";
import { timeAgo } from "@/lib/utils";
import { useApp } from "@/state/app";
import { ACTIVITY_TEXT } from "@/text/activity";

const ORDER: [SentenceState, Tone][] = [
  ["withdrawn", "unsupported"],
  ["dirty", "partial"],
  ["live", "supported"],
  ["unknown", "neutral"],
];

function Change({ change }: { change: AnswerChanges }) {
  const openTrace = useApp((s) => s.openTrace);
  return (
    <li>
      <button
        type="button"
        onClick={() => openTrace(change.answer_id)}
        className="flex w-full flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3 text-left transition-colors hover:bg-raised/60"
      >
        <span className="min-w-0 flex-1 basis-60">
          <span className="block truncate text-sm">{change.question}</span>
          <span className="mt-1 block text-xs text-muted">{ACTIVITY_TEXT.answerFrom(day(change.answered_at))}</span>
        </span>
        <span className="flex flex-wrap gap-1.5">
          {ORDER.map(([state, tone]) => {
            const count = change.sentences.filter((s) => s === state).length;
            return count > 0 && <Badge key={state} tone={tone}>{`${count} ${STATE_LABEL[state].toLowerCase()}`}</Badge>;
          })}
        </span>
        <span className="font-mono text-[0.6875rem] text-faint">{timeAgo(change.changed_at)}</span>
      </button>
    </li>
  );
}

export default function Activity() {
  const changes = useAnswerChanges();
  return (
    <div className="mx-auto max-w-5xl space-y-6 px-6 py-6">
      <ScreenHeader index="A" title={ACTIVITY_TEXT.activity} caption={ACTIVITY_TEXT.whatLumenAsksTo} />
      <ActionsList />
      <ErrorNote error={changes.error} />
      {changes.isLoading && <Skeleton className="h-40" />}
      {changes.data?.length === 0 && (
        <Empty icon={<History />} title={ACTIVITY_TEXT.nothingChanged}>
          {ACTIVITY_TEXT.whenADocumentChanges}
        </Empty>
      )}
      {!!changes.data?.length && (
        <ul aria-label={ACTIVITY_TEXT.changedAnswers} className="brackets panel divide-y divide-line">
          {changes.data.map((c) => (
            <Change key={c.answer_id} change={c} />
          ))}
        </ul>
      )}
    </div>
  );
}
