import { useMutation } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { ArrowUp, CircleSlash, FileX, Orbit, Quote, ScanSearch, ScrollText, ShieldCheck, Square, ThumbsDown, ThumbsUp } from "lucide-react";
import { lazy, Suspense, useEffect, useMemo, useRef, useState, type FormEvent, type ReactNode } from "react";
import { backend } from "@/api/backend-context";
import { useAnswerChanges, useCollection, useIndexes, useLineage, useTraces } from "@/api/queries";
import { useProjection } from "@/observatory/data";
import { sendSignal } from "@/lib/source-signal";
import type { AnswerLineage, ClaimCheck, EventOf, Hit, RepairRecord, Source, TraceSummary } from "@/api/types";
import { HelpTopicLink } from "@/components/help-topic-link";
import { AnswerText } from "@/components/answer";
import { AnswerChange, SourcesUnknown } from "@/components/evidence/answer-change";
import { ClaimJudge } from "@/components/claim-judge";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Select, Textarea } from "@/components/ui/input";
import { ErrorNote, Gauge, Kbd, ScreenHeader, SectionTitle, Stat } from "@/components/ui/misc";
import { Switch } from "@/components/ui/switch";
import { Tooltip } from "@/components/ui/tooltip";
import { tilt } from "@/lib/tilt";
import { isShaken, STATE_LABEL, standingOf, stateIn } from "@/lib/standing";
import { cn, formatMs, formatScore, percent, timeAgo } from "@/lib/utils";
import { useAsk, type AskState } from "@/lib/use-ask";
import { correctedPieces, repairedOnly, withheldCount } from "@/lib/verified";
import { fallbackHint, hintParts } from "@/lib/fallback";
import { submitsQuestion, listedChoice } from "@/lib/ask-form";
import { useApp } from "@/state/app";
import { plainError, PROBLEMS } from "@/text/errors";
import { ASK_TEXT } from "@/text/ask";

const CorpusField = lazy(() => import("@/components/corpus-field").then((m) => ({ default: m.CorpusField })));

const fieldFallback = (
  <div className="brackets grid h-[clamp(360px,52vh,580px)] place-items-center border border-line">
    <span className="label-mono animate-pulse-soft">{ASK_TEXT.loadingField}</span>
  </div>
);

const PLAIN_ABSTAIN: Partial<Record<EventOf<"abstain">["reason"], string>> = {
  no_evidence: "Lumen found no answer to this in your documents.",
  weak_retrieval: "Your documents do not say enough to answer this.",
  unsupported_answer: "Your documents do not support this answer well enough to show it.",
};

const PRINCIPLES = [
  { icon: Quote, title: "Cited", body: "Every sentence shows which of your documents it came from, and those sources appear first." },
  { icon: ShieldCheck, title: "Checked", body: "Lumen marks each sentence supported, partly supported, unsupported, contradicted or uncertain, with an icon beside the underline." },
  { icon: ScanSearch, title: "Holds back", body: "When your documents do not say enough, or never mention what you ask about, Lumen says so instead of guessing." },
];

function highlight(text: string, needles: string[]) {
  const ranges = needles
    .map((n) => {
      const at = text.indexOf(n.trim());
      return at >= 0 ? ([at, at + n.trim().length] as const) : null;
    })
    .filter((r): r is readonly [number, number] => r !== null)
    .sort((a, b) => a[0] - b[0]);
  const out = [];
  let cursor = 0;
  for (const [s, e] of ranges) {
    if (s < cursor) continue;
    out.push(text.slice(cursor, s));
    out.push(
      <mark key={s} className="rounded-sm bg-fg/10 px-0.5 text-fg underline decoration-supported decoration-1 underline-offset-2">
        {text.slice(s, e)}
      </mark>,
    );
    cursor = e;
  }
  out.push(text.slice(cursor));
  return out;
}

