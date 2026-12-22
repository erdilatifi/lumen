import math
from collections.abc import Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np
import numpy.typing as npt

from lumen_lab.stats import wilson

SEED = 20261222
DRAWS = 10_000
ALPHA = 0.025
CHUNK = 500
TINY = 1e-12
WIDTH = 8

Array = npt.NDArray[np.float64]


@dataclass(frozen=True)
class Item:
    judged: bool
    label: bool | None = None


@dataclass(frozen=True)
class Row:
    collection: str
    drafted: int
    kept: tuple[Item, ...]
    repaired: tuple[Item, ...]


def sufficient(items: Sequence[tuple[float, float | None]]) -> Array:
    out = np.zeros(WIDTH)
    for judged, label in items:
        if label is None:
            out[5:] += (1.0, judged, judged * judged)
        else:
            out[:5] += (1.0, label, judged, label * judged, judged * judged)
    return out


def powered(totals: Array, judge_only: bool = False) -> tuple[Array, Array]:
    n, sy, sf, syf, sff, unlabelled, total_f, total_ff = np.moveaxis(totals, -1, 0)
    with np.errstate(divide="ignore", invalid="ignore"):
        if judge_only:
            return total_f / unlabelled, np.zeros_like(total_f)
        mean_y, mean_f = sy / n, sf / n
        covariance = syf / n - mean_y * mean_f
        pooled = n + unlabelled
        pooled_mean = (sf + total_f) / pooled
        spread = (sff + total_ff - pooled * pooled_mean**2) / (pooled - 1)
        weight = np.where(
            (unlabelled > 0) & (spread > TINY),
            np.clip(covariance / ((1 + n / unlabelled) * spread), 0.0, 1.0),
            0.0,
        )
        rest = np.where(unlabelled > 0, total_f / unlabelled, 0.0)
        return weight * rest + mean_y - weight * mean_f, weight


def resample(matrix: Array, collections: Sequence[str], draws: int = DRAWS, seed: int = SEED) -> Array:
    rng = np.random.default_rng(seed)
    out = np.zeros((draws, matrix.shape[1]))
    for name in sorted(set(collections)):
        rows = matrix[[i for i, c in enumerate(collections) if c == name]]
        size = len(rows)
        for start in range(0, draws, CHUNK):
            chunk = min(CHUNK, draws - start)
            picks = rng.integers(0, size, size=(chunk, size)) + size * np.arange(chunk)[:, None]
            counts = np.bincount(picks.ravel(), minlength=chunk * size).reshape(chunk, size)
            out[start : start + chunk] += counts @ rows
    return out


def interval(point: float, draws: Array, alpha: float = ALPHA) -> dict[str, float | None]:
    low, high = np.percentile(draws, [100 * alpha / 2, 100 * (1 - alpha / 2)])
    return {"value": None if math.isnan(point) else point, "low": float(low), "high": float(high)}


def newcombe_upper(wrong_base: int, base: int, wrong_other: int, other: int, alpha: float = ALPHA) -> float:
    if not base or not other:
        return 1.0
    p0, p1 = wrong_base / base, wrong_other / other
    low0, _ = wilson(wrong_base, base, alpha)
    _, high1 = wilson(wrong_other, other, alpha)
    return p1 - p0 + math.hypot(p0 - low0, high1 - p1)


def _values(totals: Array, judge_only: bool) -> dict[str, Array]:
    drafted, kept_count, repaired_count = np.moveaxis(totals[..., :3], -1, 0)
    kept, _ = powered(totals[..., 3 : 3 + WIDTH], judge_only)
    repaired, weight = powered(totals[..., 3 + WIDTH :], judge_only)
    released = kept_count + repaired_count
    share = np.divide(repaired_count, released, out=np.zeros_like(released), where=released > 0)
    gain = np.divide(repaired * repaired_count, drafted, out=np.zeros_like(drafted), where=drafted > 0)
    gap = kept - repaired
    return {
        "gain": np.where(repaired_count > 0, gain, 0.0),
        "gap": gap,
        "rise": np.where(repaired_count > 0, share * gap, 0.0),
        "unsupported_kept": 1 - kept,
        "unsupported_repaired": 1 - repaired,
        "unsupported_released": np.where(repaired_count > 0, 1 - kept + share * gap, 1 - kept),
        "share_repaired": share,
        "weight_repaired": weight,
    }


WORST = {
    "gain": 0.0,
    "gap": 1.0,
    "rise": 1.0,
    "unsupported_kept": 1.0,
    "unsupported_repaired": 1.0,
    "unsupported_released": 1.0,
}


def matrix(rows: Sequence[Row], judge_only: bool) -> Array:
    def pairs(items: tuple[Item, ...]) -> list[tuple[float, float | None]]:
        return [(float(i.judged), None if judge_only or i.label is None else float(i.label)) for i in items]

    out = np.zeros((len(rows), 3 + 2 * WIDTH))
    for at, row in enumerate(rows):
        out[at, :3] = (row.drafted, len(row.kept), len(row.repaired))
        out[at, 3 : 3 + WIDTH] = sufficient(pairs(row.kept))
        out[at, 3 + WIDTH :] = sufficient(pairs(row.repaired))
    return out


def _wrong(rows: Sequence[Row], repaired: bool) -> tuple[int, int]:
    labels = [i.label for r in rows for i in (r.repaired if repaired else r.kept) if i.label is not None]
    return sum(not label for label in labels), len(labels)


def estimate(rows: Sequence[Row], judge_only: bool, draws: int = DRAWS) -> dict[str, Any]:
    if not rows:
        raise ValueError("there are no questions to estimate from")
    built = matrix(rows, judge_only)
    point = _values(built.sum(axis=0), judge_only)
    sampled = _values(resample(built, [r.collection for r in rows], draws), judge_only)
    undefined = np.zeros(draws, dtype=bool)
    for name, worst in WORST.items():
        missing = np.isnan(sampled[name])
        undefined |= missing
        sampled[name] = np.where(missing, worst, sampled[name])
    out: dict[str, Any] = {name: interval(float(point[name]), sampled[name]) for name in WORST}
    out["share_repaired"] = float(point["share_repaired"])
    out["weight_repaired"] = float(point["weight_repaired"])
    out["degenerate_draws"] = int(undefined.sum())
    out["counts"] = {
        "questions": len(rows),
        "draft_sentences": sum(r.drafted for r in rows),
        "kept": sum(len(r.kept) for r in rows),
        "repaired": sum(len(r.repaired) for r in rows),
    }
    out["source"] = "judge" if judge_only else "judge and sheet"
    if not judge_only:
        wrong_kept, kept = _wrong(rows, False)
        wrong_repaired, repaired = _wrong(rows, True)
        bound = newcombe_upper(wrong_kept, kept, wrong_repaired, repaired)
        out["labelled"] = {"kept": kept, "repaired": repaired}
        out["sheet_upper"] = {"gap": bound, "rise": out["share_repaired"] * bound}
        out["upper"] = {
            "gap": max(out["gap"]["high"], bound),
            "rise": max(out["rise"]["high"], out["share_repaired"] * bound),
        }
    return out
