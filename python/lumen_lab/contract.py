import math
from collections.abc import Mapping, Sequence
from dataclasses import asdict, dataclass
from datetime import UTC, datetime
from typing import Any

from lumen_lab import drift

STEP = 0.02
FAILURE = "a wrong answer among the answers given, as judged by the lab against gold spans"
ASSUMPTION = (
    "Live questions are exchangeable with the calibration questions: same corpus, same kinds of question, "
    "same share of questions the corpus cannot answer."
)
SCOPE = "It says nothing about incomplete answers or about answerable questions left unanswered."


@dataclass(frozen=True)
class Step:
    threshold: float
    answered: int
    wrong: int
    risk: float | None
    upper: float
    coverage: float
    false_abstain: float | None
    cost: float


def binom_cdf(k: int, n: int, p: float) -> float:
    if p <= 0.0:
        return 1.0
    if p >= 1.0:
        return 1.0 if k >= n else 0.0
    log_p, log_q = math.log(p), math.log1p(-p)
    return min(1.0, sum(math.exp(math.log(math.comb(n, i)) + i * log_p + (n - i) * log_q) for i in range(k + 1)))


def upper_bound(wrong: int, answered: int, delta: float) -> float:
    if answered == 0 or wrong >= answered:
        return 1.0
    low, high = wrong / answered, 1.0
    for _ in range(60):
        mid = (low + high) / 2
        if binom_cdf(wrong, answered, mid) > delta:
            low = mid
        else:
            high = mid
    return high


def grid(deployed: float, step: float = STEP) -> list[float]:
    count = math.ceil((1.0 - deployed) / step)
    return [round(deployed + i * step, 6) for i in range(count) if deployed + i * step < 1.0]


def steps(rows: Sequence[Mapping[str, Any]], thresholds: list[float], delta: float, cost_ratio: float) -> list[Step]:
    level = delta / len(thresholds)
    n = len(rows)
    answerable = sum(bool(r["answerable"]) for r in rows)
    out = []
    for t in thresholds:
        given = [r for r in rows if r["answered"] and (r.get("confidence") or 0.0) >= t]
        wrong = sum(not r["correct"] for r in given)
        missed = answerable - sum(bool(r["answerable"]) for r in given)
        out.append(
            Step(
                threshold=t,
                answered=len(given),
                wrong=wrong,
                risk=wrong / len(given) if given else None,
                upper=upper_bound(wrong, len(given), level),
                coverage=len(given) / n if n else 0.0,
                false_abstain=missed / answerable if answerable else None,
                cost=(cost_ratio * wrong + missed) / n if n else 0.0,
            )
        )
    return out


def choose(candidates: list[Step], target: float) -> Step | None:
    certified = [s for s in candidates if s.answered and s.upper <= target]
    return min(certified, key=lambda s: (s.cost, s.threshold)) if certified else None


def guarantee(chosen: Step | None, candidates: list[Step], target: float, delta: float, n: int) -> str:
    confidence = f"{1 - delta:.0%}"
    if chosen is None:
        tightest = min((s for s in candidates if s.answered), key=lambda s: s.upper, default=None)
        best = (
            f" The tightest bound reached is {tightest.upper:.1%}, at threshold {tightest.threshold:.2f}."
            if tightest
            else ""
        )
        return (
            f"No threshold keeps wrong answers at or below {target:.0%} with {confidence} confidence "
            f"on these {n} calibration questions, so no guarantee is given.{best}"
        )
    fa = (
        f", and leaves {chosen.false_abstain:.0%} of the answerable ones unanswered"
        if chosen.false_abstain is not None
        else ""
    )
    return (
        f"With {confidence} confidence, at most {target:.0%} of the answers given are wrong "
        f"(bound {chosen.upper:.1%}, observed {chosen.risk:.1%} on {n} calibration questions). "
        f"Lumen answers {chosen.coverage:.0%} of questions like these{fa}. {SCOPE}"
    )