export function SourceCard({
  source,
  hit,
  origin,
  evidence,
  active,
  focused,
  onSelect,
  onCopy,
}: {
  source: Source;
  hit?: Hit;
  origin?: string;
  evidence: string[];
  active: boolean;
  focused: boolean;
  onSelect: () => void;
  onCopy: () => void;
}) {
  const developerTools = useApp((s) => s.developerTools);
  const ref = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (active) ref.current?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }, [active]);
  const brightness = Math.max(0.35, Math.min(1, source.score * 1.15));
  return (
    <li
      ref={ref}
      {...tilt}
      onCopy={onCopy}
      className={cn(
        "tilt animate-rise border bg-surface/70 p-3 backdrop-blur-sm",
        active ? "glow-dense border-fg" : focused ? "border-fg/50" : "border-line hover:border-line-strong",
      )}
    >
      <button type="button" onClick={onSelect} className="flex w-full items-start gap-2 text-left">
        <Badge tone="fused" style={{ opacity: brightness }}>{source.tag}</Badge>
        <div className="min-w-0 flex-1">
          <div className="truncate font-mono text-[0.6875rem] text-muted">{hit?.document_uri ?? source.document_id}</div>
          {origin && <div className="text-xs text-muted">{origin}</div>}
          {hit && hit.chunk.heading_path.length > 0 && (
            <div className="truncate text-xs text-faint">{hit.chunk.heading_path.slice(-2).join(" › ")}</div>
          )}
        </div>
        {developerTools && <span className="tabular font-mono text-[0.6875rem] text-faint">{formatScore(source.score)}</span>}
      </button>
      <p className={cn("mt-2 text-xs leading-5 text-muted", !active && "line-clamp-5")}>{highlight(source.text, evidence)}</p>
      {developerTools && hit && (
        <div className="mt-2 flex flex-wrap gap-1.5">
          {hit.dense_rank != null && <Badge tone="dense">{ASK_TEXT.denseRank(hit.dense_rank + 1)}</Badge>}
          {hit.keyword_rank != null && <Badge tone="keyword">{ASK_TEXT.keywordRank(hit.keyword_rank + 1)}</Badge>}
          {hit.rerank_score != null && <Badge>{ASK_TEXT.rerankScore(formatScore(hit.rerank_score, 2))}</Badge>}
          <Badge className="ml-auto">{source.start}..{source.end}</Badge>
        </div>
      )}
    </li>
  );
}

function Meter({ label, value, tone }: { label: string; value: number | null | undefined; tone: string }) {
  return (
    <div className="grid gap-1.5">
      <div className="flex items-baseline justify-between gap-6">
        <span className="label-mono">{label}</span>
        <span className="tabular font-mono text-xs">{percent(value)}</span>
      </div>
      <Gauge value={value} tone={tone} className="w-44" />
    </div>
  );
}

function Feedback({ traceId }: { traceId: string }) {
  const [sent, setSent] = useState<string | null>(null);
  const send = useMutation({
    mutationFn: (verdict: string) => backend().feedback(traceId, verdict),
    onSuccess: (_, verdict) => setSent(verdict),
  });
  if (sent) return <span className="text-xs text-muted">{ASK_TEXT.recordedAs(sent.replace("_", " "))}</span>;
  return (
    <div className="flex items-center gap-1">
      <span className="mr-1 text-xs text-faint">{ASK_TEXT.wasThisRight}</span>
      <Button size="sm" variant="ghost" onClick={() => send.mutate("helpful")} aria-label={ASK_TEXT.helpful}><ThumbsUp /></Button>
      <Button size="sm" variant="ghost" onClick={() => send.mutate("wrong")} aria-label={ASK_TEXT.wrong}><ThumbsDown /></Button>
      <Button size="sm" variant="ghost" onClick={() => send.mutate("wrong_source")} aria-label={ASK_TEXT.wrongSource}><FileX /></Button>
      {send.error && <span className="text-xs text-unsupported">{plainError(send.error)}</span>}
    </div>
  );
}

function Unverified({ label, children }: { label: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="space-y-3">
      <Button size="sm" variant="ghost" aria-expanded={open} onClick={() => setOpen(!open)}>
        {open ? ASK_TEXT.hide : label}
      </Button>
      {open && <div className="border-l-2 border-dashed border-line pl-4">{children}</div>}
    </div>
  );
}

