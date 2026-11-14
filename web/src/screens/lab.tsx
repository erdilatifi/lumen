import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate, useSearch } from "@tanstack/react-router";
import { Check, FlaskConical, Info, X } from "lucide-react";
import { useMemo, useState } from "react";
import { backend } from "@/api/backend-context";
import { keys, useCalibration, useCollection, useDocument, useEvalCases, useEvalSets, useExperiment, useExperiments, useFrontier, usePrompts } from "@/api/queries";
import type { EvalCase, RunResult } from "@/api/types";
import { ForestPlot } from "@/components/charts/forest";
import { IntervalBar } from "@/components/charts/interval-bar";
import { ParetoChart } from "@/components/charts/pareto";
import { RingMeter } from "@/components/charts/ring-meter";
import { RiskCoverage } from "@/components/charts/risk-coverage";
import { nearestCurvePoint } from "@/components/charts/scales";
import { SpanPicker } from "@/components/span-picker";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { Select } from "@/components/ui/input";
import { Empty, ErrorNote, Skeleton, Stat } from "@/components/ui/misc";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatMs, formatScore, percent, timeAgo } from "@/lib/utils";

const METRICS = [
  { key: "recall_at_budget", label: "Recall@2k" },
  { key: "context_precision", label: "Ctx precision" },
  { key: "mrr", label: "MRR" },
  { key: "ndcg_at_10", label: "nDCG@10" },
] as const;

const SOURCES: Record<string, { tone: "supported" | "partial" | "unsupported" | "neutral"; text: string }> = {
  real: { tone: "supported", text: "Hand-written questions with hand-picked gold spans." },
  synthetic: { tone: "neutral", text: "LLM-generated questions, filtered; at least 10% reviewed by hand." },
  template: {
    tone: "partial",
    text: "Template fallback: questions built from sentence keywords without an LLM. They overlap the gold wording, so keyword retrieval is favoured. Use for plumbing checks, not for headline numbers.",
  },
  fixture: { tone: "unsupported", text: "Fixture data for demos and tests. Not a measurement." },
};

function DataSource({ source }: { source: string }) {
  const s = SOURCES[source] ?? { tone: "neutral" as const, text: "Unknown data source." };
  return (
    <div className="flex items-start gap-2 rounded-md border border-line bg-raised/40 px-3 py-2 text-xs text-muted">
      <Info className="mt-0.5 size-3.5 shrink-0" />
      <span>
        Data source <Badge tone={s.tone}>{source}</Badge> {s.text}
      </span>
    </div>
  );
}

