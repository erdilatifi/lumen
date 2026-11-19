import json
import time
import uuid
from collections.abc import Callable
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab import spans, stats
from lumen_lab.client import Lumen
from lumen_lab.paths import RUNS

BUDGET_TOKENS = 2000
METRICS = ("recall_at_budget", "context_precision", "mrr", "ndcg_at_10")


@dataclass(frozen=True)
class Arm:
    name: str
    index_id: str
    pipeline: str
    dense: bool = True
    keyword: bool = True
    rerank: bool | None = False
    override: str | None = None

    @property
    def mode(self) -> str:
        return "hybrid" if self.dense and self.keyword else "dense" if self.dense else "bm25"


def arms_for(indexes: list[dict[str, Any]], modes: tuple[str, ...] = ("hybrid", "dense", "bm25")) -> list[Arm]:
    flags = {"hybrid": (True, True), "dense": (True, False), "bm25": (False, True)}
    out = []
    for index in indexes:
        pipeline = index.get("pipeline") or index["id"][:8]
        for mode in modes:
            dense, keyword = flags[mode]
            out.append(Arm(f"{pipeline}/{mode}", index["id"], pipeline, dense, keyword))
    return out


def scored(cases: list[dict[str, Any]]) -> list[dict[str, Any]]:
    return [c for c in cases if not c["stale"] and c.get("review") != "rejected"]


def to_spans(items: list[dict[str, Any]]) -> list[spans.Span]:
    return [spans.Span(i["document_id"], int(i["start"]), int(i["end"])) for i in items]


def score_case(case: dict[str, Any], result: dict[str, Any]) -> dict[str, Any]:
    gold = to_spans(case["gold_spans"])
    context = to_spans(result["sources"])
    ranked = to_spans([h["chunk"] for h in result["hits"]])
    row: dict[str, Any] = {
        "case_id": case["id"],
        "kind": case["kind"],
        "split": case["split"],
        "latency_ms": result["timings"]["total_ms"],
        "signals": result["signals"],
        "context_tokens": sum(s["tokens"] for s in result["sources"]),
    }
    if gold:
        row |= {
            "recall_at_budget": spans.recall(gold, context),
            "context_precision": spans.precision(gold, context),
            "mrr": spans.reciprocal_rank(gold, ranked),
            "ndcg_at_10": spans.ndcg(gold, ranked, 10),
        }
    return row


def request_options(arm: Arm) -> dict[str, Any]:
    options = {
        "index_id": arm.index_id,
        "pipeline": arm.override,
        "dense": arm.dense,
        "keyword": arm.keyword,
        "rerank": arm.rerank,
        "budget_tokens": BUDGET_TOKENS,
        "k": 20,
    }
    return {k: v for k, v in options.items() if v is not None}


def run_arm(
    client: Lumen,
    collection: str,
    arm: Arm,
    cases: list[dict[str, Any]],
    out: Path,
    progress: Callable[[str, int, int], None] = lambda arm, done, total: None,
) -> list[dict[str, Any]]:
    done: dict[str, dict[str, Any]] = {}
    if out.exists():
        for line in out.read_text(encoding="utf-8").splitlines():
            row = json.loads(line)
            done[row["case_id"]] = row
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("a", encoding="utf-8") as sink:
        for i, case in enumerate(cases):
            if case["id"] in done:
                continue
            result = client.retrieve(collection, case["question"], **request_options(arm))
            row = score_case(case, result)
            done[case["id"]] = row
            sink.write(json.dumps(row) + "\n")
            progress(arm.name, i + 1, len(cases))
    return [done[c["id"]] for c in cases]


def summarize(rows: list[dict[str, Any]]) -> tuple[dict[str, float], dict[str, Any], float, float]:
    answerable = [r for r in rows if "recall_at_budget" in r]
    metrics: dict[str, float] = {}
    intervals: dict[str, Any] = {}
    for m in METRICS:
        e = stats.bootstrap([r[m] for r in answerable])
        metrics[m] = e.mean
        intervals[m] = {"low": e.low, "high": e.high, "n": e.n}
    latencies = [r["latency_ms"] for r in rows]
    metrics["context_tokens"] = float(np.mean([r["context_tokens"] for r in rows])) if rows else 0.0
    return metrics, intervals, float(np.percentile(latencies, 50)), float(np.percentile(latencies, 95))


