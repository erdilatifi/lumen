import math
import random
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab import runner, stats
from lumen_lab.client import Lumen

METRIC = "recall_at_budget"
RUNGS = (50, 150)
KEEP = 1 / 3
CANDIDATES = (
    "pack-mmr-05",
    "pack-mmr-07",
    "pack-mmr-09",
    "pack-submodular",
    "probe-deep",
    "probe-rerank40",
    "probe-rrf10",
    "probe-rrf60",
)

Evaluate = Callable[[str, list[str]], dict[str, dict[str, Any]]]


@dataclass(frozen=True)
class Point:
    arm: str
    questions: int
    recall: float
    p95_ms: float
    pruned_at: int | None = None
    comparison: stats.Comparison | None = None
    winner: bool = False


def evaluator(
    client: Lumen, collection: str, arms: Mapping[str, runner.Arm], cases: Mapping[str, dict[str, Any]], out: Path
) -> Evaluate:
    def evaluate(arm: str, ids: list[str]) -> dict[str, dict[str, Any]]:
        path = out / f"{arm.replace('/', '__')}.jsonl"
        rows = runner.run_arm(client, collection, arms[arm], [cases[i] for i in ids], path)
        return {r["case_id"]: r for r in rows}

    return evaluate


def rungs(total: int, steps: Sequence[int] = RUNGS) -> list[int]:
    return [n for n in steps if n < total] + [total]


def order(ids: Sequence[str], seed: int = 7) -> list[str]:
    shuffled = sorted(ids)
    random.Random(seed).shuffle(shuffled)
    return shuffled


def survivors(scores: Mapping[str, float], baseline: str, keep: float = KEEP) -> list[str]:
    candidates = sorted((a for a in scores if a != baseline), key=lambda a: -scores[a])
    slots = math.ceil(len(candidates) * keep)
    cut = scores[candidates[slots - 1]] if slots else math.inf
    kept = [a for a in candidates if scores[a] >= cut]
    return [baseline, *kept] if baseline in scores else kept


def mean(rows: Mapping[str, dict[str, Any]], ids: Sequence[str]) -> float:
    return float(np.mean([rows[i][METRIC] for i in ids]))


def p95(rows: Mapping[str, dict[str, Any]], ids: Sequence[str]) -> float:
    return float(np.percentile([rows[i]["latency_ms"] for i in ids], 95))


def dominated(a: Point, b: Point) -> bool:
    return b.recall >= a.recall and b.p95_ms <= a.p95_ms and (b.recall > a.recall or b.p95_ms < a.p95_ms)


def front(points: Sequence[Point]) -> list[Point]:
    return [p for p in points if not any(dominated(p, q) for q in points if q is not p)]


def halve(
    arms: Sequence[str], baseline: str, ids: Sequence[str], evaluate: Evaluate, steps: Sequence[int] = RUNGS
) -> list[Point]:
    alive = list(arms)
    rows: dict[str, dict[str, dict[str, Any]]] = {a: {} for a in arms}
    pruned: dict[str, int] = {}
    for n in rungs(len(ids), steps):
        chosen = list(ids[:n])
        for arm in alive:
            rows[arm] |= evaluate(arm, [i for i in chosen if i not in rows[arm]])
        if n == len(ids):
            break
        kept = survivors({a: mean(rows[a], chosen) for a in alive}, baseline)
        pruned |= {a: n for a in alive if a not in kept}
        alive = kept
    full = [a for a in alive if a != baseline]
    base = [rows[baseline][i][METRIC] for i in ids]
    sweep = {r.name: r for r in stats.sweep(base, {a: [rows[a][i][METRIC] for i in ids] for a in full})}
    points = []
    for arm in arms:
        seen = [i for i in ids if i in rows[arm]]
        row = sweep.get(arm)
        comparison = row.comparison if row else None
        if arm != baseline and row is None:
            comparison = stats.paired([rows[arm][i][METRIC] for i in seen], [rows[baseline][i][METRIC] for i in seen])
        winner = bool(row and row.distinguishable and row.comparison.delta.mean > 0)
        points.append(
            Point(arm, len(seen), mean(rows[arm], seen), p95(rows[arm], seen), pruned.get(arm), comparison, winner)
        )
    return points


def table(points: Sequence[Point]) -> str:
    finished = [p for p in points if p.pruned_at is None]
    on_front = {p.arm for p in front(finished)}
    lines = [
        "| Arm | Questions | Recall@budget | p95 ms | Δ recall vs baseline on its questions [95% CI]"
        " | raw p | Pareto | BH winner |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for p in sorted(points, key=lambda p: (-p.questions, -p.recall)):
        c = p.comparison
        delta = f"{c.delta.mean:+.3f} [{c.delta.low:+.3f}, {c.delta.high:+.3f}]" if c else "—"
        pvalue = f"{c.p_value:.3f}" if c else "—"
        status = "yes" if p.arm in on_front else f"pruned at {p.pruned_at}" if p.pruned_at else "no"
        cells = [p.arm, str(p.questions), f"{p.recall:.3f}", f"{p.p95_ms:.0f}", delta, pvalue, status]
        lines.append("| " + " | ".join(cells) + f" | {'yes' if p.winner else 'no'} |")
    return "\n".join(lines)
