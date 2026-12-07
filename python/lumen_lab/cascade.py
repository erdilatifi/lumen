import hashlib
import json
import math
import subprocess
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab import bakeoff, reference

SMALL = "nli-deberta-v3-xsmall"
LARGE = "nli-deberta-v3-small"
CASCADE = "cascade"
LOWS = (0.05, 0.1, 0.2, 0.3)
HIGHS = (0.9, 0.95, 0.98, 0.99)
FALLBACK = (0.0, 1.01)
TOLERANCE = 0.01
LATENCY_FACTOR = 3.0
ACCURACY_MARGIN = 0.02
PRESETS = (reference.HIGH, reference.CERTIFIED)
PATH = tuple(sorted(reference.GRID, reverse=True))


def checkable(clusters: Sequence[Sequence[bakeoff.Sentence]], label: str) -> list[list[bakeoff.Sentence]]:
    kept = [[s for s in c if not s.missing[label]] for c in clusters]
    return [c for c in kept if c]


def in_band(score: float, low: float, high: float) -> bool:
    return low <= score < high


def routed(low: float, high: float, small: str = SMALL, large: str = LARGE) -> Callable[[bakeoff.Sentence], float]:
    return lambda s: s.scores[large] if in_band(s.scores[small], low, high) else s.scores[small]


def candidate(rows: Sequence[bakeoff.Sentence], low: float, high: float) -> dict[str, Any]:
    escalated = sum(in_band(s.scores[SMALL], low, high) for s in rows)
    return {
        "low": low,
        "high": high,
        "escalated": escalated,
        "share": escalated / len(rows),
        "auroc": bakeoff.auroc(rows, routed(low, high)),
    }


RAGTRUTH_LABELS = "fit split, external human labels (RAGTruth QA)"
SWAP_LABELS = "dev half of claims-swaps-v2, constructed labels"


def choose_band(clusters: Sequence[Sequence[bakeoff.Sentence]], label_type: str = RAGTRUTH_LABELS) -> dict[str, Any]:
    rows = [s for c in checkable(clusters, SMALL) for s in c]
    large = bakeoff.auroc(rows, bakeoff.plain(LARGE))
    small = bakeoff.auroc(rows, bakeoff.plain(SMALL))
    floor = large - TOLERANCE
    grid = [candidate(rows, low, high) for low in LOWS for high in HIGHS]
    qualifying = [c for c in grid if c["auroc"] >= floor]
    chosen = min(qualifying, key=lambda c: (c["share"], c["low"], c["high"])) if qualifying else None
    return {
        "label_type": label_type,
        "sentences": len(rows),
        "unsupported": sum(s.unsupported for s in rows),
        "small": SMALL,
        "large": LARGE,
        "small_auroc": small,
        "large_auroc": large,
        "floor": floor,
        "grid": grid,
        "fallback": chosen is None,
        "low": chosen["low"] if chosen else FALLBACK[0],
        "high": chosen["high"] if chosen else FALLBACK[1],
    }


def swap_sentences(claims: Sequence[Mapping[str, Any]], scored: Sequence[Mapping[str, Any]]) -> list[bakeoff.Sentence]:
    score = {(r["id"], r["verifier"]): float(r["score"]) for r in scored}
    return [
        bakeoff.Sentence(
            id=c["id"],
            index=0,
            text=c["claim"],
            unsupported=c["label"] != "supported",
            scores={m: score[(c["id"], f"{m} unguarded")] for m in (SMALL, LARGE)},
            guarded={},
            fired={},
            missing={SMALL: False, LARGE: False},
        )
        for c in claims
        if c["split"] == "dev"
    ]


def ltt_answers(items: Sequence[dict[str, Any]]) -> list[dict[str, Any]]:
    return [
        {
            "sentences": [
                {"support": max(0.0, s["support"]), "flagged": s["unsupported"]}
                for s in a["sentences"]
                if s["checkable"]
            ]
        }
        for a in items
    ]


def ltt(lumen: str, answers_file: Path, target: float, delta: float) -> dict[str, Any]:
    grid = ",".join(f"{t:g}" for t in PATH)
    command = [lumen, "stats", "ltt", str(answers_file), "--target", repr(target), "--delta", repr(delta)]
    done = subprocess.run([*command, "--grid", grid], check=True, capture_output=True, text=True)
    result: dict[str, Any] = json.loads(done.stdout)
    return result


def ltt_tables(lumen: str, answers_file: Path) -> list[dict[str, Any]]:
    tables = []
    for name, alpha, delta in PRESETS:
        for m_u in reference.M_U:
            target = alpha * (1 - m_u)
            run = ltt(lumen, answers_file, target, delta / 2)
            tables.append({"preset": name, "alpha": alpha, "delta": delta, "m_u": m_u, "target": target, **run})
    return tables


def escalated(reports: Sequence[dict[str, Any]]) -> int:
    return sum(r.get("verifier", {}).get("escalation", {}).get("escalated", 0) for r in reports)


def verdict(p50: Mapping[str, float], auroc: Mapping[str, float]) -> dict[str, Any]:
    latency_limit = LATENCY_FACTOR * p50[SMALL]
    accuracy_floor = auroc[LARGE] - ACCURACY_MARGIN
    latency = p50[CASCADE] <= latency_limit
    accuracy = auroc[CASCADE] >= accuracy_floor
    return {
        "latency_limit_ms": latency_limit,
        "latency_ratio": p50[CASCADE] / p50[SMALL],
        "latency_met": latency,
        "accuracy_floor": accuracy_floor,
        "accuracy_met": accuracy,
        "met": latency and accuracy,
    }


def point(clusters: Sequence[Sequence[bakeoff.Sentence]], label: str) -> float:
    return bakeoff.auroc([s for c in clusters for s in c], bakeoff.plain(label))


def report(
    clusters: Sequence[Sequence[bakeoff.Sentence]],
    reports: Mapping[str, Sequence[dict[str, Any]]],
    timings: Mapping[str, Mapping[str, Any]],
) -> dict[str, Any]:
    kept = checkable(clusters, SMALL)
    rows = [s for c in kept for s in c]
    labels = (SMALL, LARGE, CASCADE)
    auroc = {label: point(kept, label) for label in labels}
    p50 = {label: float(timings[label]["p50_ms"]) for label in labels}
    up = escalated(reports[CASCADE])

    def gap(x: list[bakeoff.Sentence]) -> float:
        return point([x], CASCADE) - point([x], LARGE)

    def single(label: str) -> Callable[[list[bakeoff.Sentence]], float]:
        return lambda x: point([x], label)

    return {
        "label_type": "calibration split, primary answers, external human labels (RAGTruth QA)",
        "sentences": len(rows),
        "unsupported": sum(s.unsupported for s in rows),
        "clusters": len(kept),
        "auroc": {label: bakeoff.estimate(kept, single(label)) for label in labels},
        "cascade_minus_large": bakeoff.estimate(kept, gap),
        "escalated": up,
        "escalated_share": up / len(rows) if rows else math.nan,
        "timing": {label: dict(timings[label]) for label in labels},
        "t5": verdict(p50, auroc),
    }


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()
