import hashlib
import math
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np

ALPHA = 0.01
PERMUTATIONS = 500
BOOTSTRAPS = 500
EWMA_LAMBDA = 0.2
CUSUM_K = 0.5
BINS = 20

Chart = Callable[[float, float, Sequence[float]], np.ndarray]


@dataclass(frozen=True)
class Signal:
    kind: str
    signal: str
    statistic: float
    p: float | None
    alarm: bool
    detail: str


def rbf_mmd(x: np.ndarray, y: np.ndarray, permutations: int = PERMUTATIONS, seed: int = 0) -> tuple[float, float]:
    pooled = np.vstack([x, y])
    sq = np.sum(pooled**2, axis=1)
    dist = np.maximum(sq[:, None] + sq[None, :] - 2 * pooled @ pooled.T, 0.0)
    off = dist[np.triu_indices(len(pooled), 1)]
    width = float(np.median(off)) or 1.0
    kernel = np.exp(-dist / width)
    n = len(x)

    def statistic(order: np.ndarray) -> float:
        k = kernel[np.ix_(order, order)]
        a, b, ab = k[:n, :n], k[n:, n:], k[:n, n:]
        m = len(order) - n
        return float((a.sum() - np.trace(a)) / (n * (n - 1)) + (b.sum() - np.trace(b)) / (m * (m - 1)) - 2 * ab.mean())

    rng = np.random.default_rng(seed)
    observed = statistic(np.arange(len(pooled)))
    hits = sum(statistic(rng.permutation(len(pooled))) >= observed for _ in range(permutations))
    return observed, (hits + 1) / (permutations + 1)


def ks(a: Sequence[float], b: Sequence[float]) -> tuple[float, float]:
    x, y = np.sort(np.asarray(a, dtype=float)), np.sort(np.asarray(b, dtype=float))
    grid = np.concatenate([x, y])
    d = float(np.max(np.abs(np.searchsorted(x, grid, "right") / len(x) - np.searchsorted(y, grid, "right") / len(y))))
    en = math.sqrt(len(x) * len(y) / (len(x) + len(y)))
    lam = (en + 0.12 + 0.11 / en) * d
    if lam < 0.2:
        return d, 1.0
    p = 2 * sum((-1) ** (j - 1) * math.exp(-2 * j * j * lam * lam) for j in range(1, 101))
    return d, min(max(p, 0.0), 1.0)


def js(a: Sequence[float], b: Sequence[float], bins: int = BINS) -> float:
    edges = np.histogram_bin_edges(np.concatenate([np.asarray(a, float), np.asarray(b, float)]), bins=bins)
    p, q = (np.histogram(v, bins=edges)[0] + 1e-9 for v in (a, b))
    p, q = p / p.sum(), q / q.sum()
    m = (p + q) / 2
    return float(math.sqrt(max((np.sum(p * np.log2(p / m)) + np.sum(q * np.log2(q / m))) / 2, 0.0)))


def ewma(mean: float, sd: float, values: Sequence[float]) -> np.ndarray:
    z, path = mean, []
    for t, v in enumerate(values, 1):
        z = EWMA_LAMBDA * v + (1 - EWMA_LAMBDA) * z
        width = sd * math.sqrt(EWMA_LAMBDA / (2 - EWMA_LAMBDA) * (1 - (1 - EWMA_LAMBDA) ** (2 * t)))
        path.append(abs(z - mean) / width)
    return np.asarray(path)


def cusum(mean: float, sd: float, values: Sequence[float]) -> np.ndarray:
    up = down = 0.0
    path = []
    for v in values:
        up = max(0.0, up + v - mean - CUSUM_K * sd)
        down = max(0.0, down + mean - v - CUSUM_K * sd)
        path.append(max(up, down) / sd)
    return np.asarray(path)


def limit(chart: Chart, reference: Sequence[float], n: int, alpha: float = ALPHA, seed: int = 0) -> float:
    rng = np.random.default_rng(seed)
    pool = np.asarray(reference, dtype=float)
    mean, sd = float(pool.mean()), float(pool.std(ddof=1)) or 1e-6
    peaks = [chart(mean, sd, list(rng.choice(pool, n))).max() for _ in range(BOOTSTRAPS)]
    return float(np.quantile(peaks, 1 - alpha))


def crossing(path: np.ndarray, bound: float) -> int | None:
    over = np.flatnonzero(path > bound)
    return int(over[0]) + 1 if len(over) else None


def scores(rows: Sequence[Mapping[str, Any]], key: str) -> list[float]:
    return [float(r["signals"][key]) for r in rows if (r.get("signals") or {}).get(key) is not None]


def abstained(rows: Sequence[Mapping[str, Any]]) -> list[float]:
    return [0.0 if r["answered"] else 1.0 for r in rows]


