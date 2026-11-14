import type { CurvePoint, StageTimings } from "@/api/types";

export function niceTicks(min: number, max: number, count = 5) {
  const span = max - min || 1;
  const raw = span / count;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => span / s <= count) ?? mag * 10;
  const out: number[] = [];
  for (let v = Math.ceil(min / step) * step; v <= max + step * 1e-6; v += step) out.push(Number(v.toFixed(10)));
  return out;
}

export function nearestCurvePoint(curve: CurvePoint[], threshold: number) {
  return curve.reduce((best, c) => (Math.abs(c.threshold - threshold) < Math.abs(best.threshold - threshold) ? c : best), curve[0]!);
}

export interface StageBar {
  label: string;
  start: number;
  ms: number;
  color: string;
  dashed?: boolean;
  budget?: number;
}

export function stageBars(t: StageTimings): StageBar[] {
  const retrieval = Math.max(t.embed_ms + t.dense_ms, t.keyword_ms);
  const afterFusion = retrieval + t.fusion_ms;
  const afterRerank = afterFusion + t.rerank_ms;
  const afterPack = afterRerank + t.pack_ms;
  const out: StageBar[] = [
    { label: "Embed query", start: 0, ms: t.embed_ms, color: "var(--dense)", budget: 15 },
    { label: "Dense search", start: t.embed_ms, ms: t.dense_ms, color: "var(--dense)", budget: 10 },
    { label: "BM25", start: 0, ms: t.keyword_ms, color: "var(--keyword)", budget: 5 },
    { label: "Fusion", start: retrieval, ms: t.fusion_ms, color: "var(--fused)", budget: 2 },
  ];
  if (t.rerank_ms > 0) out.push({ label: "Rerank", start: afterFusion, ms: t.rerank_ms, color: "var(--fused)", budget: 250 });
  out.push({ label: "Pack", start: afterRerank, ms: t.pack_ms, color: "var(--fused)" });
  if (t.generate_ms > 0) {
    out.push({ label: "First token", start: afterPack, ms: t.first_token_ms, color: "var(--muted)" });
    out.push({ label: "Generate", start: afterPack, ms: t.generate_ms, color: "var(--muted)" });
  }
  if (t.verify_ms > 0) out.push({ label: "Verify (trails)", start: afterPack, ms: t.verify_ms, color: "var(--supported)", dashed: true });
  return out;
}

export function stageTotal(t: StageTimings, items: StageBar[]) {
  return Math.max(t.total_ms, ...items.map((b) => b.start + b.ms), 1);
}
