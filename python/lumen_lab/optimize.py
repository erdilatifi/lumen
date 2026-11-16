import json
import random
import time
import uuid
from collections.abc import Callable, Sequence
from dataclasses import asdict, dataclass, replace
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab import holdout, spans, stats
from lumen_lab.client import Lumen

KEPT = ("id", "document_id", "start", "end", "ordinal", "tokens", "text")


@dataclass(frozen=True)
class Config:
    fusion: str = "rrf"
    rrf_k: float = 10.0
    w_keyword: float = 1.0
    alpha: float = 0.5
    depth: int = 40
    fused_k: int = 20
    rerank_n: int = 0
    blend: float = 0.0
    budget: int = 2000
    diversity: float = 0.0

    def name(self) -> str:
        fusion = f"rrf k{self.rrf_k:g} w{self.w_keyword:.2f}" if self.fusion == "rrf" else f"convex a{self.alpha:.2f}"
        rerank = f" rerank{self.rerank_n} b{self.blend:.2f}" if self.rerank_n else ""
        mmr = f" mmr{self.diversity:.2f}" if self.diversity else ""
        return f"{fusion} d{self.depth} f{self.fused_k}{rerank} t{self.budget}{mmr}"


BASELINE = Config()
SPACE: dict[str, Sequence[Any]] = {
    "fusion": ("rrf", "convex"),
    "rrf_k": (1.0, 5.0, 10.0, 20.0, 40.0, 60.0),
    "w_keyword": (0.0, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0),
    "alpha": (0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8),
    "depth": (10, 20, 30, 40),
    "fused_k": (5, 10, 15, 20, 30, 40),
    "rerank_n": (0, 0, 5, 10, 15, 20, 30, 40),
    "blend": (0.0, 0.25, 0.5, 0.75),
    "budget": (500, 750, 1000, 1500, 2000),
    "diversity": (0.0, 0.0, 0.1, 0.2, 0.4),
}


def dump(
    client: Lumen,
    collection: str,
    set_name: str,
    cases: list[dict[str, Any]],
    pipeline: str,
    out: Path,
    progress: Callable[[int, int], None] = lambda done, total: None,
) -> None:
    seen = (
        {json.loads(line)["case_id"] for line in out.read_text(encoding="utf-8").splitlines()}
        if out.exists()
        else set()
    )
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("a", encoding="utf-8") as sink:
        for i, case in enumerate(cases):
            if case["id"] in seen:
                continue
            result = client.retrieve(collection, case["question"], pipeline=pipeline, k=100, budget_tokens=2000)
            hits = [
                {
                    "dense_rank": h["dense_rank"],
                    "dense_score": h["dense_score"],
                    "keyword_rank": h["keyword_rank"],
                    "keyword_score": h["keyword_score"],
                    "rerank": h["rerank_score"],
                    **{k: h["chunk"][k] for k in KEPT},
                }
                for h in result["hits"]
            ]
            row = {
                "case_id": case["id"],
                "set": set_name,
                "split": holdout.split(case),
                "gold": case["gold_spans"],
                "hits": hits,
                "timings": result["timings"],
            }
            sink.write(json.dumps(row, ensure_ascii=False) + "\n")
            progress(i + 1, len(cases))


def load(paths: Sequence[Path]) -> list[dict[str, Any]]:
    rows = []
    for path in paths:
        for line in path.read_text(encoding="utf-8").splitlines():
            row = json.loads(line)
            for hit in row["hits"]:
                hit["words"] = frozenset(hit.pop("text").lower().split())
            rows.append(row)
    return rows


def minmax(values: dict[int, float]) -> dict[int, float]:
    if not values:
        return {}
    lo, hi = min(values.values()), max(values.values())
    return {i: (v - lo) / (hi - lo) if hi > lo else 1.0 for i, v in values.items()}


