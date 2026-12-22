from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

import numpy as np

from lumen_lab.display import measures
from lumen_lab.display.methods import METHODS, RIVALS, Array
from lumen_lab.display.promotion import shown
from lumen_lab.display.sets import SEED

SIZES = (20, 50, 100, 200)
JUDGED = 50
DRAWS = 200
LEAST_DRAWS = 100
LEAST_EVALUATED = 20
SUBSETS_OF_A = 11
SUBSET_RESAMPLES = 10_000
GROUP_RESAMPLES = 2000
DRAWS_PER_RESAMPLE = 20
INTERVAL_CLAIMS = 500
LARGEST_LOSS = 0.02
LEVEL = 0.05
RIVAL_LEVEL = LEVEL / len(RIVALS)
FEATURE = "platt"
COMPARED = ("raw", FEATURE, *RIVALS)
SIMULATIONS = 2000
SIMULATED_LOOKS = (50, 100, 200, 400)
CLAIMS_PER_ANSWER = (1, 3, 5)
AVERAGED = ("brier", "gain", "log_loss", "ece", "debiased_error")


class Scored:
    def __init__(self, name: str, scores: Any, labels: Any, preds: Any, groups: Any, cut: float) -> None:
        score = np.asarray(scores, dtype=float)
        agrees = (score >= cut) == (np.asarray(preds) == 1)
        self.name = name
        self.cut = cut
        self.overruled = int((~agrees).sum())
        self.scores = score[agrees]
        self.labels = np.asarray(labels, dtype=float)[agrees]
        names, self.group = np.unique(np.asarray(groups)[agrees], return_inverse=True)
        self.names = np.array([str(n) for n in names])
        order = np.argsort(self.group, kind="stable")
        self.rows = np.split(order, np.cumsum(np.bincount(self.group, minlength=len(names)))[:-1])

    def about(self) -> dict[str, Any]:
        return {
            "claims": len(self.scores),
            "supported": int(self.labels.sum()),
            "groups": len(self.names),
            "cut": self.cut,
            "overruled_removed": self.overruled,
        }


@dataclass(frozen=True)
class Draw:
    train: Array
    evaluated: Array


class Drawer:
    def __init__(self, data: Scored, copies: Array | None = None) -> None:
        self.data = data
        self.copies = np.ones(len(data.names), dtype=int) if copies is None else copies
        self.present = np.flatnonzero(self.copies)
        self.sizes = np.array([len(r) for r in data.rows]) * self.copies
        self.all = np.repeat(np.arange(len(data.scores)), self.copies[data.group])
        self.all_groups = data.group[self.all]

    def draw(self, rng: np.random.Generator, n: int) -> Draw | None:
        order = rng.permutation(self.present)
        used = int(np.searchsorted(np.cumsum(self.sizes[order]), n)) + 1
        if used >= len(order):
            return None
        taken = order[:used]
        train = np.concatenate([np.tile(self.data.rows[g], self.copies[g]) for g in taken])[:n]
        inside = np.zeros(len(self.copies), dtype=bool)
        inside[taken] = True
        evaluated = self.all[~inside[self.all_groups]]
        return Draw(train, evaluated) if len(evaluated) >= LEAST_EVALUATED else None


def interval(values: Array, level: float) -> list[float]:
    return [float(v) for v in np.quantile(values, [level / 2, 1 - level / 2])]


def debiased_interval(p: Array, y: Array, group: Array, rng: np.random.Generator) -> list[float]:
    _, code = np.unique(group, return_inverse=True)
    order = np.argsort(p, kind="stable")
    p, y, code = p[order], y[order], code[order]
    count = int(code.max()) + 1
    values = []
    for _ in range(GROUP_RESAMPLES):
        times = np.bincount(rng.integers(0, count, count), minlength=count)[code]
        values.append(measures.debiased_error(np.repeat(p, times), np.repeat(y, times)))
    return interval(np.array(values), LEVEL)


