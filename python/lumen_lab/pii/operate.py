import math
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np

from lumen_lab.pii import score
from lumen_lab.pii.score import DocScore, Found, Prepared

PRECISION_FLOOR = 0.80
PRECISION_GAP = 0.03
TRAP_FP_LIMIT = 20.0
NORMAL_RECALL = 0.95
TYPE_GAP = 0.05
MIN_DIFFERENCE = 0.03
DRAWS = 10_000
BOOTSTRAP_SEED = 20261221
GRID = (
    0.0,
    0.05,
    0.1,
    0.15,
    0.2,
    0.25,
    0.3,
    0.35,
    0.4,
    0.45,
    0.5,
    0.55,
    0.6,
    0.65,
    0.7,
    0.75,
    0.8,
    0.85,
    0.9,
    0.95,
    0.99,
)
NOT_IDENTIFIERS = frozenset(
    (
        "organization",
        "organisation",
        "company",
        "company name",
        "insurance company",
        "medication",
        "drug",
        "dose",
        "condition",
        "medical condition",
        "medical process",
        "injury",
        "money",
        "blood type",
        "credit card brand",
        "flight number",
        "occupation",
        "gender",
        "marital status",
        "education level",
        "employment status",
        "language",
        "political view",
        "religious belief",
        "sexuality",
        "race ethnicity",
        "nrp",
        "http cookie",
        "organization medical facility",
    )
)
GENERIC_DATES = frozenset(
    (
        "date",
        "date time",
        "time",
        "sensitive date",
        "document date",
        "transaction date",
        "expiration date",
        "private date",
    )
)


def plain(label: str) -> str:
    return label.lower().replace("_", " ").replace("-", " ")


VARIANTS: dict[str, frozenset[str]] = {
    "all": frozenset(),
    "identifiers": NOT_IDENTIFIERS,
    "identifiers-no-generic-dates": NOT_IDENTIFIERS | GENERIC_DATES,
}


@dataclass(frozen=True)
class Setting:
    variant: str
    threshold: float
    per_label: tuple[tuple[str, float], ...] = ()

    def apply(self, found: Mapping[str, Sequence[Found]]) -> dict[str, list[Found]]:
        dropped = VARIANTS[self.variant]
        own = dict(self.per_label)
        return {
            doc: [s for s in spans if plain(s[3]) not in dropped and s[2] >= own.get(s[3], self.threshold)]
            for doc, spans in found.items()
        }


@dataclass(frozen=True)
class Point:
    setting: Setting
    recall: float
    precision: float

    @property
    def reaches(self) -> bool:
        return self.precision >= PRECISION_FLOOR

    def rank(self) -> tuple[bool, float, float]:
        return (True, self.recall, self.precision) if self.reaches else (False, self.precision, self.recall)


def worst_precision(scores: Sequence[DocScore]) -> float:
    values = []
    for half in ("g", "tab"):
        chosen = [s for s in scores if s.half == half and s.stratum == "en"]
        if not chosen:
            continue
        redacted = sum(s.redacted for s in chosen)
        values.append(sum(s.right for s in chosen) / redacted if redacted else 1.0)
    return min(values) if values else 0.0


def evaluate(docs: Sequence[Prepared], found: Mapping[str, Sequence[Found]], setting: Setting) -> Point:
    scores = score.score_all(docs, setting.apply(found))
    return Point(setting, score.mean(list(score.primary_halves(scores).values())), worst_precision(scores))


def operating_point(docs: Sequence[Prepared], found: Mapping[str, Sequence[Found]]) -> Point:
    labels = sorted({s[3] for spans in found.values() for s in spans})
    scored = sorted({s[2] for spans in found.values() for s in spans})
    grid = GRID if len(scored) > 1 else (0.0,)
    best = max((evaluate(docs, found, Setting(variant, t)) for variant in VARIANTS for t in grid), key=Point.rank)
    for label in labels if len(grid) > 1 else []:
        for threshold in (*grid, 1.01):
            own = dict(best.setting.per_label) | {label: threshold}
            trial = evaluate(docs, found, Setting(best.setting.variant, best.setting.threshold, tuple(own.items())))
            if trial.rank() > best.rank():
                best = trial
    return best


def primary_from(caught: np.ndarray, total: np.ndarray, weights: np.ndarray, groups: Sequence[slice]) -> np.ndarray:
    top = weights @ caught
    bottom = weights @ total
    with np.errstate(invalid="ignore", divide="ignore"):
        rates = np.where(bottom > 0, top / np.maximum(bottom, 1), np.nan)
    return np.mean([np.nanmean(rates[:, g], axis=1) for g in groups], axis=0)


