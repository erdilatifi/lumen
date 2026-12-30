import { useNavigate } from "@tanstack/react-router";
import { ArrowUpRight, Crosshair } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { Hit, Verdict } from "@/api/types";
import { Figure } from "@/components/ui/misc";
import { PHASE_LABEL, PLAIN_PHASE_LABEL, phaseOf, stagesOf, type Phase, type Stage } from "@/lib/pipeline";
import { indexOfPk } from "@/lib/projection";
import type { AskState } from "@/lib/use-ask";
import { cn, formatScore } from "@/lib/utils";
import { usePalette, useProjection } from "@/observatory/data";
import { useAwake } from "@/observatory/awake";
import { NO_FOCUS, litFocus } from "@/observatory/focus";
import { HoverTip } from "@/observatory/hover-tip";
import { exploreStyle, locateHits, normalisePoint, queryAnchor, reach, replayLinks, replayStyle, sourceVerdicts, verdictTint } from "@/observatory/model";
import { webglAvailable } from "@/observatory/palette";
import { Plane } from "@/observatory/plane";
import { Scene, type Core, type Scan } from "@/observatory/scene";
import { useApp } from "@/state/app";
import type { Flow } from "@/observatory/threads";
import { CORPUS_FIELD_TEXT } from "@/text/corpus-field";

const PACKED = 4;
const CONTEXT_ALPHA = 0.2;
const HOME: [number, number, number] = [0, 0.3, 2.3];
const FLOW: Record<Phase, Flow> = { idle: "none", search: "none", generate: "in", verify: "out", answered: "none", abstained: "none", interrupted: "none" };

function Ladder({ stages }: { stages: Stage[] }) {
  return (
    <ol className="relative grid gap-3" aria-label={CORPUS_FIELD_TEXT.pipelineStages}>
      <span aria-hidden className="absolute bottom-2 left-[3px] top-2 w-px bg-line-strong" />
      {stages.map((s, i) => (
        <li key={s.key} className={cn("relative pl-5 transition-opacity", (s.state === "pending" || s.state === "skipped") && "opacity-60")}>
          <span
            aria-hidden
            className={cn(
              "absolute left-0 top-[3px] size-[7px] border border-fg bg-bg",
              s.state === "done" && "bg-fg",
              s.state === "active" && "animate-pulse-soft bg-fg shadow-[0_0_10px_var(--fg)]",
              s.state === "skipped" && "border-faint",
            )}
          />
          <div className={cn("label-mono flex items-baseline gap-2 text-muted", s.state !== "pending" && "text-fg", s.state === "skipped" && "text-muted line-through")}>
            <span className="text-[0.5625rem] text-faint">0{i + 1}</span>
            {s.label}
          </div>
          <div className="mt-0.5 font-mono text-[0.625rem] leading-4 text-muted">{s.state === "skipped" ? CORPUS_FIELD_TEXT.skipped : s.detail}</div>
        </li>
      ))}
    </ol>
  );
}

function RankBars({ hits }: { hits: Hit[] }) {
  const top = Math.max(...hits.map((h) => h.fused_score), 1e-9);
  return (
    <div>
      <div className="flex h-9 items-end justify-end gap-px" role="img" aria-label={CORPUS_FIELD_TEXT.fusedScoreOfEach}>
        {hits.map((h) => (
          <span key={h.chunk.id} className={cn("w-[3px]", h.in_context ? "bg-fg" : "bg-faint/50")} style={{ height: `${(h.fused_score / top) * 100}%` }} />
        ))}
      </div>
      <div className="label-mono mt-1.5">{CORPUS_FIELD_TEXT.fusedScoreByRank}</div>
    </div>
  );
}