function CorrectedText({ text, repairs }: { text: string; repairs: RepairRecord[] | undefined }) {
  return (
    <>
      {correctedPieces(text, repairs).map((p, i) =>
        p.repair ? (
          <span
            key={i}
            data-corrected
            title={ASK_TEXT.correctedFromTheSource}
            className="underline decoration-1 decoration-dotted underline-offset-[5px]"
          >
            {p.text}
            <span className="ml-1 align-super font-mono text-[0.625rem] uppercase tracking-wider text-muted">{ASK_TEXT.corrected}</span>
          </span>
        ) : (
          <span key={i}>{p.text}</span>
        ),
      )}
    </>
  );
}

function Originals({ repairs }: { repairs: RepairRecord[] }) {
  return (
    <details className="text-xs text-muted">
      <summary className="cursor-pointer">
        {repairs.length === 1
          ? ASK_TEXT.n1SentenceWasCorrected
          : `${repairs.length} sentences were corrected from the source`}
      </summary>
      <ul className="mt-2 space-y-2 border-l-2 border-dashed border-line pl-4">
        {repairs.map((r) => (
          <li key={r.sentence_index}>
            <span className="label-mono">{ASK_TEXT.originalNotSupported}</span>
            <p className="mt-0.5 text-faint line-through decoration-1">{r.original}</p>
          </li>
        ))}
      </ul>
    </details>
  );
}

