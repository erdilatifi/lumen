import math
import random
import statistics
from collections.abc import Callable, Hashable, Mapping, Sequence
from typing import Any

from lumen_lab.aggrefact import percentile

DRAWS = 10_000
FAMILY = 0.05
FAMILY_SIZE = 9
BEATS = "beats"
MATCHES = "matches"
TRAILS = "trails"
INCONCLUSIVE = "inconclusive"
NOT_RUN = "not run"
NO_SIGNAL = "no signal"

Unit = tuple[float, float]
Statistic = Callable[[Sequence[float]], float]


def mean(values: Sequence[float]) -> float:
    return sum(values) / len(values)


def median(values: Sequence[float]) -> float:
    return float(statistics.median(values))


def difference(lumen: float, rival: float, higher_is_better: bool) -> float:
    if lumen == rival:
        return 0.0
    return lumen - rival if higher_is_better else rival - lumen


def paired_draws(
    strata: Mapping[str, Sequence[Unit]],
    statistic: Statistic = mean,
    higher_is_better: bool = True,
    draws: int = DRAWS,
    seed: int = 0,
    combine: Callable[[Sequence[Unit]], float] | None = None,
    clusters: Mapping[str, Sequence[Hashable]] | None = None,
) -> list[float]:
    rng = random.Random(f"capeval:{seed}")
    keys = sorted(strata)
    blocks: dict[str, list[list[Unit]]] = {}
    for key in keys:
        if clusters is None:
            blocks[key] = [[unit] for unit in strata[key]]
            continue
        grouped: dict[Hashable, list[Unit]] = {}
        for name, unit in zip(clusters[key], strata[key], strict=True):
            grouped.setdefault(name, []).append(unit)
        blocks[key] = list(grouped.values())
    out = []
    for _ in range(draws):
        sample: list[Unit] = []
        for key in keys:
            found = blocks[key]
            for _ in found:
                sample.extend(found[rng.randrange(len(found))])
        if combine is None:
            lumen, rival = statistic([u[0] for u in sample]), statistic([u[1] for u in sample])
            out.append(difference(lumen, rival, higher_is_better))
        else:
            out.append(combine(sample))
    return out


def interval(draws: Sequence[float], alpha: float) -> tuple[float, float]:
    if any(math.isinf(d) for d in draws):
        ordered = sorted(draws)
        low = ordered[math.floor(alpha / 2 * (len(ordered) - 1))]
        high = ordered[math.ceil((1 - alpha / 2) * (len(ordered) - 1))]
        return low, high
    return percentile(draws, alpha / 2), percentile(draws, 1 - alpha / 2)


def p_value(draws: Sequence[float]) -> float:
    below = sum(d <= 0 for d in draws) / len(draws)
    above = sum(d >= 0 for d in draws) / len(draws)
    return min(1.0, 2 * min(below, above))


def holm_levels(draws: Mapping[str, Sequence[float]], family_size: int = FAMILY_SIZE) -> dict[str, float | None]:
    ordered = sorted(draws, key=lambda name: (p_value(draws[name]), name))
    levels: dict[str, float | None] = {}
    open_ = True
    for rank, name in enumerate(ordered):
        alpha = FAMILY / max(family_size - rank, 1)
        if not open_:
            levels[name] = None
            continue
        levels[name] = alpha
        low, high = interval(draws[name], alpha)
        open_ = low > 0 or high < 0
    return levels


def outcome(draws: Sequence[float], margin: float, level: float | None) -> str:
    if level is not None:
        low, high = interval(draws, level)
        if low > 0:
            return BEATS
        if high < 0:
            return TRAILS
    low, high = interval(draws, FAMILY)
    if -margin <= low and high <= margin:
        return MATCHES
    return INCONCLUSIVE


def apply_safety(word: str, lumen_safe: bool, rival_safe: bool) -> str:
    if word == BEATS and not lumen_safe and rival_safe:
        return INCONCLUSIVE
    if word == TRAILS and lumen_safe and not rival_safe:
        return INCONCLUSIVE
    return word


def unmeasured(*values: Any) -> bool:
    return any(isinstance(v, float) and math.isnan(v) for v in values)


def best_rival(rivals: Sequence[Mapping[str, Any]], higher_is_better: bool) -> Mapping[str, Any] | None:
    ran = [r for r in rivals if r.get("status") == "ok"]
    if not ran:
        return None
    safe = [r for r in ran if r.get("safe", True)]
    pool = safe or ran
    sign = 1 if higher_is_better else -1
    return max(pool, key=lambda r: sign * float(r.get("selection", r["value"])))
