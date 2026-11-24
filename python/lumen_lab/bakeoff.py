import math
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from statistics import NormalDist
from typing import Any

import numpy as np

from lumen_lab import reference, stats

SALT = "M34"
CAP = 200
RESAMPLES = 2_000
SEED = 7
POWER = 0.8
FIRE_LIMIT = 0.02
TYPED = frozenset(
    {"number_mismatch", "unit_mismatch", "date_mismatch", "version_mismatch", "identifier_mismatch", "entity_mismatch"}
)
COMBINER_L2 = 0.01
COMBINER_STEP = 0.5
COMBINER_ITERATIONS = 2_000
COMBINER_TOLERANCE = 1e-9
FOLDS = 5


def sample(records: Sequence[dict[str, Any]], salt: str = SALT, cap: int = CAP) -> dict[str, Any]:
    grouped = reference.groups(records)
    order = sorted(grouped, key=lambda key: reference.digest(salt + key))
    ids: list[str] = []
    keys: list[str] = []
    for key in order:
        members = [r["id"] for r in grouped[key]]
        if len(ids) + len(members) > cap:
            break
        ids.extend(members)
        keys.append(key)
    return {
        "salt": salt,
        "cap": cap,
        "answers": len(ids),
        "groups": len(keys),
        "group_keys": keys,
        "ids": ids,
        "sha256": reference.digest("\n".join(ids)),
    }


@dataclass(frozen=True)
class Sentence:
    id: str
    index: int
    text: str
    unsupported: bool
    scores: dict[str, float]
    guarded: dict[str, float]
    fired: dict[str, list[str]]
    missing: dict[str, bool]


def raw_score(s: Mapping[str, Any]) -> tuple[float, bool]:
    score = s.get("score")
    if reference.NOT_CHECKABLE & set(s.get("reasons") or []) or not isinstance(score, int | float):
        return 0.0, True
    return float(score), False


def typed_reasons(s: Mapping[str, Any]) -> list[str]:
    if s.get("verdict") != "contradicted":
        return []
    return sorted(TYPED & set(s.get("reasons") or []))


def table(records: Sequence[dict[str, Any]], runs: Mapping[str, Sequence[dict[str, Any]]]) -> list[list[Sentence]]:
    index = {label: {str(rep.get("id")): rep for rep in reports} for label, reports in runs.items()}
    group = reference.group_of(records)
    clusters: dict[str, list[Sentence]] = {}
    for r in records:
        labelled = None
        per: dict[str, list[dict[str, Any]]] = {}
        for label, reports in index.items():
            if r["id"] not in reports:
                raise reference.DataError(f"{label}: no report for {r['id']}")
            rows = reference.sentences(r, reports[r["id"]])
            per[label] = reports[r["id"]]["sentences"]
            labels = [row["unsupported"] for row in rows]
            if labelled is None:
                labelled = labels
            elif labelled != labels:
                raise reference.DataError(f"{label}: sentence split of {r['id']} differs between backends")
        for i, unsupported in enumerate(labelled or []):
            scores, guarded, fired, missing = {}, {}, {}, {}
            for label, sentences in per.items():
                value, absent = raw_score(sentences[i])
                reasons = typed_reasons(sentences[i])
                scores[label] = value
                guarded[label] = 0.0 if reasons else value
                fired[label] = reasons
                missing[label] = absent
            text = next(iter(per.values()))[i]["text"]
            clusters.setdefault(group[r["id"]], []).append(
                Sentence(r["id"], i, text, unsupported, scores, guarded, fired, missing)
            )
    return list(clusters.values())


def auroc(rows: Sequence[Sentence], score: Callable[[Sentence], float]) -> float:
    return stats.auroc([score(s) for s in rows], [not s.unsupported for s in rows])


def aurc(rows: Sequence[Sentence], score: Callable[[Sentence], float]) -> float:
    if not rows:
        return float("nan")
    values = np.asarray([score(s) for s in rows], dtype=float)
    bad = np.asarray([s.unsupported for s in rows], dtype=float)
    order = np.argsort(-values, kind="mergesort")
    values, bad = values[order], bad[order]
    total = 0.0
    released = errors = 0.0
    i = 0
    while i < len(values):
        j = i
        while j + 1 < len(values) and values[j + 1] == values[i]:
            j += 1
        block = j - i + 1
        released += block
        errors += float(bad[i : j + 1].sum())
        total += block * errors / released
        i = j + 1
    return total / len(values)