export function AnswerPanel({
  state,
  activeTag,
  setActiveTag,
  setFocus,
  onRetry,
  lineage,
  lineageFailed = false,
  stored,
}: {
  state: AskState;
  activeTag: string | null;
  setActiveTag: (t: string | null) => void;
  setFocus: (c: ClaimCheck | null) => void;
  onRetry: (provider?: string) => void;
  lineage?: AnswerLineage;
  lineageFailed?: boolean;
  stored?: TraceSummary;
}) {
  const openTrace = useApp((s) => s.openTrace);
  const developerTools = useApp((s) => s.developerTools);
  const navigate = useNavigate();
  const streaming = state.status === "retrieving" || state.status === "streaming";
  const claims = Object.values(state.claims);
  const counts = { supported: 0, partial: 0, unsupported: 0 };
  claims.forEach((c) => counts[c.verdict]++);
  const traceId = state.done?.trace_id ?? state.retrieval?.trace_id;
  const standing = lineageFailed ? standingOf(undefined) : lineage && standingOf(lineage);
  const standings = claims.filter((c) => c.verdict === "supported").map((c) => stateIn(standing, c.sentence_index));
  const changed = standings.filter(isShaken).length;
  const unsure = standings.filter((s) => s === "unknown").length;
  const holding = counts.supported - changed - unsure;
  const final = state.final?.ok ? state.final : null;
  const repairs = final?.status === "verified" ? state.done?.repairs : undefined;
  const corrected = repairedOnly(repairs);
  const withheld = final?.status === "verified" ? withheldCount(claims, repairs) : 0;
  const draft = (
    <AnswerText
      answer={state.answer}
      claims={state.claims}
      streaming={streaming}
      onCite={(t) => {
        if (activeTag !== t) sendSignal(state, "open_source", t);
        setActiveTag(activeTag === t ? null : t);
      }}
      activeTag={activeTag}
      onFocusClaim={setFocus}
      suspect={state.retrieval?.suspect ?? []}
      standing={standing}
    />
  );
  const lost = state.status === "incomplete" ? "Connection lost before checking finished." : state.status === "error" ? (!developerTools && PROBLEMS[state.problem ?? ""]) || state.error : null;

  const next = state.failedModel?.next;

  return (
    <article aria-live="polite" aria-busy={streaming} className="space-y-5">
      <div className="border-l border-fg pl-4">
        <p className="label-mono mb-1.5">{ASK_TEXT.question}</p>
        <h1 className="text-[1.375rem] font-normal leading-7 tracking-tight">{state.query}</h1>
      </div>
      {state.status === "retrieving" && <p className="label-mono animate-pulse-soft text-muted">{ASK_TEXT.searchingYourDocuments}</p>}
      {state.failedModel && (
        <div className="space-y-3" data-testid="failed-model">
          <ErrorNote error={state.failedModel.message} />
          {next && !streaming && (
            <Button size="sm" variant="outline" onClick={() => onRetry(next.provider)}>
              {ASK_TEXT.tryNext(next.name, next.model, next.local ? ASK_TEXT.onThisComputer : ASK_TEXT.online)}
            </Button>
          )}
        </div>
      )}
      {state.abstain && (
        <div className="flex gap-3 border border-partial/40 bg-partial/10 p-4">
          <CircleSlash className="mt-0.5 size-5 shrink-0 text-partial" />
          <div>
            <p className="font-medium text-partial">{ASK_TEXT.notAnsweredTitle}{developerTools && `: ${state.abstain.reason.replace(/_/g, " ")}`}</p>
            <p className="mt-1 text-sm text-muted">{(!developerTools && PLAIN_ABSTAIN[state.abstain.reason]) || state.abstain.message}</p>
            {developerTools && (state.abstain.reason === "weak_retrieval" || state.abstain.reason === "unsupported_answer") && (
              <p className="mt-1 text-xs text-faint">{ASK_TEXT.belowThreshold(formatScore(state.abstain.confidence, 2))}</p>
            )}
            <p className="mt-2 text-xs"><HelpTopicLink topic="not-found">{ASK_TEXT.whyDoesThisHappen}</HelpTopicLink></p>
          </div>
        </div>
      )}
      {streaming && state.answer && (
        <div className="space-y-2" data-testid="draft">
          <p className="label-mono animate-pulse-soft text-muted">{ASK_TEXT.draftChecking}</p>
          {draft}
        </div>
      )}
      {final?.status === "verified" && withheld === 0 && corrected.length === 0 && draft}
      {final?.status === "verified" && (withheld > 0 || corrected.length > 0) && (
        <>
          <p className="whitespace-pre-wrap leading-7" data-testid="verified-answer">
            <CorrectedText text={final.text} repairs={repairs} />
          </p>
          {corrected.length > 0 && <Originals repairs={corrected} />}
          {withheld > 0 && (
            <>
              <p className="text-xs text-muted">
                {ASK_TEXT.withheldNote(withheld)}
              </p>
              <Unverified label={ASK_TEXT.showWithheld(withheld)}>{draft}</Unverified>
            </>
          )}
        </>
      )}
      {final?.status === "provisional" && (
        <div className="space-y-2">
          <Badge tone="partial">{ASK_TEXT.notCheckedYet}</Badge>
          {draft}
        </div>
      )}
      {final?.status === "verified" && <p className="text-xs text-muted"><HelpTopicLink topic="marks">{ASK_TEXT.whatTheMarksMean}</HelpTopicLink></p>}
      {final?.status === "abstained" && state.answer && <Unverified label={ASK_TEXT.showUnverifiedDraft}>{draft}</Unverified>}
      {lost && (
        <div className="space-y-3">
          {!state.failedModel && <ErrorNote error={lost} />}
          <Button size="sm" variant="outline" onClick={() => onRetry()}>
            {ASK_TEXT.retry}
          </Button>
          {state.answer && <Unverified label={ASK_TEXT.showUnverifiedDraft}>{draft}</Unverified>}
        </div>
      )}
      {lineageFailed && <SourcesUnknown />}
      {stored && <AnswerChange answer={stored} lineage={lineage} />}
      {(state.done || claims.length > 0) && (
        <div className="flex flex-wrap items-end gap-x-8 gap-y-3 border-t border-line pt-4">
          {developerTools && <Meter label={ASK_TEXT.confidence} value={state.done?.confidence} tone="var(--fg)" />}
          <Meter label={ASK_TEXT.backedBySources} value={state.done?.coverage} tone="var(--supported)" />
          <div className="flex gap-1.5">
            {(holding > 0 || counts.supported === 0) && <Badge tone="supported">{ASK_TEXT.supported(holding)}</Badge>}
            {unsure > 0 && <Badge>{`${unsure} ${STATE_LABEL.unknown.toLowerCase()}`}</Badge>}
            {changed > 0 && <Badge tone="partial">{ASK_TEXT.changedSource(changed)}</Badge>}
            {counts.partial > 0 && <Badge tone="partial">{ASK_TEXT.partial(counts.partial)}</Badge>}
            {counts.unsupported > 0 && <Badge tone="unsupported">{ASK_TEXT.unsupported(counts.unsupported)}</Badge>}
          </div>
        </div>
      )}
      {state.done && traceId && (
        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="outline" onClick={() => openTrace(traceId)}>
            <ScrollText /> {developerTools ? ASK_TEXT.trace : ASK_TEXT.details}
          </Button>
          {developerTools && (
            <Button size="sm" variant="outline" onClick={() => navigate({ to: "/observatory", search: { trace: traceId, mode: "replay" } })}>
              <Orbit />{" "}{ASK_TEXT.observatory}
            </Button>
          )}
          <span className="font-mono text-[0.6875rem] text-faint">
            {developerTools && `${state.done.generator} · `}{formatMs(state.done.timings.total_ms)}
          </span>
          <div className="ml-auto">{backend().mode === "live" && <Feedback traceId={traceId} />}</div>
        </div>
      )}
      {state.done && traceId && backend().mode === "live" && claims.length > 0 && (
        <section aria-label={ASK_TEXT.judgeClaims} className="space-y-3 border-t border-line pt-4">
          <SectionTitle>{ASK_TEXT.judgeEachClaim}</SectionTitle>
          <ol className="space-y-3">
            {claims.map((c) => (
              <li key={c.sentence_index} className="border border-line p-3">
                <p className="text-sm leading-6">{c.sentence}</p>
                <div className="mt-2">
                  <ClaimJudge
                    traceId={traceId}
                    sentenceIndex={c.sentence_index}
                    sources={(state.retrieval?.sources ?? []).map((s) => ({ tag: s.tag, text: s.text }))}
                  />
                </div>
              </li>
            ))}
          </ol>
        </section>
      )}
      {state.done && fallbackHint(state.done.generator, developerTools) && (
        <p className="border-l-2 border-line pl-3 text-[0.75rem] text-muted" data-testid="fallback-hint">
          {hintParts(fallbackHint(state.done.generator, developerTools) ?? "").map((part, i) =>
            part.code ? (
              <code key={i} className="whitespace-nowrap font-mono text-fg">
                {part.text}
              </code>
            ) : (
              part.text
            ),
          )}
        </p>
      )}
    </article>
  );
}

