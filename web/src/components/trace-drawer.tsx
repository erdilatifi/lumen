import { useMutation } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { FileDown, Orbit } from "lucide-react";
import { useState } from "react";
import { backend } from "@/api/backend-context";
import { useLineage, useTrace } from "@/api/queries";
import type { AnswerLineage, Calibrated, TraceDetail, TraceRecord } from "@/api/types";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ErrorNote, SectionTitle, Skeleton, Stat } from "@/components/ui/misc";
import { Sheet } from "@/components/ui/sheet";
import { formatMs, formatScore, percent, timeAgo } from "@/lib/utils";
import { isShaken, standingOf, stateIn, type Standing } from "@/lib/standing";
import { useApp } from "@/state/app";
import { AnswerChange, SourcesUnknown } from "./evidence/answer-change";
import { SentenceBadge } from "./evidence/state";
import { RankFlow } from "./rank-flow";
import { ClaimJudge } from "./claim-judge";
import { Waterfall } from "./waterfall";
import { ASK_TEXT } from "@/text/ask";
import { TRACE_DRAWER_TEXT } from "@/text/trace-drawer";

function Chance({ calibrated }: { calibrated: Calibrated }) {
  if (calibrated.state === "shown" && calibrated.percent != null)
    return <span className="tabular font-mono text-xs">{TRACE_DRAWER_TEXT.chanceSupported(calibrated.percent)}</span>;
  if (calibrated.state === "not_enough_labels") return <span className="text-xs text-muted">{TRACE_DRAWER_TEXT.notEnoughCheckedExamples}</span>;
  return null;
}

function backed(trace: TraceRecord, standing: Standing | undefined) {
  if (!trace.claims.length) return "–";
  const holding = trace.claims.filter((c) => c.verdict === "supported" && !isShaken(stateIn(standing, c.sentence_index)));
  return ASK_TEXT.ofSentences(holding.length, trace.claims.length);
}

export function TraceBody({
  trace,
  judge = false,
  standing,
}: {
  trace: TraceRecord & Partial<TraceDetail>;
  judge?: boolean;
  standing?: Standing;
}) {
  const calibrated = new Map(trace.claim_rows?.map((r) => [r.sentence_index, r.calibrated]));
  const [raw, setRaw] = useState(false);
  const developerTools = useApp((s) => s.developerTools);
  const inContext = trace.hits.filter((h) => h.in_context).length;
  return (
    <div className="space-y-8 p-5">
      <div className="grid grid-cols-2 gap-4 sm:grid-cols-4">
        {developerTools && <Stat label={TRACE_DRAWER_TEXT.confidence} value={formatScore(trace.confidence, 2)} hint={trace.abstained ? TRACE_DRAWER_TEXT.notAnswered : TRACE_DRAWER_TEXT.answered} />}
        <Stat label={TRACE_DRAWER_TEXT.backedBySources} value={backed(trace, standing)} />
        {developerTools && <Stat label={TRACE_DRAWER_TEXT.evidenceCoverage} value={percent(trace.coverage)} />}
        {developerTools && <Stat label={TRACE_DRAWER_TEXT.topScore} value={formatScore(trace.top_score)} />}
        <Stat label={TRACE_DRAWER_TEXT.timeTaken} value={formatMs(trace.timings.total_ms)} hint={developerTools ? (trace.generator ?? TRACE_DRAWER_TEXT.retrievalOnly) : undefined} />
      </div>

      {developerTools && (
        <>
          <section>
            <SectionTitle>{TRACE_DRAWER_TEXT.rankFlow}</SectionTitle>
            <RankFlow hits={trace.hits} />
            <p className="mt-2 text-xs text-muted">
              {TRACE_DRAWER_TEXT.candidates(trace.hits.length, inContext, trace.sources.length)}
            </p>
          </section>

          <section>
            <SectionTitle>{TRACE_DRAWER_TEXT.timing}</SectionTitle>
            <Waterfall timings={trace.timings} />
          </section>
        </>
      )}

      {trace.claims.length > 0 && (
        <section>
          <SectionTitle>{TRACE_DRAWER_TEXT.sentencesChecked}</SectionTitle>
          <ol className="space-y-3">
            {trace.claims.map((c) => {
              const state = stateIn(standing, c.sentence_index);
              const chance = isShaken(state) ? undefined : calibrated.get(c.sentence_index);
              return (
                <li key={c.sentence_index} className="rounded-md border border-line p-3">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-mono text-[0.6875rem] text-faint">#{c.sentence_index + 1}</span>
                    <SentenceBadge verdict={c.verdict} state={state} score={chance || !developerTools ? undefined : c.score} />
                    {chance && <Chance calibrated={chance} />}
                    {c.cited.map((t) => (
                      <Badge key={t}>{t}</Badge>
                    ))}
                  </div>
                  <p className="mt-2 text-sm">{c.sentence}</p>
                  {developerTools && chance && (
                    <dl className="mt-1.5 flex items-baseline gap-2">
                      <dt className="label-mono">{TRACE_DRAWER_TEXT.rawScore}</dt>
                      <dd className="tabular font-mono text-xs text-muted">{c.score.toFixed(2)}</dd>
                    </dl>
                  )}
                  {c.unmatched && c.unmatched.length > 0 && (
                    <p className="mt-1.5 text-xs text-muted">
                      {TRACE_DRAWER_TEXT.notInEvidence}{" "}
                      {c.unmatched.map((t) => (
                        <span key={t} className="mr-1 rounded border border-line px-1 font-mono text-fg">
                          {t}
                        </span>
                      ))}
                    </p>
                  )}
                  {c.evidence[0] && (
                    <blockquote className="mt-2 border-l-2 border-supported/50 pl-3 text-xs text-muted">
                      <span className="font-mono text-faint">{c.evidence[0].source_tag}</span> {c.evidence[0].text}
                    </blockquote>
                  )}
                  {judge && (
                    <div className="mt-3 border-t border-line pt-3">
                      <ClaimJudge
                        traceId={trace.id}
                        sentenceIndex={c.sentence_index}
                        sources={trace.sources.map((s) => ({ tag: s.tag, text: s.text }))}
                      />
                    </div>
                  )}
                </li>
              );
            })}
          </ol>
        </section>
      )}

      <section>
        <SectionTitle>{developerTools ? TRACE_DRAWER_TEXT.sourcesInContext : TRACE_DRAWER_TEXT.sourcesUsed}</SectionTitle>
        <ul className="space-y-2">
          {trace.sources.map((s) => (
            <li key={s.tag} className="rounded-md border border-line p-3 text-xs">
              <div className="flex items-center gap-2">
                <Badge tone="fused">{s.tag}</Badge>
                {developerTools && (
                  <span className="font-mono text-faint">
                    {TRACE_DRAWER_TEXT.spanLine(s.start, s.end, s.tokens, formatScore(s.score))}
                  </span>
                )}
              </div>
              <p className="mt-2 line-clamp-3 text-muted">{s.text}</p>
            </li>
          ))}
        </ul>
      </section>

      {developerTools && (
        <section>
          <SectionTitle actions={<Button size="sm" variant="ghost" onClick={() => setRaw((r) => !r)}>{TRACE_DRAWER_TEXT.json(raw ? TRACE_DRAWER_TEXT.hide : TRACE_DRAWER_TEXT.show)}</Button>}>
            {TRACE_DRAWER_TEXT.rawTrace}
          </SectionTitle>
          {raw && (
            <pre className="max-h-96 overflow-auto rounded-md border border-line bg-bg p-3 font-mono text-[0.6875rem] text-muted">
              {JSON.stringify(trace, null, 2)}
            </pre>
          )}
        </section>
      )}
    </div>
  );
}