function Leaderboard({ results, metric, setMetric }: { results: RunResult[]; metric: string; setMetric: (m: string) => void }) {
  const sorted = [...results].sort((a, b) => (b.metrics[metric] ?? 0) - (a.metrics[metric] ?? 0));
  const best = sorted[0];
  const label = METRICS.find((m) => m.key === metric)?.label ?? metric;
  return (
    <div className="space-y-5">
      <ForestPlot results={results} metric={metric} label={label} />
      <div className="overflow-x-auto">
        <table className="w-full text-sm">
          <thead className="text-left text-[11px] uppercase tracking-wider text-faint">
            <tr className="border-b border-line">
              <th className="py-2 pr-4 font-medium">Config</th>
              {METRICS.map((m) => (
                <th key={m.key} className="py-2 pr-4 font-medium">
                  <button type="button" onClick={() => setMetric(m.key)} className={metric === m.key ? "text-fg" : "hover:text-fg"}>
                    {m.label} {metric === m.key && "↓"}
                  </button>
                </th>
              ))}
              <th className="py-2 pr-4 text-right font-medium">p50</th>
              <th className="py-2 text-right font-medium">p95</th>
            </tr>
          </thead>
          <tbody>
            {sorted.map((r) => {
              const overlapsBest = best && r !== best && (r.intervals[metric]?.high ?? 0) >= (best.intervals[metric]?.low ?? 1);
              return (
                <tr key={r.id} className="border-b border-line/60">
                  <td className="py-2 pr-4">
                    <div className="font-mono text-xs">{r.config_name}</div>
                    {r === best && <Badge tone="dense" className="mt-1">best</Badge>}
                    {overlapsBest && <span className="mt-1 block text-[10px] text-faint">interval overlaps best</span>}
                  </td>
                  {METRICS.map((m) => {
                    const iv = r.intervals[m.key];
                    const v = r.metrics[m.key] ?? 0;
                    return (
                      <td key={m.key} className="py-2 pr-4">
                        <div className="tabular font-mono text-xs">{formatScore(v)}</div>
                        {iv && <IntervalBar value={v} low={iv.low} high={iv.high} />}
                        {iv && <div className="tabular font-mono text-[10px] text-faint">[{formatScore(iv.low, 2)}, {formatScore(iv.high, 2)}]</div>}
                      </td>
                    );
                  })}
                  <td className="tabular py-2 pr-4 text-right font-mono text-xs">{formatMs(r.latency_p50_ms)}</td>
                  <td className="tabular py-2 text-right font-mono text-xs">{formatMs(r.latency_p95_ms)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <p className="mt-2 text-xs text-faint">n = {best?.intervals[metric]?.n ?? "–"} answerable questions. Intervals are bootstrap 95%; configurations whose intervals overlap the best are not shown to be worse.</p>
      </div>
    </div>
  );
}

type Cause = "not retrieved" | "retrieved but not packed" | "partly packed";

function causeOf(row: { mrr?: number; recall_at_budget?: number }): Cause | null {
  if (row.recall_at_budget == null || row.recall_at_budget >= 0.5) return null;
  if (!row.mrr) return "not retrieved";
  return row.recall_at_budget === 0 ? "retrieved but not packed" : "partly packed";
}

const causeHelp: Record<Cause, string> = {
  "not retrieved": "No retrieved chunk touches the gold span. An embedding or keyword problem.",
  "retrieved but not packed": "The gold chunk was retrieved but fell outside the token budget. A ranking or budget problem.",
  "partly packed": "Some of the gold span made it into the context, under half of it.",
};

function Failures({ result, cases }: { result?: RunResult; cases: EvalCase[] }) {
  const byId = useMemo(() => new Map(cases.map((c) => [c.id, c])), [cases]);
  const groups = useMemo(() => {
    const out = new Map<Cause, { row: NonNullable<RunResult["per_case"]>[number]; c?: EvalCase }[]>();
    for (const row of result?.per_case ?? []) {
      const cause = causeOf(row);
      if (!cause) continue;
      out.set(cause, [...(out.get(cause) ?? []), { row, c: byId.get(row.case_id) }]);
    }
    return out;
  }, [result, byId]);
  if (!result) return <Empty title="Pick an experiment" />;
  if (!result.per_case) return <Empty title="No per-case results stored for this run" />;
  return (
    <div className="space-y-6">
      <p className="text-sm text-muted">
        Questions where {result.config_name} put less than half of the gold span into the context, grouped by where it went wrong.
      </p>
      {[...groups.entries()].map(([cause, items]) => (
        <section key={cause}>
          <h3 className="flex items-center gap-2 text-sm font-medium">
            {cause} <Badge>{items.length}</Badge>
          </h3>
          <p className="mb-2 text-xs text-faint">{causeHelp[cause]}</p>
          <ul className="divide-y divide-line rounded-md border border-line">
            {items.slice(0, 25).map(({ row, c }) => (
              <li key={row.case_id} className="flex items-center gap-3 px-3 py-2 text-sm">
                <span className="min-w-0 flex-1 truncate">{c?.question ?? row.case_id}</span>
                <Badge>{row.kind}</Badge>
                <span className="tabular font-mono text-[11px] text-faint">recall {formatScore(row.recall_at_budget, 2)} · mrr {formatScore(row.mrr, 2)}</span>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {groups.size === 0 && <Empty title="No failures under 50% recall" />}
    </div>
  );
}

function Review({ setId }: { setId: string }) {
  const cases = useEvalCases(setId);
  const client = useQueryClient();
  const [cursor, setCursor] = useState(0);
  const [picked, setPicked] = useState<{ start: number; end: number } | null>(null);
  const pending = (cases.data ?? []).filter((c) => c.review === "pending" && c.gold_spans.length > 0);
  const current = pending[Math.min(cursor, pending.length - 1)];
  const span = current?.gold_spans[0];
  const doc = useDocument(span?.document_id);
  const reviewed = (cases.data ?? []).filter((c) => c.review !== "pending");
  const rejected = reviewed.filter((c) => c.review === "rejected").length;
  const save = useMutation({
    mutationFn: (verdict: "accepted" | "rejected") =>
      backend().patchCase(current!.id, {
        review: verdict,
        ...(picked && span ? { gold_spans: [{ ...span, ...picked }] } : {}),
      }),
    onSuccess: () => {
      setPicked(null);
      client.invalidateQueries({ queryKey: keys.evalCases(setId) });
    },
  });
  if (cases.isLoading) return <Skeleton className="h-64" />;
  return (
    <div className="space-y-4">
      <div className="grid grid-cols-3 gap-2 sm:gap-4">
        <Stat label="Reviewed" value={`${reviewed.length} / ${cases.data?.length ?? 0}`} hint={`${percent(reviewed.length / Math.max(1, cases.data?.length ?? 1))} (target ≥ 10%)`} />
        <Stat label="Rejected" value={rejected} hint={reviewed.length ? `${percent(rejected / reviewed.length)} rejection rate` : "–"} />
        <Stat label="Pending" value={pending.length} />
      </div>
      {!current ? (
        <Empty icon={<Check />} title="Review queue is empty" />
      ) : (
        <Card>
          <CardHeader>
            <CardTitle className="min-w-0 truncate">{current.question}</CardTitle>
            <div className="flex gap-1.5">
              <Badge>{current.kind}</Badge>
              <Badge>{current.source}</Badge>
              <Badge>{current.split}</Badge>
            </div>
          </CardHeader>
          <CardBody className="space-y-3">
            {doc.data ? (
              <SpanPicker text={doc.data.text} spans={[picked ?? span!]} onPick={backend().mode === "live" ? setPicked : undefined} radius={700} />
            ) : (
              <Skeleton className="h-40" />
            )}
            <div className="flex flex-wrap items-center gap-2">
              <Button size="sm" onClick={() => save.mutate("accepted")} disabled={backend().mode === "replay"}>
                <Check /> Accept{picked && " with new span"}
              </Button>
              <Button size="sm" variant="danger" onClick={() => save.mutate("rejected")} disabled={backend().mode === "replay"}>
                <X /> Reject
              </Button>
              <Button size="sm" variant="ghost" onClick={() => (setPicked(null), setCursor((c) => c + 1))}>Skip</Button>
              <span className="ml-auto font-mono text-[11px] text-faint">{doc.data?.document.uri}</span>
            </div>
            <ErrorNote error={save.error} />
          </CardBody>
        </Card>
      )}
    </div>
  );
}

function Calibration() {
  const { collection } = useCollection();
  const calibration = useCalibration(collection?.id);
  const c = calibration.data;
  if (calibration.error) return <ErrorNote error={calibration.error} />;
  if (!c) return <Skeleton className="h-48" />;
  const operating = c.curve && c.curve.length ? nearestCurvePoint(c.curve, c.threshold) : undefined;
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-6 lg:grid-cols-[minmax(0,1fr)_320px]">
      <Card>
        <CardHeader>
          <CardTitle>Risk–coverage</CardTitle>
          {c.calibrated ? <Badge tone="supported">calibrated</Badge> : <Badge tone="partial">defaults, not calibrated</Badge>}
        </CardHeader>
        <CardBody>
          {c.curve && c.curve.length > 1 ? (
            <RiskCoverage curve={c.curve} target={c.target_risk} chosen={c.threshold} />
          ) : (
            <Empty title="No calibration curve yet">
              Run <code className="font-mono">lumen-lab calibrate</code> on a labelled split; it fits the confidence model, picks the threshold with conformal risk control and uploads the curve.
            </Empty>
          )}
        </CardBody>
      </Card>
      <Card>
        <CardHeader><CardTitle>Current decision rule</CardTitle></CardHeader>
        <CardBody className="space-y-2 font-mono text-xs">
          {operating && (
            <div className="mb-3 grid grid-cols-2 gap-2 border-b border-line pb-3 font-sans">
              <RingMeter label="answered at threshold" value={operating.coverage} tone="var(--dense)" />
              <RingMeter label="risk at threshold" value={operating.risk} tone={operating.risk > c.target_risk ? "var(--unsupported)" : "var(--supported)"} mark={c.target_risk} markLabel="target" max={Math.min(1, c.target_risk * 2)} lowerIsBetter />
            </div>
          )}
          <div className="flex justify-between"><span className="text-faint">target risk</span><span>{percent(c.target_risk)}</span></div>
          <div className="flex justify-between"><span className="text-faint">threshold</span><span>{formatScore(c.threshold, 3)}</span></div>
          <div className="flex justify-between"><span className="text-faint">retrieval floor</span><span>{formatScore(c.retrieval_floor, 3)}</span></div>
          <div className="flex justify-between gap-4"><span className="text-faint">weights</span><span>top {formatScore(c.w_top, 2)} · gap {formatScore(c.w_gap, 2)} · cov {formatScore(c.w_coverage, 2)}</span></div>
          <div className="flex justify-between"><span className="text-faint">bias</span><span>{formatScore(c.bias, 2)}</span></div>
          <div className="flex justify-between"><span className="text-faint">cases</span><span>{c.calibration_cases}</span></div>
          <p className="pt-2 font-sans text-[11px] leading-5 text-muted">
            The guarantee holds only for questions like the calibration set. With about 150 cases the bound is loose; the upper curve shows it.
          </p>
        </CardBody>
      </Card>
    </div>
  );
}

function Prompts() {
  const prompts = usePrompts();
  if (prompts.isLoading) return <Skeleton className="h-48" />;
  if (!prompts.data?.length) return <Empty title="No prompt versions recorded yet" />;
  return (
    <ul className="space-y-3">
      {(prompts.data ?? []).map((p) => (
        <li key={`${p.name}-${p.version}`}>
          <Card>
            <CardHeader>
              <CardTitle className="font-mono">{p.name} v{p.version}</CardTitle>
              <span className="font-mono text-[11px] text-faint">{p.content_hash.slice(0, 12)} · {timeAgo(p.created_at)}</span>
            </CardHeader>
            <pre className="max-h-64 overflow-auto overscroll-contain whitespace-pre-wrap p-4 font-mono text-[11px] text-muted">{p.body}</pre>
          </Card>
        </li>
      ))}
    </ul>
  );
}

export default function LabScreen() {
  const search = useSearch({ from: "/lab" });
  const navigate = useNavigate({ from: "/lab" });
  const { collection } = useCollection();
  const experiments = useExperiments();
  const list = useMemo(
    () => [...(experiments.data ?? [])].filter((e) => !collection || e.collection_id === collection.id).sort((a, b) => b.created_at - a.created_at),
    [experiments.data, collection],
  );
  const experimentId = search.experiment ?? list[0]?.id;
  const detail = useExperiment(experimentId);
  const [metric, setMetric] = useState("recall_at_budget");
  const frontier = useFrontier(experimentId, metric);
  const sets = useEvalSets(collection?.id);
  const [setId, setSetId] = useState<string>();
  const activeSet = setId ?? detail.data?.experiment.eval_set_id ?? sets.data?.[0]?.id;
  const cases = useEvalCases(detail.data?.experiment.eval_set_id ?? undefined);
  const [failConfig, setFailConfig] = useState<string>();
  const results = detail.data?.results ?? [];
  const failResult = results.find((r) => r.config_name === failConfig) ?? [...results].sort((a, b) => (b.metrics.recall_at_budget ?? 0) - (a.metrics.recall_at_budget ?? 0))[0];

  return (
    <div className="mx-auto max-w-7xl space-y-6 px-4 py-6 sm:px-6 sm:py-8">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <p className="label-mono">03 · measurement</p>
          <h1 className="mt-1 text-xl font-medium tracking-tight">Lab</h1>
          <p className="mt-1 text-sm text-muted">Test sets, experiments, the Pareto frontier, failures and calibration.</p>
        </div>
        <label className="grid w-full gap-1 text-xs text-muted sm:w-80">
          Experiment
          <Select className="w-full" value={experimentId ?? ""} onChange={(e) => navigate({ search: (s) => ({ ...s, experiment: e.target.value }) })}>
            {list.map((e) => (
              <option key={e.id} value={e.id}>
                {e.name} · {e.data_source} · {timeAgo(e.created_at)}
              </option>
            ))}
          </Select>
        </label>
      </div>

      <Tabs value={search.tab ?? "leaderboard"} onValueChange={(tab) => navigate({ search: (s) => ({ ...s, tab }) })}>
        <TabsList>
          <TabsTrigger value="leaderboard">Leaderboard</TabsTrigger>
          <TabsTrigger value="pareto">Pareto</TabsTrigger>
          <TabsTrigger value="failures">Failures</TabsTrigger>
          <TabsTrigger value="review">Test sets</TabsTrigger>
          <TabsTrigger value="calibration">Calibration</TabsTrigger>
          <TabsTrigger value="prompts">Prompts</TabsTrigger>
        </TabsList>

        <TabsContent value="leaderboard" className="space-y-4">
          {!experimentId ? (
            <Empty icon={<FlaskConical />} title="No experiments yet">
              Run <code className="font-mono">uv run lumen-lab stage1 --collection {collection?.name ?? "docs"} --eval-set … --name baseline</code> from <code className="font-mono">python/</code>.
            </Empty>
          ) : detail.isLoading ? (
            <Skeleton className="h-64" />
          ) : detail.data ? (
            <>
              <DataSource source={detail.data.experiment.data_source} />
              {detail.data.experiment.notes && <p className="text-sm text-muted">{detail.data.experiment.notes}</p>}
              <Leaderboard results={results} metric={metric} setMetric={setMetric} />
            </>
          ) : (
            <ErrorNote error={detail.error} />
          )}
        </TabsContent>

        <TabsContent value="pareto" className="space-y-3">
          <div className="flex items-center gap-2 text-xs text-muted">
            Quality metric
            <Select className="h-7 w-44 text-xs" value={metric} onChange={(e) => setMetric(e.target.value)}>
              {METRICS.map((m) => <option key={m.key} value={m.key}>{m.label}</option>)}
            </Select>
          </div>
          {!experimentId ? (
            <Empty icon={<FlaskConical />} title="No experiments yet" />
          ) : frontier.error ? (
            <ErrorNote error={frontier.error} />
          ) : frontier.data ? (
            frontier.data.length ? <ParetoChart points={frontier.data} metric={metric} /> : <Empty title="No configurations to compare" />
          ) : (
            <Skeleton className="h-72" />
          )}
        </TabsContent>

        <TabsContent value="failures" className="space-y-3">
          <Select className="w-full text-xs sm:w-72" aria-label="Configuration" value={failResult?.config_name ?? ""} onChange={(e) => setFailConfig(e.target.value)}>
            {results.map((r) => <option key={r.id} value={r.config_name}>{r.config_name}</option>)}
          </Select>
          <Failures result={failResult} cases={cases.data ?? []} />
        </TabsContent>

        <TabsContent value="review" className="space-y-4">
          <div className="flex flex-wrap items-center gap-3">
            <Select className="w-full text-xs sm:w-80" aria-label="Eval set" value={activeSet ?? ""} onChange={(e) => setSetId(e.target.value)}>
              {(sets.data ?? []).map((s) => <option key={s.id} value={s.id}>{s.name} · {s.case_count} cases</option>)}
            </Select>
            <span className="text-xs text-faint">Select text in the passage to move the gold span, then accept or reject.</span>
          </div>
          {activeSet ? <Review setId={activeSet} /> : sets.isLoading ? <Skeleton className="h-64" /> : <Empty title="No eval sets for this collection" />}
        </TabsContent>

        <TabsContent value="calibration"><Calibration /></TabsContent>
        <TabsContent value="prompts"><Prompts /></TabsContent>
      </Tabs>
    </div>
  );
}
