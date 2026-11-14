import type { ClaimCheck, StageTimings, Verdict } from "@/api/types";

export const PHASES = [
  { key: "probe", label: "Embed", hint: "The question is embedded; the probe appears among the chunks." },
  { key: "dense", label: "Dense", hint: "Nearest chunks by embedding similarity light up." },
  { key: "keyword", label: "BM25", hint: "Chunks matching the query terms light up; it runs alongside dense." },
  { key: "fusion", label: "Fusion", hint: "Reciprocal rank fusion pulls the selected chunks in around the probe." },
  { key: "rerank", label: "Rerank", hint: "The cross-encoder reorders the orbit; inner rings rank higher." },
  { key: "pack", label: "Pack", hint: "Chunks that fit the token budget stay on the inner ring." },
  { key: "generate", label: "Generate", hint: "The answer streams; each finished sentence is checked against its sources." },
  { key: "verify", label: "Verify", hint: "Cited chunks turn supported, partial or unsupported as their sentence is judged." },
] as const;

export type PhaseKey = (typeof PHASES)[number]["key"];

export interface Span {
  start: number;
  end: number;
  ms: number;
}

export interface ClaimMark {
  at: number;
  tags: string[];
  verdict: Verdict;
}

export interface Timeline {
  phases: Partial<Record<PhaseKey, Span>>;
  claims: ClaimMark[];
  abstainAt: number | null;
  total: number;
}

export const FLOOR_S = 0.18;
export const RETRIEVAL_S = 2.4;
export const GENERATE_S = 4;

export function scaleFor(t: StageTimings) {
  const critical = Math.max(t.embed_ms + t.dense_ms, t.keyword_ms) + t.fusion_ms + t.rerank_ms + t.pack_ms;
  return RETRIEVAL_S / Math.max(critical, 1);
}

const span = (start: number, ms: number, k: number): Span => ({ start, end: start + FLOOR_S + ms * k, ms });

export function retrievalPhases(t: StageTimings, k = scaleFor(t)): Partial<Record<PhaseKey, Span>> {
  const probe = span(0, t.embed_ms, k);
  const dense = span(probe.end, t.dense_ms, k);
  const keyword = span(0, t.keyword_ms, k);
  const fusion = span(Math.max(dense.end, keyword.end), t.fusion_ms, k);
  const rerank = t.rerank_ms > 0 ? span(fusion.end, t.rerank_ms, k) : undefined;
  const pack = span((rerank ?? fusion).end, t.pack_ms, k);
  return { probe, dense, keyword, fusion, ...(rerank ? { rerank } : {}), pack };
}

export function retrievalEnd(phases: Partial<Record<PhaseKey, Span>>) {
  return phases.pack?.end ?? 0;
}

function finish(phases: Partial<Record<PhaseKey, Span>>, claims: ClaimMark[], abstainAt: number | null): Timeline {
  const ends = [...Object.values(phases).map((p) => p.end), ...claims.map((c) => c.at), abstainAt ?? 0];
  return { phases, claims, abstainAt, total: Math.max(0, ...ends) };
}

export function traceTimeline(trace: {
  timings: StageTimings;
  claims: ClaimCheck[];
  answer?: string | null;
  abstained: boolean;
  abstain?: unknown;
}): Timeline {
  const phases = retrievalPhases(trace.timings);
  const packed = retrievalEnd(phases);
  const stage = (trace.abstain as { stage?: string } | null | undefined)?.stage;
  const early = trace.abstained && stage !== "generation" && stage !== "verification";
  if (early) return finish(phases, [], packed + 0.3);
  const t = trace.timings;
  const genMs = Math.max(t.generate_ms, t.first_token_ms);
  const generate = genMs > 0 ? { start: packed, end: packed + GENERATE_S, ms: genMs } : undefined;
  const length = Math.max(1, trace.answer?.length ?? Math.max(1, ...trace.claims.map((c) => c.end)));
  const window = generate ? GENERATE_S : 1.2;
  const claims = [...trace.claims]
    .sort((a, b) => a.end - b.end)
    .map((c) => ({ at: packed + Math.min(1, c.end / length) * window + 0.15, tags: c.cited, verdict: c.verdict }));
  const verifyEnd = Math.max(packed + window, ...claims.map((c) => c.at + 0.4));
  const verify = trace.claims.length ? { start: packed + 0.15, end: verifyEnd, ms: t.verify_ms } : undefined;
  return finish(
    { ...phases, ...(generate ? { generate } : {}), ...(verify ? { verify } : {}) },
    claims,
    trace.abstained ? verifyEnd + 0.2 : null,
  );
}

export interface LiveEvent {
  at: number;
  claim?: ClaimCheck;
  abstain?: boolean;
  done?: boolean;
}

export function liveTimeline(timings: StageTimings, events: LiveEvent[], now: number): Timeline {
  const phases = retrievalPhases(timings);
  const packed = retrievalEnd(phases);
  const claims = events.flatMap((e) => (e.claim ? [{ at: Math.max(e.at, packed + 0.15), tags: e.claim.cited, verdict: e.claim.verdict }] : []));
  const abstain = events.find((e) => e.abstain);
  const done = events.find((e) => e.done);
  const streaming = !done && !abstain;
  const generate = { start: packed, end: Math.max(packed + 0.2, done ? Math.max(done.at, packed + 0.2) : Math.max(now, packed + 0.2)), ms: timings.generate_ms };
  const verify = claims.length ? { start: packed + 0.15, end: Math.max(...claims.map((c) => c.at + 0.4)), ms: timings.verify_ms } : undefined;
  return finish(
    { ...phases, ...(streaming || timings.generate_ms > 0 || claims.length ? { generate } : {}), ...(verify ? { verify } : {}) },
    claims,
    abstain ? Math.max(abstain.at, packed + 0.2) : null,
  );
}

export function progress(span: Span | undefined, clock: number) {
  if (!span) return 0;
  if (span.end <= span.start) return clock >= span.start ? 1 : 0;
  return Math.min(1, Math.max(0, (clock - span.start) / (span.end - span.start)));
}

export function phaseAt(timeline: Timeline, clock: number): PhaseKey | "abstain" | "done" | null {
  if (timeline.abstainAt !== null && clock >= timeline.abstainAt) return "abstain";
  let current: PhaseKey | null = null;
  for (const p of PHASES) {
    const s = timeline.phases[p.key];
    if (s && clock >= s.start) current = p.key;
  }
  if (clock >= timeline.total && timeline.total > 0) return "done";
  return current;
}

export function phaseHint(phase: string | null) {
  if (phase === "abstain") return "Evidence fell below the calibrated threshold, so the engine abstains and the form collapses.";
  if (phase === "done") return "Settled. Hover or click a particle to read its passage.";
  return PHASES.find((p) => p.key === phase)?.hint ?? "Waiting for the first stage.";
}