async function saveProvenance(id: string) {
  const record = await backend().provenance(id);
  const url = URL.createObjectURL(new Blob([JSON.stringify(record, null, 2)], { type: "application/ld+json" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = `lumen-${id.slice(0, 12)}.prov.jsonld`;
  link.click();
  URL.revokeObjectURL(url);
}

function ProvenanceButton({ id }: { id: string }) {
  const save = useMutation({ mutationFn: () => saveProvenance(id) });
  return (
    <>
      <Button
        size="sm"
        variant="outline"
        title={TRACE_DRAWER_TEXT.aRecordLinkingEach}
        disabled={save.isPending}
        onClick={() => save.mutate()}
      >
        <FileDown />{" "}{TRACE_DRAWER_TEXT.saveSourceRecord}
      </Button>
      <ErrorNote error={save.error} />
    </>
  );
}

function Standings({ trace, lineage, failed }: { trace: TraceRecord; lineage: AnswerLineage | undefined; failed: boolean }) {
  if (failed) return <SourcesUnknown className="mx-5" />;
  return (
    <div className="px-5 empty:hidden">
      <AnswerChange answer={trace} lineage={lineage} />
    </div>
  );
}

export function TraceDrawer() {
  const { traceId, openTrace, developerTools } = useApp();
  const trace = useTrace(traceId);
  const lineage = useLineage(trace.data?.claims.length ? trace.data.id : null);
  const live = backend().mode === "live";
  const navigate = useNavigate();
  return (
    <Sheet
      open={!!traceId}
      onOpenChange={(open) => !open && openTrace(null)}
      title={trace.data?.query ?? (developerTools ? TRACE_DRAWER_TEXT.trace : TRACE_DRAWER_TEXT.details)}
      description={
        trace.data ? (
          <span className="flex flex-wrap items-center gap-2">
            {developerTools && (
              <>
                <span className="font-mono">{trace.data.id.slice(0, 12)}</span>
                <span>· {trace.data.origin} ·</span>
              </>
            )}
            <span>{timeAgo(trace.data.created_at)}</span>
            {developerTools && (
              <Button
                size="sm"
                variant="outline"
                className="ml-2"
                onClick={() => {
                  openTrace(null);
                  navigate({ to: "/observatory", search: { trace: trace.data.id, mode: "replay" } });
                }}
              >
                <Orbit />{" "}{TRACE_DRAWER_TEXT.replayInObservatory}
              </Button>
            )}
            {live && <ProvenanceButton key={trace.data.id} id={trace.data.id} />}
          </span>
        ) : undefined
      }
    >
      {(trace.isLoading || lineage.isLoading) && (
        <div className="space-y-3 p-5">
          <Skeleton className="h-16" />
          <Skeleton className="h-64" />
        </div>
      )}
      <div className="p-5">
        <ErrorNote error={trace.error} />
      </div>
      {trace.data && !lineage.isLoading && (
        <>
          <Standings trace={trace.data} lineage={lineage.data} failed={lineage.isError} />
          <TraceBody trace={trace.data} judge={live} standing={live ? standingOf(lineage.isError ? undefined : lineage.data) : undefined} />
        </>
      )}
    </Sheet>
  );
}