def ranks(reference: Sequence[float], values: Sequence[float]) -> list[float]:
    pool = np.sort(np.asarray(reference, dtype=float))
    at = np.asarray(values, dtype=float)
    return list((np.searchsorted(pool, at, "left") + np.searchsorted(pool, at, "right")) / (2 * len(pool)))


def chart(signal: str, reference: list[float], live: list[float], alpha: float = ALPHA) -> list[Signal]:
    if len(reference) < 2 or not live:
        return []
    base, ranked = ranks(reference, reference), ranks(reference, live)
    mean, sd = float(np.mean(base)), float(np.std(base, ddof=1)) or 1e-6
    out = []
    for name, fn in (("EWMA", ewma), ("CUSUM", cusum)):
        at = crossing(fn(mean, sd, ranked), limit(fn, base, len(live), alpha))
        detail = f"crossed its bootstrap {1 - alpha:.0%} limit at live question {at}" if at else "within control limits"
        shift = float(np.mean(live) - np.mean(reference))
        out.append(Signal("quality", f"{signal} {name}", shift, None, at is not None, detail))
    return out


def detect(
    reference: Sequence[Mapping[str, Any]],
    live: Sequence[Mapping[str, Any]],
    reference_vectors: np.ndarray | None = None,
    live_vectors: np.ndarray | None = None,
    corpus_share: float | None = None,
    corpus_limit: float | None = None,
    alpha: float = ALPHA,
) -> list[Signal]:
    found: list[Signal] = []
    if (
        reference_vectors is not None
        and live_vectors is not None
        and min(len(reference_vectors), len(live_vectors)) > 1
    ):
        stat, p = rbf_mmd(reference_vectors, live_vectors)
        found.append(
            Signal("query", "question embeddings MMD", stat, p, p < alpha, f"permutation p over {PERMUTATIONS}")
        )
    if corpus_share is not None and corpus_limit is not None:
        detail = f"{corpus_share:.0%} of documents changed, limit {corpus_limit:.0%}"
        found.append(Signal("corpus", "documents changed", corpus_share, None, corpus_share > corpus_limit, detail))
    for key in ("top_score", "gap"):
        a, b = scores(reference, key), scores(live, key)
        if len(a) > 1 and len(b) > 1:
            d, p = ks(a, b)
            found.append(Signal("retrieval", f"{key} KS", d, p, p < alpha, f"Jensen-Shannon distance {js(a, b):.3f}"))
    found += chart("abstention rate", abstained(reference), abstained(live), alpha)
    confidence = [float(r["confidence"]) for r in reference if r.get("confidence") is not None]
    live_confidence = [float(r["confidence"]) for r in live if r.get("confidence") is not None]
    found += chart("confidence", confidence, live_confidence, alpha)
    return found


def diagnosis(signals: Sequence[Signal]) -> str | None:
    kinds = {s.kind for s in signals if s.alarm}
    if "query" in kinds:
        return "questions have drifted from the calibration set: the Risk Contract no longer holds, recalibrate"
    if "corpus" in kinds:
        return "the corpus has changed since calibration: recalibrate"
    if "retrieval" in kinds:
        return "retrieval scores have shifted with no query or corpus alarm: check the index and recalibrate"
    if "quality" in kinds:
        return "quality moved with no query or corpus alarm: this points at the engine, not the data"
    return None


def reasons(signals: Sequence[Signal]) -> list[str]:
    out = [
        f"{s.kind} drift: {s.signal} {s.statistic:.4f}"
        + (f" (p={s.p:.3g})" if s.p is not None else "")
        + f"; {s.detail}"
        for s in signals
        if s.alarm and s.kind != "corpus"
    ]
    verdict = diagnosis(signals)
    return [*out, verdict] if out and verdict else out


def mixed(rows: Sequence[Mapping[str, Any]]) -> list[Mapping[str, Any]]:
    return sorted(rows, key=lambda r: hashlib.sha256(str(r["case_id"]).encode()).hexdigest())


def halves(rows: Sequence[Mapping[str, Any]]) -> tuple[list[Mapping[str, Any]], list[Mapping[str, Any]]]:
    keyed = mixed(rows)
    return keyed[::2], keyed[1::2]


def table(groups: Mapping[str, Sequence[Signal]]) -> str:
    lines = [
        "| Control | Kind | Signal | Statistic | p | Alarm | Detail |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for name, signals in groups.items():
        for s in signals:
            p = f"{s.p:.3g}" if s.p is not None else "—"
            alarm = "yes" if s.alarm else "no"
            lines.append(f"| {name} | {s.kind} | {s.signal} | {s.statistic:.4f} | {p} | {alarm} | {s.detail} |")
    return "\n".join(lines)
