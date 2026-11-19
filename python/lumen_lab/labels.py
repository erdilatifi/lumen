import itertools
import math
from collections import defaultdict
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np

from lumen_lab.claims import kappa
from lumen_lab.stats import Estimate

RELEVANCE_MIN = 0.05
CONFIDENCE_MIN = 0.5
DOUBLE_EVERY = 5
FIELDS = ("answerable", "correct", "supported")


@dataclass(frozen=True)
class Pair:
    first: str
    second: str
    both: int
    first_only: int
    second_only: int
    neither: int

    @property
    def n(self) -> int:
        return self.both + self.first_only + self.second_only + self.neither

    @property
    def phi(self) -> float:
        a, b, c, d = self.both, self.first_only, self.second_only, self.neither
        denominator = math.sqrt((a + b) * (c + d) * (a + c) * (b + d))
        return (a * d - b * c) / denominator if denominator else float("nan")


@dataclass(frozen=True)
class Pick:
    case_id: str
    pick: str
    entropy: float
    cluster: str
    double: bool


def votes(row: Mapping[str, Any]) -> dict[str, bool]:
    answered = row.get("reason") == "answered"
    claims = row.get("claims") or []
    out = {"engine": answered, "judge": bool(row.get("correct"))}
    if answered:
        out["nli"] = bool(claims) and all(c["verdict"] == "supported" for c in claims)
    if row.get("relevance") is not None:
        out["relevance"] = row["relevance"] >= RELEVANCE_MIN
    if row.get("confidence") is not None:
        out["confidence"] = row["confidence"] >= CONFIDENCE_MIN
    if row.get("completeness") is not None:
        out["slots"] = not row.get("missing_slots")
    if row.get("reader_margin") is not None:
        out["reader"] = row["reader_margin"] > 0
    if row.get("support") is not None:
        out["support"] = row["support"] == "supported"
    return out


def error_correlation(rows: Sequence[Mapping[str, Any]], human: Mapping[str, bool]) -> list[Pair]:
    errors: dict[str, dict[str, bool]] = defaultdict(dict)
    for r in rows:
        if r["case_id"] in human:
            for signal, vote in votes(r).items():
                errors[signal][r["case_id"]] = vote != human[r["case_id"]]
    pairs = []
    for first, second in itertools.combinations(sorted(errors), 2):
        shared = [i for i in errors[first] if i in errors[second]]
        cells = [(errors[first][i], errors[second][i]) for i in shared]
        pairs.append(
            Pair(
                first,
                second,
                both=cells.count((True, True)),
                first_only=cells.count((True, False)),
                second_only=cells.count((False, True)),
                neither=cells.count((False, False)),
            )
        )
    return pairs


def correlation_table(pairs: Sequence[Pair]) -> str:
    head = ("Signals", "n", "Both wrong", "First only", "Second only", "Neither", "phi")
    lines = ["| " + " | ".join(head) + " |", "|" + " --- |" * len(head)]
    for p in pairs:
        lines.append(
            f"| {p.first} / {p.second} | {p.n} | {p.both} | {p.first_only} | {p.second_only} | {p.neither} | "
            f"{p.phi:+.2f} |"
        )
    return "\n".join(lines)


def entropy(v: Mapping[str, bool]) -> float:
    p = sum(v.values()) / len(v) if v else 0.0
    return 0.0 if p in (0.0, 1.0) else -(p * math.log2(p) + (1 - p) * math.log2(1 - p))


def kmeans(x: np.ndarray, k: int, seed: int = 7, steps: int = 50) -> np.ndarray:
    rng = np.random.default_rng(seed)
    centres = [x[rng.integers(len(x))]]
    for _ in range(1, k):
        d = np.min([((x - c) ** 2).sum(axis=1) for c in centres], axis=0)
        centres.append(x[rng.choice(len(x), p=d / d.sum())] if d.sum() else x[rng.integers(len(x))])
    c = np.array(centres)
    labels = np.zeros(len(x), dtype=int)
    for _ in range(steps):
        labels = ((x[:, None, :] - c[None, :, :]) ** 2).sum(axis=2).argmin(axis=1)
        moved = np.array([x[labels == j].mean(axis=0) if (labels == j).any() else c[j] for j in range(k)])
        if np.allclose(moved, c):
            break
        c = moved
    return labels


def pick(
    rows: Sequence[Mapping[str, Any]], clusters: Mapping[str, str], n: int, random_share: float = 0.5, seed: int = 7
) -> list[Pick]:
    rng = np.random.default_rng(seed)
    scored = {r["case_id"]: entropy(votes(r)) for r in rows}
    ids = list(scored)
    uniform = [ids[i] for i in rng.permutation(len(ids))[: round(n * random_share)]]
    chosen = [(i, "random") for i in uniform]
    by_cluster: dict[str, list[str]] = defaultdict(list)
    for i in sorted(set(ids) - set(uniform), key=lambda i: -scored[i]):
        if scored[i] > 0:
            by_cluster[clusters[i]].append(i)
    queues = sorted(by_cluster.values(), key=lambda q: -scored[q[0]])
    while len(chosen) < n and any(queues):
        for q in queues:
            if q and len(chosen) < n:
                chosen.append((q.pop(0), "disagreement"))
    return [Pick(i, how, scored[i], clusters[i], k % DOUBLE_EVERY == 0) for k, (i, how) in enumerate(chosen)]


def agreement(first: Sequence[bool], second: Sequence[bool], resamples: int = 2000, seed: int = 7) -> Estimate:
    a = ["yes" if x else "no" for x in first]
    b = ["yes" if x else "no" for x in second]
    labels = ("yes", "no")
    rng = np.random.default_rng(seed)
    n = len(a)
    if n == 0:
        return Estimate(float("nan"), float("nan"), float("nan"), 0)
    draws = [kappa([a[i] for i in idx], [b[i] for i in idx], labels) for idx in rng.integers(0, n, size=(resamples, n))]
    low, high = np.nanpercentile(draws, [2.5, 97.5])
    return Estimate(kappa(a, b, labels), float(low), float(high), n)


def kappa_report(first: Sequence[Mapping[str, Any]], second: Sequence[Mapping[str, Any]]) -> dict[str, Estimate]:
    a = {r["case_id"]: r for r in first}
    b = {r["case_id"]: r for r in second}
    out = {}
    for field in FIELDS:
        shared = [i for i in a if i in b and a[i].get(field) is not None and b[i].get(field) is not None]
        out[field] = agreement([a[i][field] for i in shared], [b[i][field] for i in shared])
    return out
