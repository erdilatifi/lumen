import hashlib
import math
from dataclasses import dataclass
from typing import Any, Literal

import numpy as np

from lumen_lab import stats

NEUTRAL_COVERAGE = 0.5
DEFAULT_COVERAGE_WEIGHT = 4.0
RECALL_OK = 0.5
FORCED = ("no_evidence", "weak_retrieval", "unmentioned_term")
DELTA = 0.05
GRID_STEPS = 20
NOTHING_ANSWERED = (1.0, 0.0, 0.0, 1.0)

RiskKind = Literal["marginal", "selective"]


@dataclass(frozen=True)
class Example:
    top: float
    gap: float
    good: bool
    case_id: str
    coverage: float = NEUTRAL_COVERAGE
    gated: bool = True
    reader: float = 0.0


@dataclass(frozen=True)
class Fit:
    bias: float
    w_top: float
    w_gap: float
    w_coverage: float = DEFAULT_COVERAGE_WEIGHT
    w_reader: float = 0.0


@dataclass(frozen=True)
class Point:
    threshold: float
    coverage: float
    risk: float
    risk_upper: float


def examples(per_case: list[dict[str, Any]]) -> list[Example]:
    out = []
    for row in per_case:
        signals = row.get("signals") or {}
        recall = row.get("recall_at_budget")
        good = recall is not None and recall >= RECALL_OK
        out.append(Example(float(signals.get("top_score", 0.0)), float(signals.get("gap", 0.0)), good, row["case_id"]))
    return out


def answer_examples(rows: list[dict[str, Any]], answerable: set[str]) -> list[Example]:
    out = []
    for row in rows:
        if row.get("error") or not row.get("signals"):
            continue
        gated = row.get("abstain_reason") not in FORCED
        judged = "judge" in row
        if gated and row["case_id"] in answerable and not judged:
            continue
        good = judged and row["judge"]["verdict"] == "correct"
        signals = row["signals"]
        coverage = row.get("coverage")
        out.append(
            Example(
                float(signals["top_score"]),
                float(signals["gap"]),
                good,
                row["case_id"],
                0.0 if coverage is None else float(coverage),
                gated,
            )
        )
    return out


def trust_examples(rows: list[dict[str, Any]]) -> list[Example]:
    out = []
    for row in rows:
        signals = row.get("signals")
        if row.get("error") or not signals:
            continue
        gated = row.get("reason") not in FORCED
        answerable = row.get("false_abstain") is not None
        if gated and answerable and not row["answered"]:
            continue
        coverage = row.get("coverage")
        out.append(
            Example(
                float(signals["top_score"]),
                float(signals["gap"]),
                bool(row["answered"] and row["correct"]),
                row["case_id"],
                0.0 if coverage is None else float(coverage),
                gated,
                float(row.get("reader_margin") or 0.0),
            )
        )
    return out


def half(case_id: str) -> int:
    return hashlib.sha256(case_id.encode()).digest()[0] % 2


def fit_logistic(x: np.ndarray, y: np.ndarray, offset: float, l2: float = 1e-2, steps: int = 50) -> np.ndarray:
    design = np.column_stack([np.ones(len(x)), x])
    w = np.zeros(design.shape[1])
    penalty = l2 * np.diag([0.0] + [1.0] * x.shape[1])
    for _ in range(steps):
        p = 1 / (1 + np.exp(-(design @ w + offset)))
        gradient = design.T @ (p - y) + penalty @ w
        hessian = design.T @ (design * (p * (1 - p))[:, None]) + penalty + 1e-9 * np.eye(len(w))
        step = np.linalg.solve(hessian, gradient)
        w -= step
        if np.abs(step).max() < 1e-8:
            break
    return w


def fit(train: list[Example]) -> Fit:
    x = np.array([[e.top, e.gap] for e in train], dtype=float)
    y = np.array([e.good for e in train], dtype=float)
    w = fit_logistic(x, y, DEFAULT_COVERAGE_WEIGHT * NEUTRAL_COVERAGE)
    return Fit(float(w[0]), float(w[1]), float(w[2]))


def fit_answers(train: list[Example], reader: bool = False) -> Fit:
    x = np.array([[e.top, e.gap, e.coverage, *([e.reader] if reader else [])] for e in train], dtype=float)
    y = np.array([e.good for e in train], dtype=float)
    w = fit_logistic(x, y, 0.0)
    return Fit(float(w[0]), float(w[1]), float(w[2]), float(w[3]), float(w[4]) if reader else 0.0)


def confidence(model: Fit, e: Example) -> float:
    if not e.gated:
        return float("-inf")
    z = model.bias + model.w_top * e.top + model.w_gap * e.gap
    z += model.w_coverage * e.coverage + model.w_reader * e.reader
    return float(1 / (1 + np.exp(-z)))


def risk_curve(scores: np.ndarray, wrong: np.ndarray) -> list[Point]:
    n = len(scores)
    out = []
    for t in np.unique(np.concatenate([scores[np.isfinite(scores)], [1.0]])):
        answered = scores >= t
        loss = float((answered & wrong).sum()) / n
        out.append(Point(float(t), float(answered.mean()), loss, (n * loss + 1) / (n + 1)))
    return out


def crc_threshold(curve: list[Point], target: float) -> Point:
    ok = [p for p in curve if p.risk_upper <= target]
    if not ok:
        return max(curve, key=lambda p: p.threshold)
    return min(ok, key=lambda p: p.threshold)


