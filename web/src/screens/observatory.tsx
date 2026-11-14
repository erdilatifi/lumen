import { useNavigate, useSearch } from "@tanstack/react-router";
import { Box, Compass, Crosshair, FlaskConical, Grid2x2, Play, Route, Shuffle, Table2, Waypoints } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useCalibration, useCollection, useEvalCases, useExperiment, useExperiments, useIndexes, useTrace, useTraces } from "@/api/queries";
import type { Hit, ProjectionMeta } from "@/api/types";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/input";
import { Empty, ErrorNote } from "@/components/ui/misc";
import { Slider } from "@/components/ui/slider";
import { indexOfPk } from "@/lib/projection";
import { cn, formatScore, percent, timeAgo } from "@/lib/utils";
import { baseStyle, documentThread } from "@/observatory/engine/colour";
import { useArrivals, useIngest, usePlayhead, useTraceEngine } from "@/observatory/engine/hooks";
import { useFieldSettings } from "@/observatory/engine/settings";
import {
  alignByRange,
  alignPositions,
  evalMap,
  evalStyle,
  locateHits,
  normalisePoint,
  queryAnchor,
  replayLinks,
  type Link,
  type Styling,
} from "@/observatory/model";
import { usePalette, useProjection } from "@/observatory/data";
import { skylinePillars, type Pillar } from "@/observatory/geometry";
import { rgbCss, webglAvailable, prefersReducedMotion } from "@/observatory/palette";
import { FieldControls } from "@/observatory/ui/field-controls";
import { ColourLegend, QueryLegend, Swatch } from "@/observatory/ui/legend";
import { HitRow, Inspector, TraceSummary } from "@/observatory/ui/panels";
import { TimelineBar } from "@/observatory/ui/timeline-bar";
import { Plane } from "@/observatory/plane";
import { Scene } from "@/observatory/scene";
import type { ObservatorySearch } from "@/router";
import { useApp } from "@/state/app";

type Mode = NonNullable<ObservatorySearch["mode"]>;
type View = NonNullable<ObservatorySearch["view"]>;

const SKYLINE_HOME: [number, number, number] = [0, 0.55, 3.5];

const MODES: { key: Mode; label: string; short: string; icon: ReactNode; hint: string }[] = [
  { key: "explore", label: "Explore", short: "Explore", icon: <Compass />, hint: "Every chunk placed by its embedding, coloured by topic cluster." },
  { key: "replay", label: "Query replay", short: "Replay", icon: <Route />, hint: "Watch one recorded question move through dense, keyword, fusion and packing." },
  { key: "eval", label: "Eval overlay", short: "Eval", icon: <FlaskConical />, hint: "Gold evidence of an eval run, coloured by whether retrieval found it." },
  { key: "morph", label: "Morph", short: "Morph", icon: <Shuffle />, hint: "Interpolate between two layouts of the same chunks." },
];

interface Rendered {
  styling: Styling;
  links: Link[];
  anchor: [number, number, number] | null;
  labels: { position: [number, number, number]; text: string }[];
}

function clusterLabels(meta: ProjectionMeta, limit = 12) {
  return [...meta.clusters]
    .sort((a, b) => b.size - a.size)
    .slice(0, limit)
    .map((c) => ({ position: normalisePoint(c.centroid, meta.bounds), text: c.label }));
}