def fit(
    rows: Sequence[Mapping[str, Any]],
    deployed: float,
    target: float,
    delta: float,
    cost_ratio: float,
    calibration_set: Mapping[str, Any],
    corpus: Mapping[str, Any],
    after_days: int,
    corpus_change: float,
) -> dict[str, Any]:
    thresholds = grid(deployed)
    candidates = steps(rows, thresholds, delta, cost_ratio)
    chosen = choose(candidates, target)
    return {
        "failure": FAILURE,
        "target_risk": target,
        "confidence": 1 - delta,
        "cost_ratio": cost_ratio,
        "chow_threshold": 1 - 1 / cost_ratio,
        "method": (
            f"Learn then Test: Clopper-Pearson bound per threshold at level {delta}/{len(thresholds)}, "
            f"Bonferroni over {len(thresholds)} thresholds fixed in steps of {STEP} above the deployed "
            f"{deployed:.3f}; among certified thresholds the one with the lowest cost "
            f"({cost_ratio:g} per wrong answer, 1 per answerable question left unanswered)"
        ),
        "calibration_set": dict(calibration_set),
        "threshold": chosen.threshold if chosen else None,
        "observed": asdict(chosen) if chosen else None,
        "guarantee": guarantee(chosen, candidates, target, delta, len(rows)),
        "assumption": ASSUMPTION,
        "recalibrate": {
            "after_days": after_days,
            "corpus_change": corpus_change,
            "created_at": datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "corpus": dict(corpus),
        },
        "steps": [asdict(s) for s in candidates],
    }


def summary(terms: Mapping[str, Any]) -> dict[str, Any]:
    observed = terms.get("observed")
    triggers = terms["recalibrate"]
    return {
        "target_risk": terms["target_risk"],
        "confidence": terms["confidence"],
        "cost_ratio": terms["cost_ratio"],
        "threshold": terms.get("threshold"),
        "bound": observed["upper"] if observed else None,
        "guarantee": terms["guarantee"],
        "assumption": terms["assumption"],
        "failure": terms["failure"],
        "calibration_run": terms["calibration_set"]["run"],
        "questions": terms["calibration_set"]["questions"],
        "created_at": triggers["created_at"],
        "recalibrate_after_days": triggers["after_days"],
        "recalibrate_corpus_change": triggers["corpus_change"],
    }


def attach(calibration: Mapping[str, Any], terms: Mapping[str, Any]) -> dict[str, Any]:
    out = {**calibration, "contract": summary(terms)}
    if terms.get("threshold") is not None:
        out["threshold"] = terms["threshold"]
    return out


def corpus_share_changed(before: Mapping[str, str], after: Mapping[str, str]) -> float:
    changed = sum(after.get(k) != v for k, v in before.items()) + sum(k not in before for k in after)
    return changed / max(len(before), 1)


def due(
    contract: Mapping[str, Any],
    now: datetime,
    documents: Mapping[str, str],
    live: Sequence[Mapping[str, Any]] | None = None,
    signals: Sequence[drift.Signal] = (),
) -> list[str]:
    triggers = contract["recalibrate"]
    reasons = []
    created = datetime.strptime(triggers["created_at"], "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=UTC)
    age = (now - created).days
    if age >= triggers["after_days"]:
        reasons.append(f"calibrated {age} days ago; the contract allows {triggers['after_days']}")
    share = corpus_share_changed(triggers["corpus"]["documents"], documents)
    if share > triggers["corpus_change"]:
        allowed = triggers["corpus_change"]
        reasons.append(f"{share:.0%} of documents changed since calibration; the contract allows {allowed:.0%}")
    threshold, observed = contract.get("threshold"), contract.get("observed")
    if live and threshold is not None and observed:
        given = [r for r in live if r["answered"] and (r.get("confidence") or 0.0) >= threshold]
        wrong = sum(not r["correct"] for r in given)
        rate, bound = (wrong / len(given) if given else 0.0), observed["upper"]
        if rate > bound:
            reasons.append(f"live wrong-answer rate {rate:.1%} on {len(given)} answers exceeds the bound {bound:.1%}")
    return reasons + drift.reasons(signals)