def selective_point(scores: np.ndarray, wrong: np.ndarray, threshold: float, delta: float = DELTA) -> Point:
    answered = scores >= threshold
    m, k = int(answered.sum()), int((answered & wrong).sum())
    upper = stats.clopper_pearson_upper(k, m, delta)
    return Point(threshold, m / len(scores), k / m if m else 0.0, upper)


def selective_curve(scores: np.ndarray, wrong: np.ndarray) -> list[Point]:
    thresholds = np.unique(np.concatenate([scores[np.isfinite(scores)], [1.0]]))
    return [selective_point(scores, wrong, float(t)) for t in thresholds]


def selective_grid(fit_scores: np.ndarray, held: int, target: float, delta: float = DELTA) -> list[float]:
    if not 0 < target < 1:
        raise ValueError(f"selective risk needs a target in (0, 1), got {target}")
    ranked = np.sort(fit_scores[np.isfinite(fit_scores)])[::-1]
    if not len(ranked) or not held:
        return []
    smallest = math.ceil(math.log(delta) / math.log1p(-target))
    start = min(math.ceil(2 * smallest * len(fit_scores) / held), len(ranked))
    ranks = np.linspace(start, len(ranked), GRID_STEPS).round().astype(int)
    return [float(t) for t in np.unique(ranked[ranks - 1])[::-1]]


def fixed_sequence_threshold(
    scores: np.ndarray, wrong: np.ndarray, grid: list[float], target: float, delta: float = DELTA
) -> float | None:
    chosen = None
    for threshold in grid:
        answered = scores >= threshold
        m, k = int(answered.sum()), int((answered & wrong).sum())
        if not m:
            continue
        if stats.binomial_cdf(k, m, target) > delta:
            break
        chosen = threshold
    return chosen


@dataclass(frozen=True)
class Result:
    model: Fit
    chosen: Point
    curve: list[Point]
    fit_cases: int
    calibration_cases: int
    held_out_risk: float
    held_out_coverage: float
    scores: stats.Scores
    risk_kind: RiskKind = "marginal"
    found: bool = True


def calibrate(rows: list[Example], target: float, answers: bool = False, risk_kind: RiskKind = "marginal") -> Result:
    train = [e for e in rows if half(e.case_id) == 0 and e.gated]
    held = [e for e in rows if half(e.case_id) == 1]
    model = fit_answers(train) if answers else fit(train)
    scores = np.array([confidence(model, e) for e in held])
    wrong = np.array([not e.good for e in held])
    if risk_kind == "selective":
        fit_scores = np.array([confidence(model, e) for e in rows if half(e.case_id) == 0])
        threshold = fixed_sequence_threshold(scores, wrong, selective_grid(fit_scores, len(held), target), target)
        curve = selective_curve(scores, wrong)
        found = threshold is not None
        chosen = Point(*NOTHING_ANSWERED) if threshold is None else selective_point(scores, wrong, threshold)
    else:
        curve = risk_curve(scores, wrong)
        chosen = crc_threshold(curve, target)
        found = chosen.risk_upper <= target
    gated = np.isfinite(scores)
    quality = stats.scores(scores[gated].tolist(), (~wrong[gated]).tolist())
    return Result(model, chosen, curve, len(train), len(held), chosen.risk, chosen.coverage, quality, risk_kind, found)


def thin(curve: list[Point], keep: int = 60) -> list[Point]:
    if len(curve) <= keep:
        return curve
    idx = np.unique(np.linspace(0, len(curve) - 1, keep).round().astype(int))
    return [curve[i] for i in idx]


def payload(result: Result, target: float, floor: float, source: str) -> dict[str, Any]:
    return {
        "bias": result.model.bias,
        "w_top": result.model.w_top,
        "w_gap": result.model.w_gap,
        "w_coverage": result.model.w_coverage,
        "w_reader": result.model.w_reader,
        "threshold": result.chosen.threshold,
        "chosen": result.chosen.__dict__,
        "retrieval_floor": floor,
        "target_risk": target,
        "risk_kind": result.risk_kind,
        "calibrated": True,
        "calibration_cases": result.calibration_cases,
        "source": source,
        "curve": [p.__dict__ for p in thin(result.curve)],
    }


@dataclass(frozen=True)
class ReaderGain:
    without: Fit
    with_reader: Fit
    fit_cases: int
    held_cases: int
    scores_without: stats.Scores
    scores_with: stats.Scores
    log_loss: stats.Comparison
    brier: stats.Comparison


def losses(model: Fit, held: list[Example]) -> tuple[list[float], list[float], list[float]]:
    p = np.clip([confidence(model, e) for e in held], 1e-6, 1 - 1e-6)
    y = np.array([e.good for e in held], dtype=float)
    log_loss = -(y * np.log(p) + (1 - y) * np.log(1 - p))
    return p.tolist(), log_loss.tolist(), ((p - y) ** 2).tolist()


def reader_gain(rows: list[Example]) -> ReaderGain:
    train = [e for e in rows if half(e.case_id) == 0 and e.gated]
    held = [e for e in rows if half(e.case_id) == 1 and e.gated]
    without, with_reader = fit_answers(train), fit_answers(train, reader=True)
    p0, ll0, b0 = losses(without, held)
    p1, ll1, b1 = losses(with_reader, held)
    y = [e.good for e in held]
    return ReaderGain(
        without,
        with_reader,
        len(train),
        len(held),
        stats.scores(p0, y),
        stats.scores(p1, y),
        stats.paired(ll1, ll0),
        stats.paired(b1, b0),
    )