def fuse(hits: list[dict[str, Any]], c: Config) -> list[int]:
    dense = {i: h for i, h in enumerate(hits) if h["dense_rank"] is not None and h["dense_rank"] < c.depth}
    keyword = {i: h for i, h in enumerate(hits) if h["keyword_rank"] is not None and h["keyword_rank"] < c.depth}
    score: dict[int, float] = {}
    if c.fusion == "rrf":
        for i, h in dense.items():
            score[i] = score.get(i, 0.0) + 1.0 / (c.rrf_k + h["dense_rank"] + 1)
        for i, h in keyword.items():
            score[i] = score.get(i, 0.0) + c.w_keyword / (c.rrf_k + h["keyword_rank"] + 1)
    else:
        d = minmax({i: h["dense_score"] for i, h in dense.items()})
        k = minmax({i: h["keyword_score"] for i, h in keyword.items()})
        for i in set(d) | set(k):
            score[i] = c.alpha * d.get(i, 0.0) + (1 - c.alpha) * k.get(i, 0.0)
    order = sorted(score, key=lambda i: (-score[i], i))[: c.fused_k]
    if not c.rerank_n:
        return order
    head, tail = order[: c.rerank_n], order[c.rerank_n :]
    rerank = {i: hits[i]["rerank"] if hits[i]["rerank"] is not None else -1.0 for i in head}
    fused = minmax({i: score[i] for i in head})
    head.sort(key=lambda i: -((1 - c.blend) * rerank[i] + c.blend * fused[i]))
    return head + tail


def jaccard(a: frozenset[str], b: frozenset[str]) -> float:
    return len(a & b) / len(a | b) if a and b else 0.0


def select(hits: list[dict[str, Any]], order: list[int], c: Config) -> list[int]:
    if c.diversity:
        remaining = list(order)
        ranked: list[int] = []
        while remaining:
            rel = {i: 1.0 - order.index(i) / len(order) for i in remaining}
            best = max(
                remaining,
                key=lambda i: (
                    rel[i]
                    - c.diversity * max((jaccard(hits[i]["words"], hits[j]["words"]) for j in ranked), default=0.0)
                ),
            )
            ranked.append(best)
            remaining.remove(best)
        order = ranked
    chosen: list[int] = []
    used = 0
    for i in order:
        h = hits[i]
        span = max(1, h["end"] - h["start"])
        shared = min(
            span,
            sum(
                max(0, min(h["end"], hits[j]["end"]) - max(h["start"], hits[j]["start"]))
                for j in chosen
                if hits[j]["document_id"] == h["document_id"]
            ),
        )
        cost = h["tokens"] - h["tokens"] * shared // span
        if used + cost > c.budget:
            continue
        used += cost
        chosen.append(i)
    return chosen


def evaluate_case(row: dict[str, Any], c: Config) -> dict[str, float]:
    hits = row["hits"]
    order = fuse(hits, c)
    chosen = select(hits, order, c)
    gold = [spans.Span(g["document_id"], g["start"], g["end"]) for g in row["gold"]]
    ranked = [spans.Span(hits[i]["document_id"], hits[i]["start"], hits[i]["end"]) for i in order]
    context = [ranked[order.index(i)] for i in chosen]
    tokens = sum(hits[i]["tokens"] for i in chosen)
    return {
        "recall": spans.recall(gold, context),
        "ndcg": spans.ndcg(gold, ranked, 10),
        "mrr": spans.reciprocal_rank(gold, ranked),
        "tokens": float(tokens),
    }


@dataclass(frozen=True)
class Cost:
    base_ms: float
    rerank_ms_per_pair: float

    def latency(self, c: Config) -> float:
        return self.base_ms + self.rerank_ms_per_pair * c.rerank_n


def cost_model(rows: list[dict[str, Any]]) -> Cost:
    base = [r["timings"]["total_ms"] - r["timings"]["rerank_ms"] for r in rows]
    per_pair = [r["timings"]["rerank_ms"] / sum(h["rerank"] is not None for h in r["hits"]) for r in rows if r["hits"]]
    return Cost(float(np.median(base)), float(np.median(per_pair)))


def score(rows: list[dict[str, Any]], c: Config, cost: Cost) -> dict[str, float]:
    per = [evaluate_case(r, c) for r in rows]
    out = {k: float(np.mean([p[k] for p in per])) for k in ("recall", "ndcg", "mrr", "tokens")}
    out["latency_ms"] = cost.latency(c)
    return out


def dominates(a: dict[str, float], b: dict[str, float]) -> bool:
    better_or_equal = a["recall"] >= b["recall"] and a["tokens"] <= b["tokens"] and a["latency_ms"] <= b["latency_ms"]
    strictly = a["recall"] > b["recall"] or a["tokens"] < b["tokens"] or a["latency_ms"] < b["latency_ms"]
    return better_or_equal and strictly