def summarise(per_draw: list[dict[str, Any]]) -> dict[str, Any]:
    out: dict[str, Any] = {key: float(np.mean([d[key] for d in per_draw])) for key in AVERAGED}
    fits = [d["slope_intercept"] for d in per_draw if d["slope_intercept"] is not None]
    out["slope"], out["intercept"] = (float(v) for v in np.mean(fits, axis=0)) if fits else (None, None)
    table = np.sum([d["reliability"] for d in per_draw], axis=0)
    out["reliability"] = [
        {"claims": int(n), "mean_predicted": float(p / n), "share_supported": float(y / n)} if n else {"claims": 0}
        for n, p, y in table
    ]
    out["risk_coverage"] = [float(v) for v in np.mean([d["risk_coverage"] for d in per_draw], axis=0)]
    return out


def one_size(data: Scored, n: int) -> dict[str, Any]:
    rng = np.random.default_rng(SEED)
    drawer = Drawer(data)
    draws = [d for d in (drawer.draw(rng, n) for _ in range(DRAWS)) if d is not None]
    result: dict[str, Any] = {"draws": len(draws), "reported": len(draws) >= LEAST_DRAWS}
    if not result["reported"]:
        return result
    collected: dict[str, list[dict[str, Any]]] = {name: [] for name in METHODS}
    intervals: dict[str, list[float]] = {}
    gains_shown = []
    for index, draw in enumerate(draws):
        x, y = data.scores[draw.train], data.labels[draw.train]
        t, truth = data.scores[draw.evaluated], data.labels[draw.evaluated]
        raw = measures.brier(t, truth)
        for name, build in METHODS.items():
            p = build(x, y)(t)
            brier = measures.brier(p, truth)
            collected[name].append(
                {
                    "brier": brier,
                    "gain": raw - brier,
                    "log_loss": measures.log_loss(p, truth),
                    "ece": measures.calibration_error(p, truth),
                    "debiased_error": measures.debiased_error(p, truth),
                    "slope_intercept": measures.slope_intercept(p, truth),
                    "reliability": measures.reliability(p, truth),
                    "risk_coverage": measures.risk_coverage(p, truth),
                }
            )
            if index == 0 and len(t) >= INTERVAL_CLAIMS:
                intervals[name] = debiased_interval(p, truth, data.group[draw.evaluated], np.random.default_rng(SEED))
        if shown(x, y, data.names[data.group[draw.train]]):
            gains_shown.append(collected[FEATURE][-1]["gain"])
    result["methods"] = {name: summarise(rows) for name, rows in collected.items()}
    for name, found in intervals.items():
        result["methods"][name]["debiased_error_first_draw"] = {
            "value": collected[name][0]["debiased_error"],
            "interval": found,
        }
    result["promotion"] = {
        "shown": len(gains_shown) / len(draws),
        "mean_gain_when_shown": float(np.mean(gains_shown)) if gains_shown else None,
        "lowest_gain_when_shown": min(gains_shown) if gains_shown else None,
    }
    return result


def evaluate(data: Scored) -> dict[str, Any]:
    return data.about() | {"sizes": {str(n): one_size(data, n) for n in SIZES}}


def judged_brier(result: dict[str, Any]) -> dict[str, float] | None:
    at = result["sizes"][str(JUDGED)]
    return {name: at["methods"][name]["brier"] for name in COMPARED} if at["reported"] else None


def subset_resamples(count: int) -> Array:
    return np.random.default_rng(SEED).integers(0, count, (SUBSET_RESAMPLES, count))


def group_resamples(data: Scored, resamples: int = GROUP_RESAMPLES) -> Array:
    rng = np.random.default_rng(SEED)
    count = len(data.names)
    out = np.full((resamples, len(COMPARED)), np.nan)
    for r in range(resamples):
        drawer = Drawer(data, np.bincount(rng.integers(0, count, count), minlength=count))
        rows = []
        for _ in range(DRAWS_PER_RESAMPLE):
            draw = drawer.draw(rng, JUDGED)
            if draw is None:
                continue
            x, y = data.scores[draw.train], data.labels[draw.train]
            t, truth = data.scores[draw.evaluated], data.labels[draw.evaluated]
            rows.append([measures.brier(METHODS[name](x, y)(t), truth) for name in COMPARED])
        if rows:
            out[r] = np.mean(rows, axis=0)
    return out


