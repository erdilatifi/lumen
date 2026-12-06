import math
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from statistics import NormalDist
from typing import Any

import numpy as np

ALPHA = 0.05
POWER = 0.8
FDR = 0.10
CHUNK = 2_000


@dataclass(frozen=True)
class Estimate:
    mean: float
    low: float
    high: float
    n: int
    dropped: int = 0

    def __str__(self) -> str:
        return f"{self.mean:.3f} [{self.low:.3f}, {self.high:.3f}] n={self.n}"


@dataclass(frozen=True)
class Comparison:
    delta: Estimate
    p_not_worse: float
    p_value: float
    mde: float

    def __str__(self) -> str:
        d = self.delta
        return f"{d.mean:+.3f} [{d.low:+.3f}, {d.high:+.3f}] p={self.p_value:.3f} MDE {self.mde:.3f} n={d.n}"


@dataclass(frozen=True)
class SweepRow:
    name: str
    comparison: Comparison
    distinguishable: bool

    @property
    def verdict(self) -> str:
        if not self.distinguishable:
            return "not distinguishable"
        return "higher" if self.comparison.delta.mean > 0 else "lower"


@dataclass(frozen=True)
class Scores:
    brier: float
    log_loss: float
    ece: float
    reliability: float
    resolution: float
    uncertainty: float
    n: int

    def __str__(self) -> str:
        return (
            f"Brier {self.brier:.4f} (reliability {self.reliability:.4f}, resolution {self.resolution:.4f}, "
            f"uncertainty {self.uncertainty:.4f}), log loss {self.log_loss:.4f}, ECE {self.ece:.4f}, n={self.n}"
        )


def bootstrap(values: Sequence[float], resamples: int = 10_000, seed: int = 7) -> Estimate:
    x = np.asarray(values, dtype=float)
    if x.size == 0:
        return Estimate(float("nan"), float("nan"), float("nan"), 0)
    rng = np.random.default_rng(seed)
    means = x[rng.integers(0, x.size, size=(resamples, x.size))].mean(axis=1)
    low, high = np.percentile(means, [2.5, 97.5])
    return Estimate(float(x.mean()), float(low), float(high), int(x.size))


def permutation(diff: np.ndarray, resamples: int = 10_000, seed: int = 7) -> float:
    if diff.size == 0:
        return float("nan")
    rng = np.random.default_rng(seed)
    observed = abs(diff.mean()) - 1e-12
    extreme = 0
    for start in range(0, resamples, CHUNK):
        rows = min(CHUNK, resamples - start)
        signs = rng.choice((-1.0, 1.0), size=(rows, diff.size))
        extreme += int((np.abs((signs * diff).mean(axis=1)) >= observed).sum())
    return (extreme + 1) / (resamples + 1)


def z(alpha: float, power: float) -> float:
    normal = NormalDist()
    return normal.inv_cdf(1 - alpha / 2) + normal.inv_cdf(power)


def mde(diff: Sequence[float], alpha: float = ALPHA, power: float = POWER) -> float:
    d = np.asarray(diff, dtype=float)
    if d.size < 2:
        return float("nan")
    return z(alpha, power) * float(d.std(ddof=1)) / math.sqrt(d.size)


def needed(sigma: float, delta: float, alpha: float = ALPHA, power: float = POWER) -> int:
    return math.ceil((z(alpha, power) * sigma / delta) ** 2)


def detectable(sigma: float, n: int, alpha: float = ALPHA, power: float = POWER) -> float:
    return z(alpha, power) * sigma / math.sqrt(n) if n else float("inf")


def paired(candidate: Sequence[float], baseline: Sequence[float], resamples: int = 10_000, seed: int = 7) -> Comparison:
    a, b = np.asarray(candidate, dtype=float), np.asarray(baseline, dtype=float)
    if a.shape != b.shape:
        raise ValueError("paired comparison needs the same cases in the same order")
    diff = a - b
    if diff.size == 0:
        nan = float("nan")
        return Comparison(Estimate(nan, nan, nan, 0), nan, nan, nan)
    rng = np.random.default_rng(seed)
    means = diff[rng.integers(0, diff.size, size=(resamples, diff.size))].mean(axis=1)
    low, high = np.percentile(means, [2.5, 97.5])
    delta = Estimate(float(diff.mean()), float(low), float(high), int(diff.size))
    return Comparison(delta, float((means >= 0).mean()), permutation(diff, resamples, seed), mde(diff))


def sign_test(only_a: int, only_b: int) -> float:
    n = only_a + only_b
    if n == 0:
        return 1.0
    k = min(only_a, only_b)
    tail = sum(math.comb(n, i) for i in range(k + 1)) / 2**n
    return float(min(1.0, 2 * tail))


def wilson(k: int, n: int, alpha: float = ALPHA) -> tuple[float, float]:
    if n == 0:
        return 0.0, 1.0
    z = NormalDist().inv_cdf(1 - alpha / 2)
    p = k / n
    centre = (p + z * z / (2 * n)) / (1 + z * z / n)
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / (1 + z * z / n)
    return (0.0 if k == 0 else centre - half), (1.0 if k == n else centre + half)


def benjamini_hochberg(p_values: Sequence[float], q: float = FDR) -> list[bool]:
    tested = [i for i, p in enumerate(p_values) if not math.isnan(p)]
    m = len(tested)
    order = sorted(tested, key=lambda i: p_values[i])
    passed = [rank for rank, i in enumerate(order, 1) if p_values[i] <= rank / m * q]
    cut = max(passed, default=0)
    keep = set(order[:cut])
    return [i in keep for i in range(len(p_values))]