export default function ObservatoryScreen() {
  const search = useSearch({ from: "/observatory" });
  const navigate = useNavigate({ from: "/observatory" });
  const mode: Mode = search.mode ?? (search.trace ? "replay" : "explore");
  const [gl] = useState(webglAvailable);
  const view: View = search.view ?? (gl ? "3d" : "2d");
  const setSearch = (patch: Partial<ObservatorySearch>) => navigate({ search: (s) => ({ ...s, ...patch }), replace: true });

  const { collection } = useCollection();
  const indexes = useIndexes(collection?.name);
  const [chosenIndex, setChosenIndex] = useState<string>();

  const traces = useTraces(collection?.id);
  const calibration = useCalibration(collection?.id).data;
  const traceList = useMemo(() => (traces.data ?? []).filter((t) => t.kind !== "eval").slice(0, 60), [traces.data]);
  const traceId = mode === "replay" ? (search.trace ?? traceList[0]?.id) : undefined;
  const trace = useTrace(traceId);

  const experiments = useExperiments();
  const expList = useMemo(
    () => (experiments.data ?? []).filter((e) => !collection || e.collection_id === collection.id).sort((a, b) => b.created_at - a.created_at),
    [experiments.data, collection],
  );
  const [experimentId, setExperimentId] = useState<string>();
  const activeExperiment = experimentId ?? expList[0]?.id;
  const detail = useExperiment(mode === "eval" ? activeExperiment : undefined);
  const [configName, setConfigName] = useState<string>();
  const result = useMemo(() => {
    const results = detail.data?.results ?? [];
    return results.find((r) => r.config_name === configName) ?? [...results].sort((a, b) => (b.metrics.recall_at_budget ?? 0) - (a.metrics.recall_at_budget ?? 0))[0];
  }, [detail.data, configName]);
  const cases = useEvalCases(mode === "eval" ? (detail.data?.experiment.eval_set_id ?? undefined) : undefined);

  const resultIndex = typeof result?.config.index_id === "string" ? result.config.index_id : undefined;
  const indexId =
    (mode === "replay" ? trace.data?.index_id : undefined) ??
    (mode === "eval" ? resultIndex : undefined) ??
    chosenIndex ??
    collection?.default_index_id ??
    indexes.data?.[0]?.id;

  const [methodA, setMethodA] = useState<string>();
  const [targetChoice, setTargetChoice] = useState<string>();
  const main = useProjection(indexId ?? undefined, methodA);
  const methods = main.meta.data?.methods ?? [];
  const otherIndexes = (indexes.data ?? []).filter((i) => i.id !== indexId);
  const targets = [
    ...methods.filter((m) => m !== main.meta.data?.method).map((m) => ({ value: `layout:${m}`, label: m })),
    ...otherIndexes.map((i) => ({ value: `index:${i.id}`, label: `${i.pipeline || "index"} · ${i.embedder}` })),
  ];
  const target = targets.find((t) => t.value === targetChoice) ?? targets[0];
  const targetIndex = target?.value.startsWith("index:") ? target.value.slice(6) : indexId;
  const targetMethod = target?.value.startsWith("layout:") ? target.value.slice(7) : undefined;
  const morphing = mode === "morph" && !!target;
  const second = useProjection(morphing ? (targetIndex ?? undefined) : undefined, targetMethod);

  const meta = main.meta.data;
  const buffer = main.buffer.data;
  const palette = usePalette(meta?.clusters.length ?? 1);

  const morph = useRef(0);
  const [mix, setMix] = useState(0);
  const animation = useRef(0);
  useEffect(() => {
    morph.current = mix;
  }, [mix]);
  useEffect(() => () => cancelAnimationFrame(animation.current), []);
  const playMorph = () => {
    cancelAnimationFrame(animation.current);
    const from = morph.current;
    const to = from >= 0.5 ? 0 : 1;
    const started = performance.now();
    const tick = (now: number) => {
      const t = prefersReducedMotion() ? 1 : Math.min(1, (now - started) / 2400);
      setMix(from + (to - from) * t);
      if (t < 1) animation.current = requestAnimationFrame(tick);
    };
    animation.current = requestAnimationFrame(tick);
  };

  const scope = `${indexId}:${mode}`;
  const [picked, setPicked] = useState<{ scope: string; selected: number | null; focus: number | null }>({ scope, selected: null, focus: null });
  const current = picked.scope === scope ? picked : { scope, selected: null, focus: null };
  const { selected, focus } = current;
  const setSelected = (i: number | null) => setPicked({ ...current, selected: i });
  const setFocus = (c: number | null) => setPicked({ ...current, focus: c });
  const [hover, setHover] = useState<{ index: number; x: number; y: number } | null>(null);
  const [resetKey, setResetKey] = useState(0);
  const [quality, setQuality] = useState("");
  const [pillarHover, setPillarHover] = useState<{ pillar: Pillar; x: number; y: number } | null>(null);

  const pkIndex = useMemo(() => (buffer ? indexOfPk(buffer) : new Map<number, number>()), [buffer]);
  const located = useMemo(
    () => (trace.data && trace.data.index_id === indexId ? locateHits(trace.data.hits, pkIndex) : []),
    [trace.data, indexId, pkIndex],
  );
  const evaluation = useMemo(
    () => (mode === "eval" && buffer && meta && cases.data && result?.per_case ? evalMap(buffer, meta, cases.data, result.per_case) : null),
    [mode, buffer, meta, cases.data, result],
  );
  const alignment = useMemo(() => {
    const other = second.buffer.data;
    if (!morphing || !buffer || !meta || !other || !second.meta.data) return null;
    if (targetIndex === indexId) return { positions: alignPositions(buffer, other), matched: buffer.count };
    const ids = (docs: { id: string }[]) => docs.map((d) => d.id);
    return alignByRange(buffer, ids(meta.documents), other, ids(second.meta.data.documents));
  }, [morphing, buffer, meta, second.buffer.data, second.meta.data, targetIndex, indexId]);
  const morphTarget = alignment?.positions ?? null;

  const stored = useFieldSettings((st) => st.colourBy);
  const colourBy = mode === "replay" || stored === "topic" || stored === "document" ? stored : "topic";
  const thread = useMemo(() => (buffer && colourBy === "document" ? documentThread(buffer, selected ?? hover?.index ?? null) : []), [buffer, colourBy, selected, hover]);
  const ingest = useIngest(collection?.id, indexId ?? undefined);
  const fresh = useArrivals(buffer, indexId ?? undefined);
  const engine = useTraceEngine(mode === "replay" ? trace.data : undefined, buffer, located, ingest, fresh);
  const playhead = usePlayhead(engine.timeline, engine.clock);

  const rendered: Rendered | null = useMemo(() => {
    if (!buffer || !meta || !palette) return null;
    const labels = colourBy === "topic" && mode !== "morph" && mode !== "replay" ? clusterLabels(meta) : [];
    if (mode === "eval" && evaluation) {
      const target = focus !== null ? meta.clusters.find((c) => c.id === focus) : undefined;
      return { styling: evalStyle(buffer, palette, evaluation), links: [], anchor: target ? normalisePoint(target.centroid, meta.bounds) : null, labels: clusterLabels(meta) };
    }
    const styling = baseStyle(buffer, palette, { colourBy, focus, located: mode === "replay" ? located : [], thread });
    if (mode === "replay") return { styling, links: replayLinks(located, 4, palette), anchor: queryAnchor(buffer, located), labels: [] };
    return { styling, links: [], anchor: null, labels };
  }, [buffer, meta, palette, mode, located, evaluation, focus, colourBy, thread]);

  const pillars = useMemo(() => (evaluation && meta ? skylinePillars(evaluation, meta) : undefined), [evaluation, meta]);
  const reticle = useMemo(() => {
    if (selected === null || !buffer || !meta) return null;
    const doc = meta.documents[buffer.documents[selected] ?? -1];
    const cluster = meta.clusters.find((c) => c.id === buffer.clusters[selected]);
    const hit = mode === "replay" ? located.find((l) => l.index === selected)?.hit : undefined;
    const lines = [
      `chars ${(buffer.starts[selected] ?? 0).toLocaleString()}–${(buffer.ends[selected] ?? 0).toLocaleString()}`,
      cluster ? `cluster · ${cluster.label}` : "",
      hit ? `rank ${hit.rank + 1}${hit.dense_score != null ? ` · cosine ${formatScore(hit.dense_score)}` : ""}${hit.in_context ? " · packed" : ""}` : "",
      evaluation?.outcomes.get(selected) ? `gold evidence · ${evaluation.outcomes.get(selected)}` : "",
    ].filter(Boolean);
    return { title: doc?.title || doc?.uri || `chunk ${selected}`, lines };
  }, [selected, buffer, meta, mode, located, evaluation]);

  const labelLayer = useRef<HTMLDivElement>(null);
  const hoverDoc = hover && buffer && meta ? meta.documents[buffer.documents[hover.index] ?? -1] : undefined;
  const hoverCluster = hover && buffer && meta ? meta.clusters.find((c) => c.id === buffer.clusters[hover.index]) : undefined;

  const missedClusters = useMemo(() => {
    if (!evaluation || !meta) return [];
    return [...evaluation.byCluster.entries()]
      .map(([id, counts]) => ({ cluster: meta.clusters.find((c) => c.id === id), counts, total: counts.found + counts.partial + counts.missed }))
      .filter((x) => x.cluster)
      .sort((a, b) => b.counts.missed / b.total - a.counts.missed / a.total || b.counts.missed - a.counts.missed);
  }, [evaluation, meta]);

  const docked = selected !== null || (mode === "replay" && !!trace.data) || (mode === "eval" && !!evaluation);

  const focusHit = (hit: Hit) => {
    const i = pkIndex.get(hit.pk ?? -1);
    if (i !== undefined) setSelected(i);
  };

  const viewport = (() => {
    if (!indexId) return <Empty icon={<Box />} title="No index yet">Ingest documents on the Corpus screen to see them here.</Empty>;
    if (main.meta.error || main.buffer.error) return <div className="p-6"><ErrorNote error={main.meta.error ?? main.buffer.error} /></div>;
    if (!rendered || !buffer || !meta) return <div className="grid size-full place-items-center text-xs text-faint animate-pulse-soft">Loading {meta?.count.toLocaleString() ?? ""} points…</div>;
    if (view === "table") return null;
    const shared = {
      styling: rendered.styling,
      links: rendered.links,
      anchor: rendered.anchor,
      selected,
      labels: rendered.labels,
      onHover: (index: number | null, x: number, y: number) => setHover(index === null ? null : { index, x, y }),
      onSelect: setSelected,
    };
    return view === "2d" ? (
      <Plane positions={morphTarget && mix > 0.5 ? morphTarget : buffer.positions} {...shared} />
    ) : (
      <>
        <Scene
          styling={rendered.styling}
          selected={selected}
          labels={rendered.labels}
          onHover={shared.onHover}
          onSelect={shared.onSelect}
          positions={buffer.positions}
          morphTarget={morphTarget}
          morph={morph}
          engine={engine}
          palette={palette!}
          hovered={hover?.index ?? null}
          instrument={mode !== "eval"}
          neighbours={mode === "explore" || mode === "eval"}
          signals={mode === "explore"}
          reticle={reticle}
          pillars={mode === "eval" ? pillars : undefined}
          home={mode === "eval" ? SKYLINE_HOME : undefined}
          focusPillar={focus}
          onPillarHover={(pillar, x, y) => setPillarHover(pillar ? { pillar, x, y } : null)}
          onPillarPick={(p) => setFocus(focus === p.id ? null : p.id)}
          onQuality={setQuality}
          resetKey={resetKey}
          labelLayer={labelLayer}
          autoRotate={mode === "explore" && selected === null && focus === null && !ingest.active}
        />
        <div ref={labelLayer} className="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden>
          {rendered.labels.map((l) => (
            <span key={l.text} className="label-mono absolute left-0 top-0 whitespace-nowrap border-l border-fg/40 bg-bg/85 px-1.5 py-0.5 text-muted backdrop-blur-sm transition-opacity">
              {l.text}
            </span>
          ))}
        </div>
      </>
    );
  })();

  return (
    <div className="flex h-full flex-col md:flex-row">
      <aside className="hairline flex max-h-[45%] shrink-0 flex-col gap-3 overflow-y-auto overscroll-contain border-b border-line p-3 md:max-h-none md:w-72 md:gap-5 md:border-b-0 md:border-r md:p-4">
        <div className="hidden md:block">
          <p className="label-mono">02 · embedding space</p>
          <h1 className="mt-1 text-xl font-medium tracking-tight">Observatory</h1>
          <p className="mt-1 text-xs text-muted">The embedding space of an index, drawn from real vectors.</p>
        </div>
        <nav className="grid grid-cols-4 gap-1 md:grid-cols-1" aria-label="Observatory modes">
          {MODES.map((m) => (
            <button
              key={m.key}
              type="button"
              onClick={() => setSearch({ mode: m.key })}
              aria-pressed={mode === m.key}
              className={cn(
                "relative flex flex-col items-center gap-1 rounded-md border px-1 py-1.5 text-center transition-colors md:flex-row md:items-start md:gap-2.5 md:px-2.5 md:py-2 md:text-left [&_svg]:size-4 [&_svg]:shrink-0 md:[&_svg]:mt-0.5",
                mode === m.key ? "brackets border-line-strong bg-raised text-fg" : "border-transparent text-muted hover:bg-raised/50 hover:text-fg",
              )}
            >
              {m.icon}
              <span className="min-w-0">
                <span className="block text-[11px] md:hidden">{m.short}</span>
                <span className="hidden text-sm md:block">{m.label}</span>
                {mode === m.key && <span className="mt-0.5 hidden text-[11px] leading-4 text-faint md:block">{m.hint}</span>}
              </span>
            </button>
          ))}
        </nav>

        {mode !== "replay" && mode !== "eval" && (
          <label className="grid gap-1 text-xs text-muted">
            Index
            <Select value={indexId ?? ""} onChange={(e) => setChosenIndex(e.target.value)}>
              {(indexes.data ?? []).map((i) => (
                <option key={i.id} value={i.id}>{i.pipeline || "index"} · {i.embedder} · {i.chunk_count.toLocaleString()} chunks</option>
              ))}
            </Select>
          </label>
        )}

        {mode === "replay" && (
          <label className="grid gap-1 text-xs text-muted">
            Recorded question
            <Select value={traceId ?? ""} onChange={(e) => setSearch({ trace: e.target.value })}>
              {traceList.map((t) => (
                <option key={t.id} value={t.id}>{t.query.slice(0, 60)} · {timeAgo(t.created_at)}</option>
              ))}
            </Select>
          </label>
        )}

        {mode === "eval" && (
          <div className="grid gap-3">
            <label className="grid gap-1 text-xs text-muted">
              Experiment
              <Select value={activeExperiment ?? ""} onChange={(e) => (setExperimentId(e.target.value), setConfigName(undefined))}>
                {expList.map((e) => <option key={e.id} value={e.id}>{e.name} · {e.data_source}</option>)}
              </Select>
            </label>
            <label className="grid gap-1 text-xs text-muted">
              Configuration
              <Select value={result?.config_name ?? ""} onChange={(e) => setConfigName(e.target.value)}>
                {(detail.data?.results ?? []).map((r) => <option key={r.id} value={r.config_name}>{r.config_name}</option>)}
              </Select>
            </label>
            {detail.data && <Badge tone={detail.data.experiment.data_source === "template" ? "partial" : "neutral"} className="justify-self-start">data: {detail.data.experiment.data_source}</Badge>}
          </div>
        )}

        {mode === "morph" && (
          <div className="grid gap-3 text-xs text-muted">
            {targets.length === 0 ? (
              <p className="leading-5">
                Only one layout ({meta?.method ?? "pca"}) exists for this index and the collection has no other index. Upload a UMAP layout with{" "}
                <code className="font-mono text-fg">uv run lumen-lab umap --index {indexId?.slice(0, 8)}…</code> to morph between them.
              </p>
            ) : (
              <>
                <div className="grid gap-2">
                  <Select aria-label="From layout" value={meta?.method ?? ""} onChange={(e) => setMethodA(e.target.value)}>
                    {methods.map((m) => <option key={m}>{m}</option>)}
                  </Select>
                  <Select aria-label="To layout" value={target?.value ?? ""} onChange={(e) => setTargetChoice(e.target.value)}>
                    {targets.map((t) => <option key={t.value} value={t.value}>{t.label}</option>)}
                  </Select>
                </div>
                <Slider value={[mix]} min={0} max={1} step={0.001} onValueChange={([v]) => setMix(v ?? 0)} aria-label="Morph amount" />
                <Button size="sm" variant="ghost" onClick={playMorph} disabled={!morphTarget}>
                  <Play /> {mix >= 1 ? `back to ${meta?.method}` : `morph to ${target?.label}`}
                </Button>
                {alignment && targetIndex !== indexId && (
                  <p className="leading-5">
                    {alignment.matched.toLocaleString()} of {buffer?.count.toLocaleString()} chunks matched by document and character range; unmatched chunks stay in place.
                  </p>
                )}
                <p className="leading-5 text-faint">Points keep their identity; only the layout changes. Clusters that stay together in both are robust, not artefacts of one projection.</p>
              </>
            )}
          </div>
        )}

        <div className="mt-auto hidden gap-2 text-[11px] text-muted md:grid">
          {palette && mode === "replay" && (
            <>
              <QueryLegend palette={palette} />
              <span className="text-faint">The bright probe sits at the weighted centre of the nearest chunks. Fusion pulls the selected chunks onto an orbit around it; inner rings rank higher, and the dashed ring separates packed chunks from the rest. The tick ring around the shell is the stage clock: each arc is one stage, as long as its recorded latency.</span>
            </>
          )}
          {palette && mode === "eval" && (
            <>
              <Swatch color={rgbCss(palette.supported)} label="gold evidence found (recall ≥ 50%)" />
              <Swatch color={rgbCss(palette.partial)} label="partly packed" />
              <Swatch color={rgbCss(palette.unsupported)} label="missed" />
              <span className="text-faint">Pillars under the map are each cluster's miss rate; a tether joins each to its cluster. Click a pillar to focus it.</span>
            </>
          )}
          {palette && (mode === "explore" || mode === "morph") && (
            <>
              <ColourLegend colourBy={colourBy} palette={palette} query={false} />
              {mode === "explore" && (
                <span className="text-faint">
                  Spikes on the geodesic shell count the chunks lying in each direction. Strands join near neighbours. While an ingest runs, particles stream in and the ring fills with its progress; new chunks settle into place when it finishes.
                </span>
              )}
            </>
          )}
          {meta && (
            <span className="font-mono text-faint">
              {meta.count.toLocaleString()} chunks · {meta.documents.length} docs · {meta.method}
            </span>
          )}
        </div>
      </aside>

      <div className="flex min-h-0 min-w-0 flex-1 flex-col xl:flex-row">
        <section className="relative flex min-h-[280px] min-w-0 flex-1 flex-col bg-bg">
          <div className="relative min-h-[200px] flex-1">
            <div aria-hidden className="grid-field vignette pointer-events-none absolute inset-0" />
            <div className="absolute right-3 top-3 z-10 flex rounded-sm border border-line bg-bg/70 p-0.5 backdrop-blur" role="group" aria-label="View">
              {([
                ["3d", <Box key="3d" />, "3D"],
                ["2d", <Grid2x2 key="2d" />, "2D"],
                ["table", <Table2 key="t" />, "Table"],
              ] as const).map(([v, icon, label]) => (
                <button
                  key={v}
                  type="button"
                  onClick={() => setSearch({ view: v })}
                  disabled={v === "3d" && !gl}
                  aria-pressed={view === v}
                  aria-label={label}
                  className={cn("flex items-center gap-1.5 rounded px-2 py-1 text-xs [&_svg]:size-3.5", view === v ? "bg-raised text-fg" : "text-muted hover:text-fg", "disabled:opacity-40")}
                >
                  {icon}
                  <span className="hidden sm:inline">{label}</span>
                </button>
              ))}
            </div>

            {view !== "table" ? (
              <div className="absolute inset-0">{viewport}</div>
            ) : (
              <div className="absolute inset-0 overflow-auto p-6 pt-14">
                {mode === "replay" && trace.data && palette ? (
                  <ol className="divide-y divide-line rounded-md border border-line">
                    {trace.data.hits.map((h) => <HitRow key={h.chunk.id} hit={h} palette={palette} onPick={() => (setSelected(pkIndex.get(h.pk ?? -1) ?? null), setSearch({ view: gl ? "3d" : "2d" }))} />)}
                  </ol>
                ) : (
                  <table className="w-full text-sm">
                    <thead className="text-left text-[11px] uppercase tracking-wider text-faint">
                      <tr className="border-b border-line">
                        <th className="py-2 pr-4 font-medium">Cluster</th>
                        <th className="py-2 pr-4 font-medium">Terms</th>
                        <th className="py-2 pr-4 text-right font-medium">Chunks</th>
                        {evaluation && <th className="py-2 text-right font-medium">Found / partial / missed</th>}
                      </tr>
                    </thead>
                    <tbody>
                      {[...(meta?.clusters ?? [])].sort((a, b) => b.size - a.size).map((c) => {
                        const counts = evaluation?.byCluster.get(c.id);
                        return (
                          <tr key={c.id} className="border-b border-line/60">
                            <td className="py-2 pr-4">
                              <span className="flex items-center gap-2">
                                {palette && <span className="size-2.5 rounded-full" style={{ background: rgbCss(palette.clusters[c.id % palette.clusters.length] ?? palette.faint) }} />}
                                {c.label}
                              </span>
                            </td>
                            <td className="py-2 pr-4 text-xs text-muted">{c.terms.slice(0, 6).join(", ")}</td>
                            <td className="tabular py-2 pr-4 text-right font-mono text-xs">{c.size.toLocaleString()} <span className="text-faint">({percent(c.size / Math.max(1, meta?.count ?? 1))})</span></td>
                            {evaluation && <td className="tabular py-2 text-right font-mono text-xs">{counts ? `${counts.found} / ${counts.partial} / ${counts.missed}` : "–"}</td>}
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                )}
              </div>
            )}

            {pillarHover && view === "3d" && (
              <div className="pointer-events-none absolute z-20 max-w-xs rounded-sm border border-line-strong bg-bg/90 px-2.5 py-1.5 text-xs shadow-lg backdrop-blur" style={{ left: pillarHover.x + 14, top: pillarHover.y + 14 }}>
                <div className="truncate font-medium">{pillarHover.pillar.label}</div>
                <div className="label-mono mt-0.5">
                  missed {pillarHover.pillar.missed} of {pillarHover.pillar.total} gold chunks · {percent(pillarHover.pillar.missRate)}
                </div>
              </div>
            )}
            {hover && hover.index !== selected && view !== "table" && (
              <div className="pointer-events-none absolute z-20 max-w-xs rounded-sm border border-line-strong bg-bg/90 px-2.5 py-1.5 text-xs shadow-lg backdrop-blur" style={{ left: hover.x + 14, top: hover.y + 14 }}>
                <div className="truncate font-medium">{hoverDoc?.title || hoverDoc?.uri}</div>
                {hoverCluster && <div className="label-mono mt-0.5 truncate">{hoverCluster.label}</div>}
              </div>
            )}

            {view !== "table" && meta && !(mode === "replay" && trace.data) && (
              <div className="pointer-events-none absolute inset-x-3 bottom-3 z-10 flex items-end justify-between gap-3">
                <span className="label-mono">
                  {meta.index_id.slice(0, 8)} · {meta.method} · {meta.count.toLocaleString()} pts{selected !== null ? ` · #${selected}` : ""}{view === "3d" && quality ? ` · render ${quality}` : ""}
                </span>
                <span className="label-mono hidden md:inline">drag · scroll · ← → ↑ ↓ · + −</span>
              </div>
            )}
            {view !== "table" && (
              <div className="absolute left-3 right-[120px] top-3 z-10 flex items-start gap-2 sm:right-56">
                {view === "3d" && (
                  <button
                    type="button"
                    onClick={() => setResetKey((k) => k + 1)}
                    aria-label="Recentre"
                    className="label-mono flex shrink-0 items-center gap-1.5 rounded-sm border border-line bg-bg/70 px-2 py-1.5 backdrop-blur hover:border-line-strong hover:text-fg"
                  >
                    <Crosshair className="size-3" />
                    <span className="hidden sm:inline">recentre</span>
                  </button>
                )}
                {mode !== "eval" && <FieldControls allow={mode === "replay" ? undefined : ["topic", "document"]} />}
                {ingest.active && (
                  <span className="label-mono flex items-center gap-1.5 rounded-sm border border-dense/40 bg-bg/70 px-2 py-1.5 text-dense backdrop-blur">
                    <span className="size-1 animate-pulse-soft rounded-full bg-current" /> ingesting · {Math.round(ingest.progress * 100)}%
                  </span>
                )}
              </div>
            )}

          </div>
          {mode === "replay" && view !== "table" && trace.data && (
            <div className="relative z-10 shrink-0 border-t border-line bg-surface px-3 py-2.5 sm:px-4 sm:py-3">
              <div className="mb-1 truncate text-sm">“{trace.data.query}”</div>
              {engine.timeline ? (
                <TimelineBar timeline={engine.timeline} clockRef={engine.clock} playhead={playhead} />
              ) : trace.data.index_id !== indexId ? (
                <p className="text-[11px] text-faint">This question was answered from another index; switch to it to replay.</p>
              ) : (
                trace.data.hits.length > 0 && (
                  <p className="text-[11px] text-partial">This trace was recorded before hits carried chunk ids, so its points cannot be placed. Ask the question again to replay it.</p>
                )
              )}
            </div>
          )}
        </section>

        <aside
          className={cn(
            "hairline min-h-0 shrink-0 overflow-y-auto overscroll-contain border-line xl:max-h-none xl:w-80 xl:border-l xl:border-t-0",
            docked ? "max-h-[40%] border-t" : "hidden xl:block",
          )}
        >
          {selected !== null && buffer && meta ? (
            <Inspector buffer={buffer} meta={meta} index={selected} />
          ) : mode === "replay" && trace.data && palette ? (
            <div>
              <div className="border-b border-line p-4">
                <div className="text-sm font-medium">Fused hits</div>
                <p className="mt-1 text-xs text-muted">
                  {trace.data.abstained ? "Abstained" : "Answered"} · confidence {formatScore(trace.data.confidence, 2)} ·{" "}
                  <button type="button" className="text-fg underline underline-offset-2" onClick={() => useApp.getState().openTrace(trace.data!.id)}>open trace</button>
                </p>
                <div className="mt-3">
                  <TraceSummary trace={trace.data} threshold={calibration?.threshold} />
                </div>
              </div>
              <ol className="divide-y divide-line">{trace.data.hits.map((h) => <HitRow key={h.chunk.id} hit={h} palette={palette} onPick={() => focusHit(h)} />)}</ol>
            </div>
          ) : mode === "eval" && evaluation ? (
            <div className="space-y-4 p-4">
              <div>
                <div className="text-sm font-medium">{result?.config_name}</div>
                <p className="mt-1 text-xs text-muted">{evaluation.cases} questions; gold evidence touches {evaluation.outcomes.size.toLocaleString()} chunks.</p>
              </div>
              <div className="grid grid-cols-3 gap-2 text-center">
                {(["found", "partial", "missed"] as const).map((o) => (
                  <div key={o} className="rounded-md border border-line p-2">
                    <div className="tabular font-mono text-lg">{evaluation.counts[o]}</div>
                    <div className="text-[11px] text-faint">{o}</div>
                  </div>
                ))}
              </div>
              <div>
                <div className="mb-2 text-xs font-medium text-muted">Where misses concentrate</div>
                <ul className="space-y-1">
                  {missedClusters.slice(0, 10).map(({ cluster, counts, total }) => (
                    <li key={cluster!.id}>
                      <button type="button" onClick={() => setFocus(focus === cluster!.id ? null : cluster!.id)} className={cn("w-full rounded px-2 py-1.5 text-left text-xs hover:bg-raised/60", focus === cluster!.id && "bg-raised")}>
                        <span className="flex justify-between gap-2">
                          <span className="truncate">{cluster!.label}</span>
                          <span className="tabular shrink-0 font-mono text-faint">{counts.missed}/{total}</span>
                        </span>
                        <span className="mt-1 flex h-1 overflow-hidden rounded-full bg-raised">
                          <span className="bg-supported" style={{ width: `${(counts.found / total) * 100}%` }} />
                          <span className="bg-partial" style={{ width: `${(counts.partial / total) * 100}%` }} />
                          <span className="bg-unsupported" style={{ width: `${(counts.missed / total) * 100}%` }} />
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          ) : mode === "eval" && !expList.length ? (
            <Empty icon={<FlaskConical />} title="No experiments for this collection" />
          ) : (
            <div className="space-y-3 p-4 text-xs text-muted">
              <div className="flex items-center gap-2 text-sm font-medium text-fg"><Waypoints className="size-4" /> Inspector</div>
              <p>Hover a point to see its document; click to read the chunk. Drag to orbit, scroll to zoom.</p>
              {mode === "explore" && meta && (
                <ul className="space-y-1 pt-2">
                  {[...meta.clusters].sort((a, b) => b.size - a.size).slice(0, 14).map((c) => (
                    <li key={c.id}>
                      <button type="button" onClick={() => setFocus(focus === c.id ? null : c.id)} className={cn("flex w-full items-center gap-2 rounded px-2 py-1 text-left hover:bg-raised/60", focus === c.id && "bg-raised text-fg")}>
                        {palette && <span className="size-2 shrink-0 rounded-full" style={{ background: rgbCss(palette.clusters[c.id % palette.clusters.length] ?? palette.faint) }} />}
                        <span className="min-w-0 flex-1 truncate">{c.label}</span>
                        <span className="tabular font-mono text-faint">{c.size}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </aside>
      </div>
    </div>
  );
}
