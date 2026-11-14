import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { backend } from "@/api/backend-context";
import { useJobs } from "@/api/queries";
import type { Source, StageTimings, TraceRecord } from "@/api/types";
import type { ProjectionBuffer } from "@/lib/projection";
import type { AskState } from "@/lib/use-ask";
import { queryAnchor, type Located } from "../model";
import { prefersReducedMotion } from "../palette";
import type { Clock, EngineInput, Ingest } from "./driver";
import { chunkTags, emptyLayer, queryLayer } from "./roles";
import { useFieldSettings } from "./settings";
import { liveTimeline, phaseAt, traceTimeline, type LiveEvent, type Timeline } from "./timeline";

const IDLE: Ingest = { active: false, progress: 0 };
const DONE = new Set(["succeeded", "failed", "cancelled", "canceled"]);

export function useIngest(collectionId: string | undefined, indexId: string | undefined): Ingest {
  const live = backend().mode === "live";
  const jobs = useJobs(live && !!collectionId);
  const client = useQueryClient();
  const running = (jobs.data ?? []).find((j) => j.kind === "ingest" && j.collection_id === collectionId && !DONE.has(j.status));
  const active = !!running;
  const [wasActive, setWasActive] = useState(active);
  const [finished, setFinished] = useState(0);
  if (wasActive !== active) {
    setWasActive(active);
    if (!active) setFinished((n) => n + 1);
  }
  useEffect(() => {
    if (!finished || !indexId) return;
    client.invalidateQueries({ queryKey: ["projection-meta", indexId] });
    client.invalidateQueries({ queryKey: ["projection", indexId] });
    client.invalidateQueries({ queryKey: ["indexes"] });
  }, [finished, indexId, client]);
  return useMemo(() => (running ? { active: true, progress: running.progress } : IDLE), [running]);
}

export function useArrivals(buffer: ProjectionBuffer | undefined, indexId: string | undefined) {
  const [seen, setSeen] = useState<{ buffer?: ProjectionBuffer; index?: string; previous?: ProjectionBuffer }>({});
  if (buffer !== seen.buffer) setSeen({ buffer, index: indexId, previous: seen.index === indexId ? seen.buffer : undefined });
  return useMemo(() => {
    const prev = seen.previous;
    if (!buffer || !prev) return null;
    const known = new Set(prev.pks);
    const fresh = new Uint8Array(buffer.count);
    let any = false;
    buffer.pks.forEach((pk, i) => {
      if (!known.has(pk)) {
        fresh[i] = 1;
        any = true;
      }
    });
    return any ? fresh : null;
  }, [buffer, seen.previous]);
}

export function useClock(key: string | undefined) {
  const clock = useRef<Clock>({ clock: 0, playing: true });
  useEffect(() => {
    clock.current = { clock: 0, playing: true };
  }, [key]);
  return clock;
}

export function usePlayhead(timeline: Timeline | null, clock: RefObject<Clock>) {
  const [state, setState] = useState({ clock: 0, playing: true });
  useEffect(() => {
    if (!timeline) return;
    const id = setInterval(() => {
      const c = clock.current;
      setState((s) => (Math.abs(s.clock - c.clock) < 0.02 && s.playing === c.playing ? s : { clock: c.clock, playing: c.playing }));
    }, 100);
    return () => clearInterval(id);
  }, [timeline, clock]);
  return { ...state, phase: timeline ? phaseAt(timeline, state.clock) : null };
}

function layerFor(count: number, buffer: ProjectionBuffer | undefined, located: Located[], sources: Source[], timeline: Timeline | null) {
  const anchor = buffer && located.length ? queryAnchor(buffer, located) : null;
  if (!anchor || !timeline) return emptyLayer(count);
  return queryLayer(count, located, anchor, chunkTags(sources), timeline.claims);
}

function useInput(timeline: Timeline | null, buffer: ProjectionBuffer | undefined, located: Located[], sources: Source[], key: string | undefined, ingest: Ingest, fresh: Uint8Array | null): EngineInput {
  const count = buffer?.count ?? 0;
  const layer = useMemo(() => layerFor(count, buffer, located, sources, timeline), [count, buffer, located, sources, timeline]);
  const clock = useClock(key);
  const { density, paused } = useFieldSettings();
  const [still] = useState(prefersReducedMotion);
  return { timeline, layer, clock, fresh, ingest, paused, still, density };
}

export function useTraceEngine(trace: TraceRecord | undefined, buffer: ProjectionBuffer | undefined, located: Located[], ingest: Ingest, fresh: Uint8Array | null) {
  const timeline = useMemo(() => (trace && located.length ? traceTimeline(trace) : null), [trace, located.length]);
  const sources = useMemo(() => trace?.sources ?? [], [trace]);
  return useInput(timeline, buffer, located, sources, trace?.id, ingest, fresh);
}

function liveEvents(state: AskState): { timings: StageTimings; events: LiveEvent[] } | null {
  const first = state.events.findIndex((e) => e.type === "retrieval");
  if (first < 0 || !state.retrieval) return null;
  const t0 = state.stamps[first] ?? 0;
  const events: LiveEvent[] = [];
  state.events.forEach((e, i) => {
    const at = ((state.stamps[i] ?? t0) - t0) / 1000;
    if (e.type === "claim_check") {
      const { type, ...claim } = e;
      events.push({ at, claim });
    } else if (e.type === "abstain") events.push({ at, abstain: true });
    else if (e.type === "done") events.push({ at, done: true });
  });
  return { timings: state.retrieval.timings, events };
}

export function useLiveEngine(state: AskState, buffer: ProjectionBuffer | undefined, located: Located[], ingest: Ingest, fresh: Uint8Array | null) {
  const live = useMemo(() => liveEvents(state), [state]);
  const timeline = useMemo(() => (live && located.length ? liveTimeline(live.timings, live.events, live.events.at(-1)?.at ?? 0) : null), [live, located.length]);
  const sources = useMemo(() => state.retrieval?.sources ?? [], [state.retrieval]);
  return useInput(timeline, buffer, located, sources, state.retrieval?.trace_id, ingest, fresh);
}
