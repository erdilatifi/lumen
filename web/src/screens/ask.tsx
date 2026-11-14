import { useMutation } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { ArrowUp, CircleSlash, Orbit, ScrollText, Square, ThumbsDown, ThumbsUp, FileX } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { useCollection, useIndexes, useTraces } from "@/api/queries";
import type { ClaimCheck, Hit, Source } from "@/api/types";
import { AnswerText } from "@/components/answer";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Select, Textarea } from "@/components/ui/input";
import { Empty, ErrorNote, Kbd, SectionTitle } from "@/components/ui/misc";
import { Switch } from "@/components/ui/switch";
import { Tooltip } from "@/components/ui/tooltip";
import { cn, formatMs, formatScore, percent, timeAgo } from "@/lib/utils";
import { useAsk, type AskState } from "@/lib/use-ask";
import { useApp } from "@/state/app";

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
      <mark key={s} className="rounded-sm bg-supported/15 px-0.5 text-fg ring-1 ring-supported/30">
        {text.slice(s, e)}
      </mark>,
    );
    cursor = e;
  }
  out.push(text.slice(cursor));
  return out;
}

function SourceCard({
  source,
  hit,
  evidence,
  active,
  focused,
  onSelect,
}: {
  source: Source;
  hit?: Hit;
  evidence: string[];
  active: boolean;
  focused: boolean;
  onSelect: () => void;
}) {
  const ref = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (active) ref.current?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }, [active]);
  const brightness = Math.max(0.35, Math.min(1, source.score * 1.15));
  return (
    <li
      ref={ref}
      className={cn(
        "rounded-lg border bg-surface p-3 transition-shadow",
        active ? "glow-dense border-dense/60" : focused ? "border-supported/50" : "border-line",
      )}
    >
      <button type="button" onClick={onSelect} className="flex w-full items-start gap-2 text-left">
        <Badge tone="fused" style={{ opacity: brightness }}>{source.tag}</Badge>
        <div className="min-w-0 flex-1">
          <div className="truncate font-mono text-[11px] text-muted">{hit?.document_uri ?? source.document_id}</div>
          {hit && hit.chunk.heading_path.length > 0 && (
            <div className="truncate text-xs text-faint">{hit.chunk.heading_path.slice(-2).join(" › ")}</div>
          )}
        </div>
        <span className="tabular font-mono text-[11px] text-faint">{formatScore(source.score)}</span>
      </button>
      <p className={cn("mt-2 text-xs leading-5 text-muted", !active && "line-clamp-5")}>{highlight(source.text, evidence)}</p>
      {hit && (
        <div className="mt-2 flex flex-wrap gap-1.5">
          {hit.dense_rank != null && <Badge tone="dense">dense #{hit.dense_rank + 1}</Badge>}
          {hit.keyword_rank != null && <Badge tone="keyword">bm25 #{hit.keyword_rank + 1}</Badge>}
          {hit.rerank_score != null && <Badge>rerank {formatScore(hit.rerank_score, 2)}</Badge>}
          <Badge className="ml-auto">{source.start}..{source.end}</Badge>
        </div>
      )}
    </li>
  );
}

function Meter({ label, value, tone }: { label: string; value: number | null | undefined; tone: string }) {
  return (
    <div className="flex items-center gap-2 text-xs">
      <span className="w-20 text-muted">{label}</span>
      <div className="h-1.5 w-28 overflow-hidden rounded-full bg-raised">
        <div className="h-full rounded-full transition-[width] duration-500" style={{ width: `${(value ?? 0) * 100}%`, background: tone }} />
      </div>
      <span className="tabular w-10 font-mono text-muted">{percent(value)}</span>
    </div>
  );
}

function Feedback({ traceId }: { traceId: string }) {
  const [sent, setSent] = useState<string | null>(null);
  const send = useMutation({
    mutationFn: (verdict: string) => backend().feedback(traceId, verdict),
    onSuccess: (_, verdict) => setSent(verdict),
  });
  if (sent) return <span className="text-xs text-muted">Thanks. Recorded as “{sent.replace("_", " ")}”.</span>;
  return (
    <div className="flex items-center gap-1">
      <span className="mr-1 text-xs text-faint">Was this right?</span>
      <Button size="sm" variant="ghost" onClick={() => send.mutate("helpful")} aria-label="Helpful"><ThumbsUp /></Button>
      <Button size="sm" variant="ghost" onClick={() => send.mutate("wrong")} aria-label="Wrong"><ThumbsDown /></Button>
      <Button size="sm" variant="ghost" onClick={() => send.mutate("wrong_source")} aria-label="Wrong source"><FileX /></Button>
      {send.error && <span className="text-xs text-unsupported">{send.error.message}</span>}
    </div>
  );
}

function AnswerPanel({ state, activeTag, setActiveTag, setFocus }: { state: AskState; activeTag: string | null; setActiveTag: (t: string | null) => void; setFocus: (c: ClaimCheck | null) => void }) {
  const openTrace = useApp((s) => s.openTrace);
  const navigate = useNavigate();
  const streaming = state.status === "retrieving" || state.status === "streaming";
  const claims = Object.values(state.claims);
  const counts = { supported: 0, partial: 0, unsupported: 0 };
  claims.forEach((c) => counts[c.verdict]++);
  const traceId = state.done?.trace_id ?? state.retrieval?.trace_id;

  return (
    <article aria-live="polite" aria-busy={streaming} className="space-y-5">
      <h1 className="text-xl font-medium tracking-tight">{state.query}</h1>
      {state.status === "retrieving" && <p className="animate-pulse-soft text-sm text-muted">Retrieving evidence…</p>}
      {state.abstain && (
        <div className="flex gap-3 rounded-lg border border-partial/40 bg-partial/10 p-4">
          <CircleSlash className="mt-0.5 size-5 shrink-0 text-partial" />
          <div>
            <p className="font-medium text-partial">Not answered: {state.abstain.reason.replace(/_/g, " ")}</p>
            <p className="mt-1 text-sm text-muted">{state.abstain.message}</p>
            <p className="mt-1 text-xs text-faint">Confidence {formatScore(state.abstain.confidence, 2)} is below the calibrated threshold.</p>
          </div>
        </div>
      )}
      {state.answer && (
        <AnswerText
          answer={state.answer}
          claims={state.claims}
          streaming={streaming}
          onCite={(t) => setActiveTag(activeTag === t ? null : t)}
          activeTag={activeTag}
          onFocusClaim={setFocus}
        />
      )}
      <ErrorNote error={state.error} />
      {(state.done || claims.length > 0) && (
        <div className="flex flex-wrap items-center gap-x-6 gap-y-3 border-t border-line pt-4">
          <Meter label="Confidence" value={state.done?.confidence} tone="var(--dense)" />
          <Meter label="Evidence" value={state.done?.coverage} tone="var(--supported)" />
          <div className="flex gap-1.5">
            <Badge tone="supported">{counts.supported} supported</Badge>
            {counts.partial > 0 && <Badge tone="partial">{counts.partial} partial</Badge>}
            {counts.unsupported > 0 && <Badge tone="unsupported">{counts.unsupported} unsupported</Badge>}
          </div>
        </div>
      )}
      {state.done && traceId && (
        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="outline" onClick={() => openTrace(traceId)}>
            <ScrollText /> Trace
          </Button>
          <Button size="sm" variant="outline" onClick={() => navigate({ to: "/observatory", search: { trace: traceId, mode: "replay" } })}>
            <Orbit /> Observatory
          </Button>
          <span className="font-mono text-[11px] text-faint">
            {state.done.generator} · {formatMs(state.done.timings.total_ms)}
          </span>
          <div className="ml-auto">{backend().mode === "live" && <Feedback traceId={traceId} />}</div>
        </div>
      )}
    </article>
  );
}

function Recent({ onPick }: { onPick: (q: string) => void }) {
  const { collection } = useCollection();
  const traces = useTraces(collection?.id);
  const openTrace = useApp((s) => s.openTrace);
  const answers = (traces.data ?? []).filter((t) => t.kind === "answer").slice(0, 8);
  if (!answers.length) return null;
  return (
    <section className="mt-10">
      <SectionTitle>Recent questions</SectionTitle>
      <ul className="divide-y divide-line rounded-lg border border-line">
        {answers.map((t) => (
          <li key={t.id} className="flex items-center gap-3 px-3 py-2 text-sm">
            <button type="button" className="min-w-0 flex-1 truncate text-left hover:text-dense" onClick={() => onPick(t.query)}>
              {t.query}
            </button>
            {t.abstained ? <Badge tone="partial">abstained</Badge> : <Badge tone="supported">{percent(t.coverage)} evidence</Badge>}
            <span className="hidden font-mono text-[11px] text-faint sm:inline">{timeAgo(t.created_at)}</span>
            <Button size="sm" variant="ghost" aria-label="Open trace" onClick={() => openTrace(t.id)}>
              <ScrollText />
            </Button>
          </li>
        ))}
      </ul>
    </section>
  );
}

export function AskScreen() {
  const { collection, isLoading } = useCollection();
  const indexes = useIndexes(collection?.id);
  const { state, ask, stop } = useAsk();
  const [query, setQuery] = useState("");
  const [rerank, setRerank] = useState(false);
  const [indexId, setIndexId] = useState<string>("");
  const [activeTag, setActiveTag] = useState<string | null>(null);
  const [focus, setFocus] = useState<ClaimCheck | null>(null);
  const streaming = state.status === "retrieving" || state.status === "streaming";

  const submit = (e?: FormEvent, q = query) => {
    e?.preventDefault();
    if (!q.trim() || !collection) return;
    setActiveTag(null);
    ask({ collection: collection.id, query: q.trim(), rerank, index_id: indexId || undefined });
  };

  const hitsByChunk = useMemo(() => {
    const map = new Map<string, Hit>();
    state.retrieval?.hits.forEach((h) => map.set(h.chunk.id, h));
    return map;
  }, [state.retrieval]);

  const evidenceFor = (tag: string) =>
    Object.values(state.claims).flatMap((c) => c.evidence.filter((e) => e.source_tag === tag).map((e) => e.text));

  return (
    <div className="mx-auto grid max-w-7xl gap-8 px-6 py-8 lg:grid-cols-[minmax(0,1fr)_380px]">
      <div className="min-w-0">
        <form onSubmit={submit} className="rounded-xl border border-line-strong bg-surface p-2 focus-within:border-dense/60 focus-within:ring-2 focus-within:ring-dense/15">
          <label htmlFor="question" className="sr-only">Question</label>
          <Textarea
            id="question"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) submit(e);
            }}
            placeholder={collection ? `Ask ${collection.name} a question` : isLoading ? "Loading collections…" : "Create a collection in Corpus first"}
            className="border-0 bg-transparent text-[15px] focus-visible:ring-0"
            rows={2}
          />
          <div className="flex flex-wrap items-center gap-3 px-2 pb-1">
            <label className="flex items-center gap-2 text-xs text-muted">
              <Switch checked={rerank} onCheckedChange={setRerank} aria-label="Rerank" /> Rerank
            </label>
            <Select aria-label="Index" className="h-7 w-auto max-w-56 font-mono text-xs" value={indexId} onChange={(e) => setIndexId(e.target.value)}>
              <option value="">default index</option>
              {(indexes.data ?? []).map((i) => (
                <option key={i.id} value={i.id}>
                  {i.pipeline || i.chunker} · {i.embedder}
                </option>
              ))}
            </Select>
            <span className="hidden text-[11px] text-faint sm:inline">
              <Kbd>Enter</Kbd> to ask
            </span>
            <div className="ml-auto">
              {streaming ? (
                <Button type="button" size="sm" variant="subtle" onClick={stop}>
                  <Square /> Stop
                </Button>
              ) : (
                <Button type="submit" size="sm" disabled={!query.trim() || !collection}>
                  <ArrowUp /> Ask
                </Button>
              )}
            </div>
          </div>
        </form>

        <div className="mt-8">
          {state.status === "idle" ? (
            <Empty title="Every sentence is checked against its evidence">
              Answers stream with citations. Supported sentences are underlined in green, partly supported in amber and unsupported in rose, each with an icon. When the evidence is too weak, Lumen says so instead of guessing.
            </Empty>
          ) : (
            <AnswerPanel state={state} activeTag={activeTag} setActiveTag={setActiveTag} setFocus={setFocus} />
          )}
        </div>
        <Recent onPick={(q) => (setQuery(q), submit(undefined, q))} />
      </div>

      <aside aria-label="Sources" className="min-w-0 lg:sticky lg:top-6 lg:max-h-[calc(100vh-7rem)] lg:overflow-y-auto">
        <SectionTitle>
          Sources {state.retrieval && <span className="normal-case tracking-normal">· {state.retrieval.sources.length} packed of {state.retrieval.hits.length}</span>}
        </SectionTitle>
        {!state.retrieval ? (
          <p className="text-sm text-faint">Sources appear here as soon as retrieval finishes, before the first token.</p>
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
                onSelect={() => setActiveTag(activeTag === s.tag ? null : s.tag)}
              />
            ))}
          </ul>
        )}
        {state.retrieval && (
          <Tooltip content="Signals feed the calibrated abstention decision.">
            <p className="mt-4 font-mono text-[11px] text-faint">
              top {formatScore(state.retrieval.signals.top_score)} · gap {formatScore(state.retrieval.signals.gap)} · retrieval {formatMs(state.retrieval.timings.total_ms)}
            </p>
          </Tooltip>
        )}
      </aside>
    </div>
  );
}