def plain(label: str) -> Callable[[Sentence], float]:
    return lambda s: s.scores[label]


def guarded(label: str) -> Callable[[Sentence], float]:
    return lambda s: s.guarded[label]


def estimate(clusters: Sequence[Sequence[Sentence]], statistic: Callable[[list[Sentence]], float]) -> dict[str, Any]:
    e = stats.cluster_bootstrap(clusters, statistic, RESAMPLES, SEED)
    return {"value": None if math.isnan(e.mean) else e.mean, "low": e.low, "high": e.high, "clusters": e.n}


def metrics(clusters: Sequence[Sequence[Sentence]], label: str, base: str) -> dict[str, Any]:
    rows = [s for c in clusters for s in c]
    out = {
        "sentences": len(rows),
        "unsupported": sum(s.unsupported for s in rows),
        "missing": sum(s.missing[label] for s in rows),
        "auroc": estimate(clusters, lambda x: auroc(x, plain(label))),
        "aurc": estimate(clusters, lambda x: aurc(x, plain(label))),
        "guarded_auroc": estimate(clusters, lambda x: auroc(x, guarded(label))),
        "guarded_aurc": estimate(clusters, lambda x: aurc(x, guarded(label))),
    }
    if label != base:
        out["auroc_gain"] = estimate(clusters, lambda x: auroc(x, plain(label)) - auroc(x, plain(base)))
        out["aurc_change"] = estimate(clusters, lambda x: aurc(x, plain(label)) - aurc(x, plain(base)))
    return out


def gain_interval(clusters: Sequence[Sequence[Sentence]], label: str, base: str, k: int) -> tuple[float, float]:
    level = 100 * 0.05 / k / 2
    items = [list(c) for c in clusters]
    rng = np.random.default_rng(SEED)
    draws = []
    for picks in rng.integers(0, len(items), size=(RESAMPLES, len(items))):
        rows = [s for i in picks for s in items[i]]
        value = auroc(rows, plain(label)) - auroc(rows, plain(base))
        if not math.isnan(value):
            draws.append(value)
    low, high = np.percentile(draws, [level, 100 - level])
    return float(low), float(high)


def power(clusters: Sequence[Sequence[Sentence]], label: str, k: int = 1, seed: int = SEED) -> dict[str, Any]:
    rows = [s for c in clusters for s in c]
    sigma = float(np.std([s.scores[label] for s in rows]))
    rng = np.random.default_rng(seed)
    noisy = {(s.id, s.index): s.scores[label] + float(rng.normal(0.0, sigma)) for s in rows}

    def diff(sample: list[Sentence]) -> float:
        return auroc(sample, lambda s: noisy[(s.id, s.index)]) - auroc(sample, plain(label))

    e = stats.cluster_bootstrap(clusters, diff, RESAMPLES, SEED)
    sd = (e.high - e.low) / (2 * NormalDist().inv_cdf(0.975))
    z = NormalDist().inv_cdf(1 - 0.05 / k / 2) + NormalDist().inv_cdf(POWER)
    return {
        "backend": label,
        "groups": len(clusters),
        "sentences": len(rows),
        "noise_sd": sigma,
        "paired_sd": sd,
        "mde_auroc": z * sd,
        "k": k,
        "power": POWER,
    }


def fires(clusters: Sequence[Sequence[Sentence]], label: str) -> dict[str, Any]:
    supported = [s for c in clusters for s in c if not s.unsupported and not s.missing[label]]
    fired = [s for s in supported if s.fired[label]]
    low, high = stats.wilson(len(fired), len(supported))
    kinds: dict[str, int] = {}
    for s in fired:
        for r in s.fired[label]:
            kinds[r] = kinds.get(r, 0) + 1
    unsupported_fired = sum(bool(s.fired[label]) for c in clusters for s in c if s.unsupported)
    return {
        "backend": label,
        "human_supported": len(supported),
        "false_fires": len(fired),
        "share": len(fired) / len(supported) if supported else float("nan"),
        "low": low,
        "high": high,
        "within_limit": (len(fired) / len(supported) if supported else 0.0) <= FIRE_LIMIT,
        "by_reason": kinds,
        "fired_on_unsupported": unsupported_fired,
    }