def stage1(
    client: Lumen,
    collection: str,
    eval_set: dict[str, Any],
    arms: list[Arm],
    data_source: str,
    name: str,
    notes: str = "",
    progress: Callable[[str, int, int], None] = lambda arm, done, total: None,
    splits: tuple[str, ...] = ("train", "dev", "test"),
) -> dict[str, Any]:
    cases = client.cases(eval_set["id"])
    cases = [c for c in scored(cases) if c["split"] in splits]
    experiment_id = uuid.uuid5(uuid.NAMESPACE_URL, f"lumen/{eval_set['id']}/{name}").hex
    root = RUNS / experiment_id
    results = []
    for arm in arms:
        rows = run_arm(client, collection, arm, cases, root / f"{arm.name.replace('/', '__')}.jsonl", progress)
        metrics, intervals, p50, p95 = summarize(rows)
        results.append(
            {
                "id": uuid.uuid5(uuid.NAMESPACE_URL, f"{experiment_id}/{arm.name}").hex,
                "experiment_id": experiment_id,
                "config_name": arm.name,
                "config": asdict(arm) | {"mode": arm.mode, "budget_tokens": BUDGET_TOKENS},
                "metrics": metrics,
                "intervals": intervals,
                "latency_p50_ms": p50,
                "latency_p95_ms": p95,
                "cost": 0.0,
                "per_case": rows,
                "created_at": int(time.time() * 1000),
            }
        )
    experiment = {
        "id": experiment_id,
        "name": name,
        "collection_id": eval_set["collection_id"],
        "eval_set_id": eval_set["id"],
        "stage": "retrieval",
        "data_source": data_source,
        "notes": notes,
        "created_at": int(time.time() * 1000),
    }
    detail: dict[str, Any] = client.put("/v1/experiments", {"experiment": experiment, "results": results})
    (root / "experiment.json").write_text(json.dumps(detail, indent=2), encoding="utf-8")
    return detail


def leaderboard(detail: dict[str, Any]) -> str:
    rows = sorted(detail["results"], key=lambda r: -r["metrics"]["recall_at_budget"])
    source = detail["experiment"]["data_source"]
    lines = [
        f"Data source: **{source}**. Intervals are bootstrap 95%.",
        "",
        "| Config | Recall@2k | Context precision | MRR | nDCG@10 | p95 ms |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for r in rows:
        cells = " | ".join(cell(r, key) for key in METRICS)
        lines.append(f"| {r['config_name']} | {cells} | {r['latency_p95_ms']:.0f} |")
    return "\n".join(lines)


def sweep_table(results: list[dict[str, Any]], baseline: str, metric: str = "recall_at_budget") -> str:
    values = {
        r["config_name"]: {row["case_id"]: row[metric] for row in r["per_case"] if metric in row} for r in results
    }
    if baseline not in values:
        return ""
    ids = sorted(set.intersection(*(set(v) for v in values.values())))
    candidates = {name: [v[i] for i in ids] for name, v in values.items() if name != baseline}
    rows = stats.sweep([values[baseline][i] for i in ids], candidates)
    lines = [
        f"Paired against `{baseline}` on {len(ids)} shared questions ({metric}); "
        f"sign-flip permutation p, Benjamini-Hochberg at q={stats.FDR:.2f}.",
        "",
        "| Config | Delta [95%] | p | MDE | Verdict |",
        "| --- | --- | --- | --- | --- |",
    ]
    for row in rows:
        d, c = row.comparison.delta, row.comparison
        lines.append(
            f"| {row.name} | {d.mean:+.3f} [{d.low:+.3f}, {d.high:+.3f}] | {c.p_value:.3f} | {c.mde:.3f} "
            f"| {row.verdict} |"
        )
    return "\n".join(lines)


def cell(result: dict[str, Any], key: str) -> str:
    interval = result["intervals"][key]
    return f"{result['metrics'][key]:.3f} [{interval['low']:.3f}, {interval['high']:.3f}]"