def front(results: list[tuple[Config, dict[str, float]]]) -> list[tuple[Config, dict[str, float]]]:
    return [r for r in results if not any(dominates(o[1], r[1]) for o in results)]


def sample(rng: random.Random) -> Config:
    return Config(**{k: rng.choice(v) for k, v in SPACE.items()})


def mutate(c: Config, rng: random.Random) -> Config:
    keys = rng.sample(list(SPACE), rng.choice((1, 1, 2, 3)))
    return replace(c, **{k: rng.choice(SPACE[k]) for k in keys})


def search(
    rows: list[dict[str, Any]],
    cost: Cost,
    seed: int = 7,
    initial: int = 200,
    generations: int = 12,
    children: int = 60,
    progress: Callable[[int, int], None] = lambda done, total: None,
) -> list[tuple[Config, dict[str, float]]]:
    rng = random.Random(seed)
    seen: dict[Config, dict[str, float]] = {}

    def run(c: Config) -> None:
        if c not in seen:
            seen[c] = score(rows, c, cost)

    run(BASELINE)
    for _ in range(initial):
        run(sample(rng))
    for g in range(generations):
        parents = front(list(seen.items()))
        for _ in range(children):
            run(mutate(rng.choice(parents)[0], rng))
        progress(g + 1, generations)
    return list(seen.items())


def knee(results: list[tuple[Config, dict[str, float]]], baseline: dict[str, float]) -> tuple[Config, dict[str, float]]:
    fit = [r for r in front(results) if r[1]["recall"] >= baseline["recall"]]
    return min(
        fit,
        key=lambda r: (
            r[1]["latency_ms"] / max(1.0, baseline["latency_ms"]) + r[1]["tokens"] / baseline["tokens"],
            -r[1]["recall"],
        ),
    )


def paired(rows: list[dict[str, Any]], a: Config, b: Config, metric: str = "recall") -> stats.Comparison:
    return stats.paired([evaluate_case(r, a)[metric] for r in rows], [evaluate_case(r, b)[metric] for r in rows])


def split_rows(rows: list[dict[str, Any]], split: str) -> list[dict[str, Any]]:
    return [r for r in rows if r["split"] == split and r["gold"]]


def to_dict(c: Config) -> dict[str, Any]:
    return asdict(c)


def per_case(rows: list[dict[str, Any]], c: Config) -> list[dict[str, float]]:
    return [evaluate_case(r, c) for r in rows]


def thin(results: list[tuple[Config, dict[str, float]]], keep: int) -> list[tuple[Config, dict[str, float]]]:
    ordered = sorted(results, key=lambda r: (r[1]["latency_ms"], r[1]["tokens"]))
    if len(ordered) <= keep:
        return ordered
    step = (len(ordered) - 1) / (keep - 1)
    return [ordered[round(i * step)] for i in range(keep)]


METRIC_KEYS = {"recall_at_budget": "recall", "ndcg_at_10": "ndcg", "mrr": "mrr", "context_tokens": "tokens"}


def result(experiment_id: str, label: str, c: Config, rows: list[dict[str, Any]], cost: Cost) -> dict[str, Any]:
    per = per_case(rows, c)
    estimates = {key: stats.bootstrap([p[field] for p in per]) for key, field in METRIC_KEYS.items()}
    latency = cost.latency(c)
    return {
        "id": uuid.uuid5(uuid.NAMESPACE_URL, f"{experiment_id}/{c.name()}").hex,
        "experiment_id": experiment_id,
        "config_name": label,
        "config": to_dict(c),
        "metrics": {key: e.mean for key, e in estimates.items()},
        "intervals": {key: asdict(e) for key, e in estimates.items()},
        "latency_p50_ms": latency,
        "latency_p95_ms": latency,
        "cost": estimates["context_tokens"].mean / 1000,
        "per_case": None,
        "created_at": int(time.time() * 1000),
    }


def upload(
    client: Lumen,
    eval_set: dict[str, Any],
    name: str,
    configs: list[tuple[str, Config]],
    rows: list[dict[str, Any]],
    cost: Cost,
    data_source: str,
    notes: str,
) -> dict[str, Any]:
    experiment_id = uuid.uuid5(uuid.NAMESPACE_URL, f"lumen/{eval_set['id']}/{name}").hex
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
    results = [result(experiment_id, label, c, rows, cost) for label, c in configs]
    detail: dict[str, Any] = client.put("/v1/experiments", {"experiment": experiment, "results": results})
    return detail
