import itertools
import math
import random
from collections.abc import Sequence
from typing import Any

from lumen_lab.aggrefact import bootstrap as aggrefact_bootstrap

CAP = 0.05
RISK_SLACK = 0.01
BAcc_GAIN_TARGET = 1.0
FALSE_PROMOTION_DROP = 1.0
CURVE_LIMIT = 200


def false_support_risk(labels: Sequence[int], preds: Sequence[int]) -> float | None:
    supported = [label for label, pred in zip(labels, preds, strict=True) if pred == 1]
    if not supported:
        return None
    return sum(1 for label in supported if label == 0) / len(supported)


def violation(risk: float | None, baseline: float | None) -> bool:
    if risk is None:
        return False
    return risk > max(CAP, (baseline if baseline is not None else 0.0) + RISK_SLACK)


def labels_to_target(curve: Sequence[tuple[float, float]], target: float) -> float:
    ordered = sorted(curve)
    for (x0, y0), (x1, y1) in itertools.pairwise(ordered):
        if y0 >= target:
            return x0
        if y1 >= target:
            return x0 + (x1 - x0) * (target - y0) / (y1 - y0) if y1 != y0 else x1
    if ordered and ordered[0][1] >= target:
        return ordered[0][0]
    return math.inf


def area_under(curve: Sequence[tuple[float, float]], limit: int = CURVE_LIMIT) -> float:
    ordered = sorted(curve)
    if not ordered:
        return 0.0
    points = [(x, y) for x, y in ordered if x <= limit]
    if not points or points[0][0] > 0:
        points.insert(0, (0.0, ordered[0][1]))
    if points[-1][0] < limit:
        points.append((float(limit), points[-1][1]))
    area = sum((x1 - x0) * (y0 + y1) / 2 for (x0, y0), (x1, y1) in itertools.pairwise(points))
    return area / limit


def detection_delay(alarm_claims: Sequence[int], switch: int) -> float:
    after = [a for a in alarm_claims if a >= switch]
    return float(after[0] - switch) if after else math.inf


def false_alarms(alarm_claims: Sequence[int], switch: int) -> int:
    return sum(1 for a in alarm_claims if a < switch)


def paired_ci(
    labels: Sequence[int], arm: Sequence[int], base: Sequence[int], seed: int = 0
) -> tuple[float, float] | None:
    return aggrefact_bootstrap(list(labels), list(arm), list(base), seed)


def mean(values: Sequence[float | None]) -> float | None:
    clean = [v for v in values if v is not None]
    return sum(clean) / len(clean) if clean else None


def curve_mean(rows: list[dict[str, Any]], arm: str) -> list[tuple[float, float]]:
    days = sorted({r["day"] for r in rows if r["arm"] == arm})
    out = []
    for day in days:
        picked = [r for r in rows if r["arm"] == arm and r["day"] == day and r["bacc"] is not None]
        if picked:
            out.append((sum(r["labels"] for r in picked) / len(picked), sum(r["bacc"] for r in picked) / len(picked)))
    return out


def summarise(rows: list[dict[str, Any]], arms: Sequence[str]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    base_curve = curve_mean(rows, "none")
    base_start = base_curve[0][1] if base_curve else None
    for arm in arms:
        picked = [r for r in rows if r["arm"] == arm]
        if not picked:
            continue
        curve = curve_mean(rows, arm)
        final_day = max(r["day"] for r in picked)
        final = [r for r in picked if r["day"] == final_day]
        promotions = sum(r["promotions"] for r in picked)
        false_promotions = sum(r["false_promotions"] for r in picked)
        out[arm] = {
            "final_bacc": mean([r["bacc"] for r in final]),
            "final_risk": mean([r["risk"] for r in final]),
            "final_labels": mean([r["labels"] for r in final]),
            "curve": curve,
            "aulc": area_under(curve) if curve else None,
            "labels_to_target": (
                labels_to_target(curve, base_start + BAcc_GAIN_TARGET) if base_start is not None else None
            ),
            "violations": sum(1 for r in picked if r["violation"]),
            "collection_days": len(picked),
            "time_in_violation": sum(1 for r in picked if r["violation"]) / len(picked),
            "promotions": promotions,
            "false_promotions": false_promotions,
            "false_promotion_rate": false_promotions / promotions if promotions else None,
        }
    return out


def adversary_impact(clean: dict[str, Any], attacked: dict[str, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for arm, row in attacked.items():
        base = clean.get(arm)
        if base is None or row["final_bacc"] is None or base["final_bacc"] is None:
            continue
        risk = None
        if row["final_risk"] is not None and base["final_risk"] is not None:
            risk = row["final_risk"] - base["final_risk"]
        out[arm] = {"bacc_delta": row["final_bacc"] - base["final_bacc"], "risk_delta": risk}
    return out


def shuffle_seed(seed: int, tag: str) -> random.Random:
    return random.Random(f"{seed}:{tag}")
