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
LABEL_TARGETS = (0.8, 0.9)
MAX_PASSES = 3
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


class Search:
    def __init__(self, docs: Sequence[Prepared], found: Mapping[str, Sequence[Found]]) -> None:
        self.docs = [p for p in docs if p.doc.stratum == "en"]
        self.spans: list[dict[str, list[tuple[float, int]]]] = []
        self.holders: dict[str, list[int]] = {}
        for i, prepared in enumerate(self.docs):
            own: dict[str, list[tuple[float, int]]] = {}
            for start, end, value, label in found.get(prepared.doc.id, ()):
                own.setdefault(label, []).append((value, score.mask([(start, end)]) & prepared.alnum))
            self.spans.append(own)
            for label in own:
                self.holders.setdefault(label, []).append(i)
        self.groups: list[tuple[str, str]] = []
        index: dict[tuple[str, str], int] = {}
        self.entities: list[list[tuple[int, int]]] = []
        for prepared in self.docs:
            rows = []
            for entity, masks in prepared.entities:
                half = prepared.doc.half
                if half == "tab" and not entity.direct:
                    continue
                key = (half, "direct" if half == "tab" else entity.kind)
                if key not in index:
                    index[key] = len(self.groups)
                    self.groups.append(key)
                whole = 0
                for m in masks:
                    whole |= m
                if all(masks):
                    rows.append((index[key], whole))
                else:
                    rows.append((index[key], -1))
            self.entities.append(rows)
        self.total = [0] * len(self.groups)
        for rows in self.entities:
            for group, _ in rows:
                self.total[group] += 1
        self.reset({})

    def contribution(self, i: int, pred: int) -> tuple[int, int, list[int]]:
        hits = [group for group, whole in self.entities[i] if whole >= 0 and whole & ~pred == 0]
        return (pred & self.docs[i].allowed).bit_count(), pred.bit_count(), hits

    def reset(self, thresholds: Mapping[str, float]) -> None:
        self.masks: list[dict[str, int]] = []
        self.parts: list[tuple[int, int, list[int]]] = []
        self.caught = [0] * len(self.groups)
        self.right = {"g": 0, "tab": 0}
        self.redacted = {"g": 0, "tab": 0}
        for i, own in enumerate(self.spans):
            masks = {label: self.chosen(spans, thresholds.get(label, math.inf)) for label, spans in own.items()}
            self.masks.append(masks)
            part = self.contribution(i, self.union(masks))
            self.parts.append(part)
            self.add(i, part, 1)

    @staticmethod
    def chosen(spans: Sequence[tuple[float, int]], threshold: float) -> int:
        out = 0
        for value, bits in spans:
            if value >= threshold:
                out |= bits
        return out

    @staticmethod
    def union(masks: Mapping[str, int]) -> int:
        out = 0
        for bits in masks.values():
            out |= bits
        return out

    def add(self, i: int, part: tuple[int, int, list[int]], sign: int) -> None:
        half = self.docs[i].doc.half
        right, redacted, hits = part
        self.right[half] += sign * right
        self.redacted[half] += sign * redacted
        for group in hits:
            self.caught[group] += sign

    def move(self, label: str, threshold: float) -> list[tuple[int, int, tuple[int, int, list[int]]]]:
        undo = []
        for i in self.holders.get(label, ()):
            bits = self.chosen(self.spans[i][label], threshold)
            if bits == self.masks[i][label]:
                continue
            undo.append((i, self.masks[i][label], self.parts[i]))
            self.masks[i][label] = bits
            self.replace(i, self.contribution(i, self.union(self.masks[i])))
        return undo

    def replace(self, i: int, part: tuple[int, int, list[int]]) -> None:
        self.add(i, self.parts[i], -1)
        self.parts[i] = part
        self.add(i, part, 1)

    def restore(self, label: str, undo: list[tuple[int, int, tuple[int, int, list[int]]]]) -> None:
        for i, bits, part in undo:
            self.masks[i][label] = bits
            self.replace(i, part)

    def point(self, setting: Setting) -> Point:
        halves = []
        precisions = []
        for half in ("g", "tab"):
            groups = [n for n, (h, _) in enumerate(self.groups) if h == half]
            if groups:
                halves.append(
                    score.mean(
                        [self.caught[n] / self.total[n] for n in sorted(groups, key=lambda n: self.groups[n][1])]
                    )
                )
            if any(p.doc.half == half for p in self.docs):
                redacted = self.redacted[half]
                precisions.append(self.right[half] / redacted if redacted else 1.0)
        return Point(setting, score.mean(halves), min(precisions) if precisions else 0.0)


def thresholds_of(labels: Sequence[str], setting: Setting) -> dict[str, float]:
    dropped = VARIANTS[setting.variant]
    own = dict(setting.per_label)
    return {label: own.get(label, setting.threshold) for label in labels if plain(label) not in dropped}


def label_precision(search: Search, label: str, threshold: float) -> float:
    right = redacted = 0
    for i in search.holders[label]:
        bits = search.chosen(search.spans[i][label], threshold)
        right += (bits & search.docs[i].allowed).bit_count()
        redacted += bits.bit_count()
    return right / redacted if redacted else 0.0


def label_start(search: Search, labels: Sequence[str], variant: str, target: float, grid: Sequence[float]) -> Setting:
    own = tuple(
        (label, next((t for t in grid if label_precision(search, label, t) >= target), 1.01))
        for label in labels
        if label in search.holders
    )
    return Setting(variant, 0.0, own)


def measured(search: Search, labels: Sequence[str], setting: Setting) -> Point:
    search.reset(thresholds_of(labels, setting))
    return search.point(setting)


def climb(search: Search, labels: Sequence[str], start: Point, grid: Sequence[float]) -> Point:
    best = measured(search, labels, start.setting)
    movable = [
        label for label in labels if label in search.holders and plain(label) not in VARIANTS[best.setting.variant]
    ]
    for _ in range(MAX_PASSES):
        before = best
        for label in movable:
            for threshold in (*grid, 1.01):
                own = dict(best.setting.per_label) | {label: threshold}
                undo = search.move(label, threshold)
                trial = search.point(Setting(best.setting.variant, best.setting.threshold, tuple(own.items())))
                if trial.rank() > best.rank():
                    best = trial
                else:
                    search.restore(label, undo)
        if best is before:
            break
    return best


def operating_point(docs: Sequence[Prepared], found: Mapping[str, Sequence[Found]]) -> Point:
    labels = sorted({s[3] for spans in found.values() for s in spans})
    scored = sorted({s[2] for spans in found.values() for s in spans})
    grid = GRID if len(scored) > 1 else (0.0,)
    search = Search(docs, found)
    plainly = [measured(search, labels, Setting(v, t)) for v in VARIANTS for t in grid]
    best = max(plainly, key=Point.rank)
    if len(grid) == 1:
        return best
    mixed = [
        measured(search, labels, label_start(search, labels, v, target, grid))
        for v in VARIANTS
        for target in LABEL_TARGETS
    ]
    return max((climb(search, labels, start, grid) for start in (best, max(mixed, key=Point.rank))), key=Point.rank)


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