def fired_rows(clusters: Sequence[Sequence[Sentence]], label: str) -> list[dict[str, Any]]:
    return [
        {"id": s.id, "index": s.index, "text": s.text, "reasons": s.fired[label], "ragtruth_unsupported": s.unsupported}
        for c in clusters
        for s in c
        if s.fired[label]
    ]


def sigmoid(x: np.ndarray) -> np.ndarray:
    out: np.ndarray = 1.0 / (1.0 + np.exp(-x))
    return out


def fit(features: np.ndarray, labels: np.ndarray, signs: np.ndarray) -> tuple[float, np.ndarray, int]:
    bias = 0.0
    weights = np.zeros(features.shape[1])
    previous = math.inf
    n = len(labels)
    iterations = 0
    while iterations < COMBINER_ITERATIONS:
        iterations += 1
        p = sigmoid(bias + features @ (signs * weights))
        p = np.clip(p, 1e-12, 1 - 1e-12)
        loss = float(-np.mean(labels * np.log(p) + (1 - labels) * np.log(1 - p)) + COMBINER_L2 * np.sum(weights**2))
        residual = p - labels
        bias -= COMBINER_STEP * float(np.mean(residual))
        grad = signs * (features.T @ residual) / n + 2 * COMBINER_L2 * weights
        weights = np.maximum(0.0, weights - COMBINER_STEP * grad)
        if abs(previous - loss) < COMBINER_TOLERANCE:
            break
        previous = loss
    return bias, weights, iterations


@dataclass(frozen=True)
class Feature:
    name: str
    sign: float
    value: Callable[[Sentence], float]


def combiner(clusters: Sequence[Sequence[Sentence]], features: Sequence[Feature], label: str) -> dict[str, Any]:
    signs = np.asarray([f.sign for f in features])
    folds = [min(FOLDS - 1, i * FOLDS // len(clusters)) for i in range(len(clusters))]
    predicted: dict[tuple[str, int], float] = {}
    per_fold = []
    for fold in range(FOLDS):
        train = [s for c, f in zip(clusters, folds, strict=True) if f != fold for s in c if not s.fired[label]]
        test = [s for c, f in zip(clusters, folds, strict=True) if f == fold for s in c]
        x = np.asarray([[f.value(s) for f in features] for s in train], dtype=float)
        y = np.asarray([0.0 if s.unsupported else 1.0 for s in train])
        bias, weights, iterations = fit(x, y, signs)
        for s in test:
            if s.fired[label]:
                predicted[(s.id, s.index)] = 0.0
            else:
                z = bias + sum(sg * w * f.value(s) for sg, w, f in zip(signs, weights, features, strict=True))
                predicted[(s.id, s.index)] = float(sigmoid(np.asarray(z)))
        per_fold.append(
            {
                "fold": fold,
                "train": len(train),
                "test": len(test),
                "fired_left_out": sum(
                    bool(s.fired[label]) for c, f in zip(clusters, folds, strict=True) if f != fold for s in c
                ),
                "iterations": iterations,
            }
        )
    rows = [s for c in clusters for s in c if not s.fired[label]]
    x = np.asarray([[f.value(s) for f in features] for s in rows], dtype=float)
    y = np.asarray([0.0 if s.unsupported else 1.0 for s in rows])
    bias, weights, iterations = fit(x, y, signs)

    def combined(s: Sentence) -> float:
        return predicted[(s.id, s.index)]

    return {
        "backend": label,
        "features": [f.name for f in features],
        "bias": bias,
        "weights": dict(zip([f.name for f in features], weights.tolist(), strict=True)),
        "iterations": iterations,
        "folds": per_fold,
        "out_of_fold_auroc": estimate(clusters, lambda xs: auroc(xs, combined)),
        "out_of_fold_aurc": estimate(clusters, lambda xs: aurc(xs, combined)),
        "backend_auroc": estimate(clusters, lambda xs: auroc(xs, guarded(label))),
        "backend_aurc": estimate(clusters, lambda xs: aurc(xs, guarded(label))),
        "auroc_gain": estimate(clusters, lambda xs: auroc(xs, combined) - auroc(xs, guarded(label))),
    }
