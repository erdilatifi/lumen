import { useNavigate } from "@tanstack/react-router";
import { ArrowRight, RefreshCw } from "lucide-react";
import { useTraces } from "@/api/queries";
import type { AnswerLineage, TraceSummary } from "@/api/types";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { day, movedPlaces, reasonText, shaken } from "@/lib/standing";
import { cn } from "@/lib/utils";
import { useApp } from "@/state/app";
import { Compare } from "./compare";
import { SentenceBadge } from "./state";

type Answer = Pick<TraceSummary, "id" | "query" | "collection_id" | "created_at">;

function useNewerAnswer(answer: Answer) {
  const traces = useTraces(answer.collection_id ?? undefined);
  return traces.data
    ?.filter((t) => t.kind === "answer" && !t.abstained && t.query === answer.query && t.created_at > answer.created_at)
    .sort((a, b) => b.created_at - a.created_at)[0];
}

function Actions({ answer, inChat }: { answer: Answer; inChat: boolean }) {
  const { askAgain, openTrace } = useApp();
  const navigate = useNavigate();
  const newer = useNewerAnswer(answer);
  const collection = answer.collection_id;
  return (
    <div className="flex flex-wrap items-center gap-2">
      {inChat && <p className="text-xs text-muted">This answer is part of a chat. Ask again there to update it.</p>}
      {collection && !inChat && (
        <Button
          size="sm"
          onClick={() => {
            openTrace(null);
            askAgain({ collection, query: answer.query });
            void navigate({ to: "/ask" });
          }}
        >
          <RefreshCw /> Update this answer
        </Button>
      )}
      {newer && (
        <Button size="sm" variant="outline" onClick={() => openTrace(newer.id)}>
          Newer answer from {day(newer.created_at)} <ArrowRight />
        </Button>
      )}
    </div>
  );
}

export function SourcesUnknown({ className }: { className?: string }) {
  return (
    <p role="note" className={cn("border border-line-strong p-3 text-sm text-muted", className)}>
      Lumen could not find out whether the sources changed. The checks shown are from the time the answer was written.
    </p>
  );
}

export function AnswerChange({ answer, lineage }: { answer: Answer; lineage: AnswerLineage | undefined }) {
  const sentences = shaken(lineage);
  if (!lineage || !sentences.length) return null;
  const count = sentences.length === 1 ? "1 sentence" : `${sentences.length} sentences`;
  return (
    <section aria-label="Changed sources" className="brackets space-y-4 border border-line-strong p-4">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <p className="min-w-0 flex-1 text-sm font-medium">
          The sources of {count} changed since {day(answer.created_at)}
        </p>
        <Badge>Answer from {day(answer.created_at)}</Badge>
      </div>
      <ol className="space-y-4">
        {sentences.map((s) => (
          <li key={s.sentence_index} className="space-y-2 border-t border-line pt-4">
            <div className="flex flex-wrap items-center gap-2">
              <SentenceBadge verdict="supported" state={s.state} />
              <span className="text-xs text-muted">{reasonText(s.reason)}</span>
            </div>
            <p className="text-sm">{s.sentence}</p>
            {movedPlaces(s.places).map((p) => (
              <Compare key={`${p.document_id}-${p.revision}-${p.start}-${p.end}`} place={p} />
            ))}
          </li>
        ))}
      </ol>
      <Actions answer={answer} inChat={lineage.in_chat} />
    </section>
  );
}