def sweep(baseline: Sequence[float], candidates: Mapping[str, Sequence[float]], q: float = FDR) -> list[SweepRow]:
    comparisons = {name: paired(values, baseline) for name, values in candidates.items()}
    flags = benjamini_hochberg([c.p_value for c in comparisons.values()], q)
    return [SweepRow(name, c, flag) for (name, c), flag in zip(comparisons.items(), flags, strict=True)]


def ppi_mean(
    predicted: Sequence[float], labelled_predicted: Sequence[float], labelled_truth: Sequence[float]
) -> tuple[Estimate, float]:
    f = np.asarray(predicted, dtype=float)
    fl, y = np.asarray(labelled_predicted, dtype=float), np.asarray(labelled_truth, dtype=float)
    if f.size < 2 or y.size < 2:
        nan = float("nan")
        return Estimate(nan, nan, nan, int(y.size)), nan
    rectifier = float((y - fl).mean())
    theta = float(f.mean()) + rectifier
    half = NormalDist().inv_cdf(1 - ALPHA / 2) * math.sqrt(f.var(ddof=1) / f.size + (y - fl).var(ddof=1) / y.size)
    return Estimate(theta, theta - half, theta + half, int(y.size)), rectifier


def scores(p: Sequence[float], y: Sequence[bool], bins: int = 10) -> Scores:
    prob = np.clip(np.asarray(p, dtype=float), 0.0, 1.0)
    truth = np.asarray(y, dtype=float)
    n = prob.size
    if n == 0:
        nan = float("nan")
        return Scores(nan, nan, nan, nan, nan, nan, 0)
    clipped = np.clip(prob, 1e-12, 1 - 1e-12)
    base = truth.mean()
    bucket = np.minimum((prob * bins).astype(int), bins - 1)
    ece = reliability = resolution = 0.0
    for k in range(bins):
        inside = bucket == k
        share = inside.sum() / n
        if not share:
            continue
        confidence, observed = prob[inside].mean(), truth[inside].mean()
        ece += share * abs(confidence - observed)
        reliability += share * (confidence - observed) ** 2
        resolution += share * (observed - base) ** 2
    return Scores(
        float(((prob - truth) ** 2).mean()),
        float(-(truth * np.log(clipped) + (1 - truth) * np.log(1 - clipped)).mean()),
        float(ece),
        float(reliability),
        float(resolution),
        float(base * (1 - base)),
        int(n),
    )


def auroc(scores: Sequence[float], positive: Sequence[bool]) -> float:
    s = np.asarray(scores, dtype=float)
    y = np.asarray(positive, dtype=bool)
    n_pos, n_neg = int(y.sum()), int((~y).sum())
    if n_pos == 0 or n_neg == 0:
        return float("nan")
    order = np.argsort(s, kind="mergesort")
    ranks = np.empty(s.size, dtype=float)
    sorted_s = s[order]
    i = 0
    while i < s.size:
        j = i
        while j + 1 < s.size and sorted_s[j + 1] == sorted_s[i]:
            j += 1
        ranks[order[i : j + 1]] = (i + j) / 2 + 1
        i = j + 1
    return float((ranks[y].sum() - n_pos * (n_pos + 1) / 2) / (n_pos * n_neg))


def binomial_cdf(k: int, n: int, p: float) -> float:
    if p <= 0:
        return 1.0
    if p >= 1:
        return 1.0 if k >= n else 0.0
    log_p, log_q = math.log(p), math.log1p(-p)
    log_n = math.lgamma(n + 1)
    terms = [log_n - math.lgamma(i + 1) - math.lgamma(n - i + 1) + i * log_p + (n - i) * log_q for i in range(k + 1)]
    top = max(terms)
    return min(1.0, math.exp(top) * sum(math.exp(t - top) for t in terms))


def clopper_pearson_upper(k: int, n: int, delta: float) -> float:
    if n == 0 or k >= n:
        return 1.0
    low, high = k / n, 1.0
    for _ in range(100):
        mid = (low + high) / 2
        if binomial_cdf(k, n, mid) > delta:
            low = mid
        else:
            high = mid
    return high


def clopper_pearson(k: int, n: int, alpha: float = ALPHA) -> tuple[float, float]:
    if n == 0:
        return 0.0, 1.0
    return 1.0 - clopper_pearson_upper(n - k, n, alpha / 2), clopper_pearson_upper(k, n, alpha / 2)


def cluster_bootstrap(
    clusters: Sequence[Sequence[Any]],
    statistic: Callable[[list[Any]], float],
    resamples: int = 2_000,
    seed: int = 7,
) -> Estimate:
    items = [list(c) for c in clusters]
    point = statistic([x for c in items for x in c])
    if not items:
        return Estimate(float("nan"), float("nan"), float("nan"), 0)
    rng = np.random.default_rng(seed)
    draws = []
    for picks in rng.integers(0, len(items), size=(resamples, len(items))):
        value = statistic([x for i in picks for x in items[i]])
        if not math.isnan(value):
            draws.append(value)
    if not draws:
        return Estimate(point, float("nan"), float("nan"), len(items), resamples)
    low, high = np.percentile(draws, [2.5, 97.5])
    return Estimate(point, float(low), float(high), len(items), resamples - len(draws))