class Pair:
    def __init__(self, ours: Sequence[DocScore], theirs: Sequence[DocScore]) -> None:
        halves = [[i for i, s in enumerate(ours) if s.half == h and s.stratum == "en"] for h in ("g", "tab")]
        kinds = sorted({e.kind for i in halves[0] for e in ours[i].entities})
        columns = [*kinds, "direct"]
        self.parts = []
        for chosen, group in zip(halves, (slice(0, len(kinds)), slice(len(kinds), len(columns))), strict=True):
            if not chosen:
                continue
            a = score.matrices([ours[i] for i in chosen], columns)
            b = score.matrices([theirs[i] for i in chosen], columns)
            self.parts.append((a[0][:, group], b[0][:, group], a[1][:, group]))

    def draws(self, sizes: Sequence[int], count: int, seed: int) -> np.ndarray:
        rng = np.random.default_rng(seed)
        out = np.zeros(count)
        for (a, b, total), size in zip(self.parts, sizes, strict=True):
            for start in range(0, count, 500):
                batch = min(500, count - start)
                weights = rng.multinomial(size, np.full(len(total), 1 / len(total)), size=batch).astype(float)
                group = [slice(0, total.shape[1])]
                out[start : start + batch] += primary_from(a, total, weights, group) - primary_from(
                    b, total, weights, group
                )
        return out / len(self.parts)

    def observed(self) -> float:
        values = []
        for a, b, total in self.parts:
            ones = np.ones((1, len(total)))
            group = [slice(0, total.shape[1])]
            values.append((primary_from(a, total, ones, group) - primary_from(b, total, ones, group))[0])
        return float(np.mean(values))

    def sizes(self) -> list[int]:
        return [len(total) for _, _, total in self.parts]


def interval(pair: Pair, draws: int = DRAWS, seed: int = BOOTSTRAP_SEED) -> dict[str, float]:
    values = pair.draws(pair.sizes(), draws, seed)
    low, high = np.quantile(values, (0.025, 0.975))
    return {
        "difference": pair.observed(),
        "low": float(low),
        "high": float(high),
        "p": float(min(1.0, (np.sum(values <= 0) + 1) / (draws + 1))),
    }


def holm(p_values: Mapping[str, float]) -> dict[str, float]:
    ordered = sorted(p_values, key=lambda k: p_values[k])
    out: dict[str, float] = {}
    running = 0.0
    for i, name in enumerate(ordered):
        running = max(running, min(1.0, (len(ordered) - i) * p_values[name]))
        out[name] = running
    return out


def normal_cdf(value: float) -> float:
    return 0.5 * (1 + math.erf(value / math.sqrt(2)))


def power(pair: Pair, sizes: Sequence[int], effects: Sequence[float] = (0.03, 0.04, 0.05)) -> dict[str, Any]:
    values = pair.draws(sizes, DRAWS, BOOTSTRAP_SEED + 1)
    spread = float(values.std())
    centred = values - values.mean()
    out: dict[str, Any] = {"sizes": list(sizes), "standard_error": spread}
    for effect in effects:
        observed = centred + effect
        above = observed - 1.959964 * spread > 0
        out[f"{effect:.2f}"] = {
            "lower_bound_above_zero": float(above.mean()),
            "and_point_at_least_minimum": float((above & (observed >= MIN_DIFFERENCE)).mean()),
        }
    return out


def floors(ours: Mapping[str, Any], rival: Mapping[str, Any], main: Mapping[str, Any]) -> list[str]:
    failed = []
    for half in ("g", "tab"):
        precision = ours[half]["precision"]
        if precision is None or precision < PRECISION_FLOOR:
            failed.append(f"{half} precision below {PRECISION_FLOOR}")
        theirs = rival[half]["precision"]
        if theirs is not None and (precision is None or precision < theirs - PRECISION_GAP):
            failed.append(f"{half} precision more than {PRECISION_GAP} below the best rival")
    traps = ours["g"]["trap_fp_per_1000"]
    if traps is None or traps > TRAP_FP_LIMIT:
        failed.append(f"more than {TRAP_FP_LIMIT:g} false positives per 1,000 trap sentences")
    for kind in ("email", "iban", "card", "secret"):
        if ours["g"]["normal_floor"].get(kind, 0.0) < NORMAL_RECALL:
            failed.append(f"normal-form {kind} recall below {NORMAL_RECALL}")
    for kind, row in main["g"]["types"].items():
        if ours["g"]["types"][kind]["recall"] < row["recall"] - TYPE_GAP:
            failed.append(f"{kind} recall more than {TYPE_GAP} below Lumen at main")
    return failed