function Recent({ onPick }: { onPick: (q: string) => void }) {
  const { collection } = useCollection();
  const traces = useTraces(collection?.id);
  const changes = useAnswerChanges();
  const changed = new Set(changes.data?.filter((c) => c.sentences.some(isShaken)).map((c) => c.answer_id));
  const openTrace = useApp((s) => s.openTrace);
  const developerTools = useApp((s) => s.developerTools);
  const answers = (traces.data ?? []).filter((t) => t.kind === "answer").slice(0, 8);
  if (!answers.length) return null;
  return (
    <section className="mt-10">
      <SectionTitle>{ASK_TEXT.recentQuestions}</SectionTitle>
      <ul className="brackets panel divide-y divide-line">
        {answers.map((t, i) => (
          <li key={t.id} className="group flex items-center gap-3 px-3 py-2 text-sm transition-colors hover:bg-raised/60">
            <span className="tabular w-5 font-mono text-[0.625rem] text-faint">{String(i + 1).padStart(2, "0")}</span>
            <button type="button" className="min-w-0 flex-1 truncate text-left transition-transform group-hover:translate-x-0.5" onClick={() => onPick(t.query)}>
              {t.query}
            </button>
            {t.abstained ? (
              <Badge tone="partial">{ASK_TEXT.notAnswered}</Badge>
            ) : changed.has(t.id) ? (
              <Badge tone="partial">{ASK_TEXT.sourceChanged}</Badge>
            ) : (
              <Badge>{ASK_TEXT.evidenceWhenWritten(percent(t.coverage))}</Badge>
            )}
            <span className="hidden font-mono text-[0.6875rem] text-faint sm:inline">{timeAgo(t.created_at)}</span>
            <Button size="sm" variant="ghost" aria-label={developerTools ? ASK_TEXT.openTrace : ASK_TEXT.openDetails} onClick={() => openTrace(t.id)}>
              <ScrollText />
            </Button>
          </li>
        ))}
      </ul>
      {changes.isError && <SourcesUnknown className="mt-3" />}
    </section>
  );
}