export function CorpusField({
  indexId,
  state,
  activeTag,
  onPickTag,
}: {
  indexId: string | undefined;
  state: AskState;
  activeTag: string | null;
  onPickTag: (tag: string | null) => void;
}) {
  const navigate = useNavigate();
  const developerTools = useApp((s) => s.developerTools);
  const [gl] = useState(webglAvailable);
  const { meta, buffer } = useProjection(indexId);
  const palette = usePalette(meta.data?.clusters.length ?? 1);
  const [hover, setHover] = useState<{ index: number; x: number; y: number } | null>(null);
  const [resetKey, setResetKey] = useState(0);
  const [quality, setQuality] = useState("");
  const { retrieval, done, abstain } = state;
  const phase = phaseOf(state);
  const stages = stagesOf(state);
  const traceId = done?.trace_id ?? retrieval?.trace_id;

  const pkIndex = useMemo(() => (buffer.data ? indexOfPk(buffer.data) : new Map<number, number>()), [buffer.data]);
  const located = useMemo(
    () => (retrieval && retrieval.index_id === indexId ? locateHits(retrieval.hits, pkIndex) : []),
    [retrieval, indexId, pkIndex],
  );
  const tagOfChunk = useMemo(() => {
    const map = new Map<string, string>();
    retrieval?.sources.forEach((s) => s.chunk_ids.forEach((id) => map.set(id, s.tag)));
    return map;
  }, [retrieval]);
  const verdictAt = useMemo(() => {
    const byTag = sourceVerdicts(Object.values(state.claims));
    const map = new Map<number, Verdict>();
    for (const l of located) {
      const verdict = byTag.get(tagOfChunk.get(l.hit.chunk.id) ?? "");
      if (verdict) map.set(l.index, verdict);
    }
    return map;
  }, [state.claims, located, tagOfChunk]);

  const rendered = useMemo(() => {
    const p = buffer.data;
    const m = meta.data;
    if (!p || !m || !palette) return null;
    if (located.length) {
      const styling = replayStyle(p, palette, located, PACKED);
      styling.alphas.forEach((a, i) => (styling.alphas[i] = Math.max(a, CONTEXT_ALPHA)));
      const links = verdictTint(styling, replayLinks(located, PACKED, palette), verdictAt, palette);
      return { styling, links: abstain ? links.map((l) => ({ ...l, strength: l.strength * 0.3 })) : links, anchor: queryAnchor(p, located), labels: [] };
    }
    const labels = [...m.clusters]
      .sort((a, b) => b.size - a.size)
      .slice(0, 5)
      .map((c) => ({ position: normalisePoint(c.centroid, m.bounds), text: c.label }));
    return { styling: exploreStyle(p, palette), links: [], anchor: null, labels };
  }, [buffer.data, meta.data, palette, located, verdictAt, abstain]);

  const selected = useMemo(() => {
    if (!activeTag) return null;
    const hit = located.find((l) => tagOfChunk.get(l.hit.chunk.id) === activeTag);
    return hit?.index ?? null;
  }, [activeTag, located, tagOfChunk]);

  const confidence = done?.confidence ?? abstain?.confidence;
  const core: Core | null = useMemo(() => {
    if (!located.length || phase === "idle" || phase === "search") return null;
    const settled = phase === "answered" || phase === "abstained";
    return {
      arcs: settled ? [confidence ?? 0, ...(done?.coverage != null ? [done.coverage] : [])] : [],
      busy: !settled && phase !== "interrupted",
      open: phase === "abstained",
    };
  }, [located.length, phase, confidence, done]);

  const anchor = rendered?.anchor ?? null;
  const positions = buffer.data?.positions;
  const scan: Scan | null = useMemo(() => {
    const radius = positions && anchor ? reach(positions, anchor, located) : 0;
    return anchor && radius > 0 ? { origin: anchor, radius, key: traceId ?? "query" } : null;
  }, [positions, anchor, located, traceId]);
  const threads = useMemo(() => (buffer.data && !located.length ? { documents: buffer.data.documents, starts: buffer.data.starts } : null), [buffer.data, located.length]);
  const home = useMemo<[number, number, number]>(() => (anchor ? [anchor[0], anchor[1] + 0.25, anchor[2] + 2.2] : HOME), [anchor]);

  useEffect(() => {
    if (!activeTag) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || (e.target as Element | null)?.closest?.("[role=dialog]")) return;
      onPickTag(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [activeTag, onPickTag]);

  const pick = (index: number | null) => {
    if (index === null) return onPickTag(null);
    const hit = located.find((l) => l.index === index);
    const tag = hit && tagOfChunk.get(hit.hit.chunk.id);
    if (tag) onPickTag(tag);
  };

  const hoverDoc = hover && buffer.data && meta.data ? meta.data.documents[buffer.data.documents[hover.index] ?? -1] : undefined;
  const hoverHit = hover ? located.find((l) => l.index === hover.index) : undefined;
  const packed = located.filter((l) => l.hit.in_context).length;
  const offMap = !!retrieval && !located.length;
  const busy = phase === "search" || phase === "generate" || phase === "verify";

  const picture = useMemo(() => ({ rendered, selected, core }), [rendered, selected, core]);
  const awake = useAwake(busy, picture);

  const clusters = buffer.data?.clusters;
  const lit = clusters && !located.length ? litFocus({ point: selected, region: null }, hover?.index ?? null, (i) => clusters[i] ?? null) : NO_FOCUS;

  if (!indexId) return null;

  const shared = rendered && {
    styling: rendered.styling,
    links: rendered.links,
    anchor: rendered.anchor,
    selected,
    onHover: (index: number | null, x: number, y: number) => setHover(index === null ? null : { index, x, y }),
    onSelect: pick,
  };

  return (
    <section aria-label={CORPUS_FIELD_TEXT.documentMap} className="brackets relative h-64 sm:h-[clamp(360px,52vh,580px)] overflow-hidden border border-line bg-bg">
      <div aria-hidden className="vignette pointer-events-none absolute inset-0 z-[1]" />
      {busy && (
        <div aria-hidden className="pointer-events-none absolute inset-x-0 top-0 z-[2] h-px overflow-hidden">
          <div className="animate-scan h-full w-1/3 bg-gradient-to-r from-transparent via-fg to-transparent" />
        </div>
      )}
      {!shared || !buffer.data ? (
        <div className="grid size-full place-items-center">
          <span className="label-mono animate-pulse-soft">{CORPUS_FIELD_TEXT.loadingMap} {developerTools && meta.data ? CORPUS_FIELD_TEXT.points(meta.data.count.toLocaleString()) : ""}</span>
        </div>
      ) : gl ? (
        <Scene
          {...shared}
          positions={buffer.data.positions}
          hovered={hover?.index ?? null}
          focus={lit}
          regions={clusters}
          dark={palette?.dark ?? true}
          autoRotate={!located.length && selected === null}
          awake={awake}
          envelope
          threads={threads}
          reticle={selected !== null}
          scan={scan}
          flow={FLOW[phase]}
          core={core}
          onQuality={setQuality}
          home={home}
          resetKey={resetKey}
        />
      ) : (
        <Plane
          positions={buffer.data.positions}
          labels={rendered.labels}
          label={developerTools ? CORPUS_FIELD_TEXT.twoDimensionalMapOf : CORPUS_FIELD_TEXT.twoDimensionalMapOf2}
          {...shared}
        />
      )}

      <div className="pointer-events-none absolute inset-x-4 top-3 z-10 flex items-start justify-between gap-3">
        <span className="label-mono">
          {developerTools ? (
            <>
              field · {meta.data?.count.toLocaleString() ?? "–"} chunks · {meta.data?.method ?? ""}
              {quality && <span className="hidden md:inline"> {CORPUS_FIELD_TEXT.render(quality)}</span>}
            </>
          ) : (
            CORPUS_FIELD_TEXT.yourDocuments
          )}
        </span>
        <span className={cn("label-mono flex items-center gap-1.5", phase !== "idle" && "text-fg")} role="status">
          <span className={cn("size-1 rounded-full bg-current", busy && "animate-pulse-soft")} /> {offMap ? CORPUS_FIELD_TEXT.sourcesOutsideThisMap : (developerTools ? PHASE_LABEL : PLAIN_PHASE_LABEL)[phase]}
        </span>
      </div>

      {developerTools && (
        <>
          <div className="pointer-events-none absolute left-2 top-10 z-10 hidden w-52 bg-bg/70 p-2 backdrop-blur-sm sm:block">
            <Ladder stages={stages} />
          </div>

          <dl className="pointer-events-none absolute right-4 top-12 z-10 hidden gap-4 text-right sm:grid">
            {retrieval ? (
              <>
                <Figure label={CORPUS_FIELD_TEXT.hits} value={String(retrieval.hits.length)} />
                <Figure label={CORPUS_FIELD_TEXT.packed} value={String(packed || retrieval.sources.length)} />
                <Figure label={CORPUS_FIELD_TEXT.topScore} value={formatScore(retrieval.signals.top_score, 2)} />
                {confidence != null && <Figure label={CORPUS_FIELD_TEXT.confidence} value={formatScore(confidence, 2)} />}
                <RankBars hits={retrieval.hits} />
              </>
            ) : (
              <>
                <Figure label={CORPUS_FIELD_TEXT.chunks} value={meta.data?.count.toLocaleString() ?? "–"} />
                <Figure label={CORPUS_FIELD_TEXT.documents} value={meta.data?.documents.length.toLocaleString() ?? "–"} />
                <Figure label={CORPUS_FIELD_TEXT.clusters} value={String(meta.data?.clusters.length ?? "–")} />
              </>
            )}
          </dl>
        </>
      )}

      <div className="absolute inset-x-4 bottom-3 z-10 flex items-end justify-between gap-3">
        <span className="label-mono pointer-events-none hidden min-w-0 max-w-[60%] bg-bg/70 px-1 py-0.5 leading-4 backdrop-blur-sm sm:line-clamp-2">
          {!developerTools
            ? located.length
              ? CORPUS_FIELD_TEXT.linesPassagesUsedClick
              : CORPUS_FIELD_TEXT.eachThreadIsOne
            : core
            ? core.arcs.length
              ? CORPUS_FIELD_TEXT.innerArcConfidenceOuter
              : phase === "generate"
                ? CORPUS_FIELD_TEXT.packedPassagesFlowInto
                : CORPUS_FIELD_TEXT.eachSentenceIsChecked
            : located.length
              ? CORPUS_FIELD_TEXT.linesRetrievedPassagesClick
              : CORPUS_FIELD_TEXT.eachThreadIsOne2}
        </span>
        <span className="ml-auto flex shrink-0 items-center gap-1 bg-bg/70 backdrop-blur-sm">
          <button type="button" onClick={() => setResetKey((k) => k + 1)} className="label-mono flex items-center gap-1 px-1.5 py-1 hover:bg-raised hover:text-fg">
            <Crosshair className="size-3" />{" "}{CORPUS_FIELD_TEXT.recentre}
          </button>
          {developerTools && (
            <button
              type="button"
              onClick={() =>
                navigate(traceId ? { to: "/observatory", search: { trace: traceId, mode: "replay" } } : { to: "/observatory", search: { mode: "explore" } })
              }
              className="label-mono flex items-center gap-1 px-1.5 py-1 hover:bg-raised hover:text-fg"
            >
              {CORPUS_FIELD_TEXT.observatory}{" "}<ArrowUpRight className="size-3" />
            </button>
          )}
        </span>
      </div>

      {hover && (
        <HoverTip x={hover.x} y={hover.y}>
          <div className="line-clamp-2 font-medium">{hoverDoc?.title || hoverDoc?.uri}</div>
          {developerTools && hoverHit && (
            <div className="label-mono mt-1 text-muted">
              {CORPUS_FIELD_TEXT.rank(hoverHit.hit.rank + 1)}
              {hoverHit.hit.in_context ? ` ${CORPUS_FIELD_TEXT.packedAs(tagOfChunk.get(hoverHit.hit.chunk.id) ?? "")}` : ""}
            </div>
          )}
        </HoverTip>
      )}
    </section>
  );
}