def judge(names: list[str], briers: Array, resampled: Array) -> dict[str, Any]:
    raw, feature = COMPARED.index("raw"), COMPARED.index(FEATURE)
    gains = briers[:, raw] - briers[:, feature]
    found = interval(resampled[:, raw] - resampled[:, feature], LEVEL)
    rivals = {}
    for rival in RIVALS:
        at = COMPARED.index(rival)
        rivals[rival] = {
            "difference": float((briers[:, at] - briers[:, feature]).mean()),
            "interval": interval(resampled[:, at] - resampled[:, feature], RIVAL_LEVEL),
        }
    return {
        "mean_gain": float(gains.mean()),
        "interval": found,
        "gains": {name: float(g) for name, g in zip(names, gains, strict=True)},
        "resamples": len(resampled),
        "mean_gain_passes": found[0] > 0,
        "no_large_loss_passes": bool(gains.min() >= -LARGEST_LOSS),
        "rivals": rivals,
    }


def judge_seen(results: dict[str, dict[str, Any]]) -> dict[str, Any]:
    if len(results) != SUBSETS_OF_A:
        raise ValueError(f"set A has {len(results)} subsets, the preregistration names {SUBSETS_OF_A}")
    found = {name: judged_brier(result) for name, result in results.items()}
    missing = [name for name, brier in found.items() if brier is None]
    if missing:
        return {"passes": False, "too_few_draws": missing}
    briers = np.array([[b[m] for m in COMPARED] for b in found.values() if b is not None])
    out = judge(list(found), briers, briers[subset_resamples(len(briers))].mean(axis=1))
    out["passes"] = out["mean_gain_passes"] and out["no_large_loss_passes"]
    return out


def judge_unseen(
    counting: dict[str, Scored],
    results: dict[str, dict[str, Any]],
    resample: Callable[[Scored], Array] = group_resamples,
) -> dict[str, Any]:
    if len(counting) < 2:
        return {"judged": False, "passes": False, "counting": sorted(counting)}
    briers = np.array([list((judged_brier(results[name]) or {}).values()) for name in counting])
    resampled = np.mean([resample(data) for data in counting.values()], axis=0)
    whole = ~np.isnan(resampled).any(axis=1)
    out = judge(list(counting), briers, resampled[whole])
    out["judged"] = True
    out["passes"] = out["mean_gain_passes"] and out["no_large_loss_passes"]
    return out


def rival_verdicts(seen: dict[str, Any], unseen: dict[str, Any]) -> dict[str, str]:
    out = {}
    for rival in RIVALS:
        ends = [side["rivals"][rival]["interval"] for side in (seen, unseen)]
        if all(low > 0 for low, _ in ends):
            out[rival] = "Platt is better"
        elif all(high < 0 for _, high in ends):
            out[rival] = "the rival is better"
        else:
            out[rival] = "no difference shown"
    return out


def overall(results: dict[str, dict[str, Any]]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for n in map(str, SIZES):
        reported = [r["sizes"][n] for r in results.values() if r["sizes"][n]["reported"]]
        out[n] = {"sets": len(reported)}
        if not reported:
            continue
        for key in AVERAGED:
            out[n][key] = {m: float(np.mean([r["methods"][m][key] for r in reported])) for m in METHODS}
        lowest = [r["promotion"]["lowest_gain_when_shown"] for r in reported]
        shown_gains = [g for g in lowest if g is not None]
        out[n]["shown"] = float(np.mean([r["promotion"]["shown"] for r in reported]))
        out[n]["lowest_gain_when_shown"] = min(shown_gains) if shown_gains else None
    return out


def false_promotion(pools: list[Array], simulations: int = SIMULATIONS) -> dict[str, float]:
    out = {}
    most = max(SIMULATED_LOOKS)
    for size in CLAIMS_PER_ANSWER:
        rng = np.random.default_rng(SEED)
        ever = 0
        for r in range(simulations):
            scores = rng.choice(pools[r % len(pools)], most)
            labels = (rng.random(most) < scores).astype(float)
            answers = np.array([f"{r}:{i // size}" for i in range(most)])
            ever += any(shown(scores[:n], labels[:n], answers[:n]) for n in SIMULATED_LOOKS)
        out[str(size)] = ever / simulations
    return out