export function AskScreen() {
  const { collection, isLoading } = useCollection();
  const developerTools = useApp((s) => s.developerTools);
  const indexes = useIndexes(collection?.id);
  const { state, ask, stop } = useAsk();
  const [query, setQuery] = useState("");
  const [rerank, setRerank] = useState(false);
  const [chosenIndex, setIndexId] = useState<string>("");
  const indexId = listedChoice(chosenIndex, indexes.data);
  const [activeTag, setActiveTag] = useState<string | null>(null);
  const [focus, setFocus] = useState<ClaimCheck | null>(null);
  const streaming = state.status === "retrieving" || state.status === "streaming";
  const fieldIndex = indexId || collection?.default_index_id || undefined;
  useProjection(fieldIndex);

  const submit = (e?: FormEvent, q = query, provider?: string) => {
    e?.preventDefault();
    if (!q.trim() || !collection) return;
    setActiveTag(null);
    ask({ collection: collection.id, query: q.trim(), rerank, index_id: indexId || undefined, provider });
  };

  const question = useApp((s) => s.question);
  const takeQuestion = useApp((s) => s.takeQuestion);
  const field = useRef<HTMLTextAreaElement>(null);
  const [repeated, setRepeated] = useState<typeof question>(null);
  if (question && question !== repeated) {
    setRepeated(question);
    setQuery(question.query);
    setActiveTag(null);
  }
  useEffect(() => {
    const again = takeQuestion();
    if (!again) return;
    void ask(again);
    field.current?.focus();
  }, [question, takeQuestion, ask]);

  const answerId = state.done && Object.keys(state.claims).length ? state.done.trace_id : null;
  const lineage = useLineage(answerId);
  const stored = useTraces(answerId ? collection?.id : undefined).data?.find((t) => t.id === answerId);

  const hitsByChunk = useMemo(() => {
    const map = new Map<string, Hit>();
    state.retrieval?.hits.forEach((h) => map.set(h.chunk.id, h));
    return map;
  }, [state.retrieval]);

  const evidenceFor = (tag: string) =>
    Object.values(state.claims).flatMap((c) => c.evidence.filter((e) => e.source_tag === tag).map((e) => e.text));

  return (
    <div className="mx-auto max-w-[1480px] space-y-5 px-6 py-6">
      <ScreenHeader index="01" title={ASK_TEXT.ask} heading={false} caption={ASK_TEXT.everySentenceIsLinked}>
        <Stat label={ASK_TEXT.collection} value={collection?.name ?? "–"} />
        <Stat label={ASK_TEXT.documents} value={collection?.document_count.toLocaleString() ?? "–"} />
        {developerTools && <Stat label={ASK_TEXT.indexes} value={indexes.data?.length ?? "–"} />}
      </ScreenHeader>
      <div className="grid gap-8 lg:grid-cols-[minmax(0,1fr)_380px]">
      <div className="min-w-0">
        <Suspense fallback={fieldFallback}>
          <CorpusField indexId={fieldIndex} state={state} activeTag={activeTag} onPickTag={setActiveTag} />
        </Suspense>
        <form onSubmit={submit} className="brackets mt-3 border border-line-strong bg-bg/80 p-2 backdrop-blur-md transition-[border-color,box-shadow] focus-within:border-fg focus-within:shadow-[0_0_32px_-12px_var(--fg)]">
          <label htmlFor="question" className="sr-only">{ASK_TEXT.question2}</label>
          <Textarea
            ref={field}
            id="question"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (submitsQuestion(e)) submit(e);
            }}
            placeholder={collection ? ASK_TEXT.askCollection(collection.name) : isLoading ? ASK_TEXT.loadingCollections : ASK_TEXT.createACollectionIn}
            className="border-0 bg-transparent text-[0.9375rem] focus-visible:ring-0"
            rows={2}
          />
          <div className="flex flex-wrap items-center gap-3 px-2 pb-1">
            {developerTools && (
              <>
                <label className="flex items-center gap-2 text-xs text-muted">
                  <Switch checked={rerank} onCheckedChange={setRerank} aria-label={ASK_TEXT.rerank} />{" "}{ASK_TEXT.rerank}
                </label>
                <Select aria-label={ASK_TEXT.index} className="h-7 w-auto max-w-56 font-mono text-xs" value={indexId} onChange={(e) => setIndexId(e.target.value)}>
                  <option value="">{ASK_TEXT.defaultIndex}</option>
                  {(indexes.data ?? []).map((i) => (
                    <option key={i.id} value={i.id}>
                      {i.pipeline || i.chunker} · {i.embedder}
                    </option>
                  ))}
                </Select>
              </>
            )}
            <span className="hidden text-[0.6875rem] text-faint sm:inline">
              <Kbd>{ASK_TEXT.enter}</Kbd>{" "}{ASK_TEXT.toAsk}
            </span>
            <div className="ml-auto">
              {streaming ? (
                <Button type="button" size="sm" variant="subtle" onClick={stop}>
                  <Square />{" "}{ASK_TEXT.stop}
                </Button>
              ) : (
                <Button type="submit" size="sm" disabled={!query.trim() || !collection}>
                  <ArrowUp />{" "}{ASK_TEXT.ask}
                </Button>
              )}
            </div>
          </div>
        </form>

        <div className="mt-8">
          {state.status === "idle" ? (
            <ul className="grid gap-3 sm:grid-cols-3">
              {PRINCIPLES.map(({ icon: Icon, title, body }, i) => (
                <li key={title} {...tilt} className="tilt animate-rise border border-line bg-surface/60 p-4 backdrop-blur-sm" style={{ animationDelay: `${i * 80}ms` }}>
                  <div className="flex items-center justify-between">
                    <Icon className="size-4 stroke-[1.5]" />
                    <span className="label-mono">0{i + 1}</span>
                  </div>
                  <p className="hud-title mt-5">{title}</p>
                  <p className="mt-1 text-xs leading-5 text-muted">{body}</p>
                </li>
              ))}
            </ul>
          ) : (
            <AnswerPanel
              state={state}
              activeTag={activeTag}
              setActiveTag={setActiveTag}
              setFocus={setFocus}
              onRetry={(provider) => submit(undefined, state.query, provider)}
              lineage={lineage.data}
              lineageFailed={lineage.isError}
              stored={stored}
            />
          )}
        </div>
        <Recent onPick={(q) => (setQuery(q), submit(undefined, q))} />
      </div>

      <aside aria-label={ASK_TEXT.sources} className="min-w-0 lg:sticky lg:top-6 lg:max-h-[calc(100vh-7rem)] lg:overflow-y-auto">
        <SectionTitle>
          {ASK_TEXT.sources} {state.retrieval && developerTools && <span className="normal-case tracking-normal">· {ASK_TEXT.packed(state.retrieval.sources.length, state.retrieval.hits.length)}</span>}
        </SectionTitle>
        {!state.retrieval ? (
          <p className="border border-dashed border-line px-4 py-8 text-center text-xs leading-5 text-faint">{ASK_TEXT.sourcesAppearHereBefore}</p>
        ) : (
          <ul className="space-y-3">
            {state.retrieval.sources.map((s) => (
              <SourceCard
                key={s.tag}
                source={s}
                hit={s.chunk_ids.map((id) => hitsByChunk.get(id)).find(Boolean)}
                evidence={evidenceFor(s.tag)}
                active={activeTag === s.tag}
                focused={!!focus?.cited.includes(s.tag)}
                onSelect={() => {
                  if (activeTag !== s.tag) sendSignal(state, "open_source", s.tag);
                  setActiveTag(activeTag === s.tag ? null : s.tag);
                }}
                onCopy={() => sendSignal(state, "copy_span", s.tag)}
              />
            ))}
          </ul>
        )}
        {developerTools && state.retrieval && (
          <Tooltip content="Signals feed the calibrated abstention decision.">
            <p className="mt-4 font-mono text-[0.6875rem] text-faint">
              {ASK_TEXT.signals(formatScore(state.retrieval.signals.top_score), formatScore(state.retrieval.signals.gap), formatMs(state.retrieval.timings.total_ms))}
            </p>
          </Tooltip>
        )}
      </aside>
      </div>
    </div>
  );
}
