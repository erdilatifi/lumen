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

function Chance({ calibrated }: { calibrated: Calibrated }) {
  if (calibrated.state === "shown" && calibrated.percent != null)
    return <span className="tabular font-mono text-xs">{calibrated.percent}% chance supported</span>;
  if (calibrated.state === "not_enough_labels") return <span className="text-xs text-muted">not enough checked examples yet</span>;
  return null;
}

function backed(trace: TraceRecord, standing: Standing | undefined) {
  if (!trace.claims.length) return "–";
  const holding = trace.claims.filter((c) => c.verdict === "supported" && !isShaken(stateIn(standing, c.sentence_index)));
  return `${holding.length} of ${trace.claims.length} sentences`;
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
        {developerTools && <Stat label="Confidence" value={formatScore(trace.confidence, 2)} hint={trace.abstained ? "not answered" : "answered"} />}
        <Stat label="Backed by sources" value={backed(trace, standing)} />
        {developerTools && <Stat label="Evidence coverage" value={percent(trace.coverage)} />}
        {developerTools && <Stat label="Top score" value={formatScore(trace.top_score)} />}
        <Stat label="Time taken" value={formatMs(trace.timings.total_ms)} hint={developerTools ? (trace.generator ?? "retrieval only") : undefined} />
      </div>

      {developerTools && (
        <>
          <section>
            <SectionTitle>Rank flow</SectionTitle>
            <RankFlow hits={trace.hits} />
            <p className="mt-2 text-xs text-muted">
              {trace.hits.length} candidates after fusion; {inContext} made it into the {trace.sources.length} packed sources.
            </p>
          </section>

          <section>
            <SectionTitle>Timing</SectionTitle>
            <Waterfall timings={trace.timings} />
          </section>
        </>
      )}

      {trace.claims.length > 0 && (
        <section>
          <SectionTitle>Sentences checked</SectionTitle>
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
                      <dt className="label-mono">raw score</dt>
                      <dd className="tabular font-mono text-xs text-muted">{c.score.toFixed(2)}</dd>
                    </dl>
                  )}
                  {c.unmatched && c.unmatched.length > 0 && (
                    <p className="mt-1.5 text-xs text-muted">
                      Not in the evidence:{" "}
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
        <SectionTitle>{developerTools ? "Sources in context" : "Sources used"}</SectionTitle>
        <ul className="space-y-2">
          {trace.sources.map((s) => (
            <li key={s.tag} className="rounded-md border border-line p-3 text-xs">
              <div className="flex items-center gap-2">
                <Badge tone="fused">{s.tag}</Badge>
                {developerTools && (
                  <span className="font-mono text-faint">
                    {s.start}..{s.end} · {s.tokens} tokens · score {formatScore(s.score)}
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
          <SectionTitle actions={<Button size="sm" variant="ghost" onClick={() => setRaw((r) => !r)}>{raw ? "Hide" : "Show"} JSON</Button>}>
            Raw trace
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
        title="A record linking each claim to the exact text it came from"
        disabled={save.isPending}
        onClick={() => save.mutate()}
      >
        <FileDown /> Save source record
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
      title={trace.data?.query ?? (developerTools ? "Trace" : "Details")}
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
                <Orbit /> Replay in Observatory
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
