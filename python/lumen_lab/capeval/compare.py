import math
from collections.abc import Callable, Hashable, Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab.capeval import common, rivals, stats
from lumen_lab.learnsim.data import DEFAULT_SHARDS, Claim, load_pool
from lumen_lab.paths import ROOT

TITLES = {
    "H-B": "Label model",
    "H-C": "L1 calibration and certified cut",
    "H-D": "Drift alarm",
    "H-E": "Verdict memory",
    "H-F": "L2 re-ranker",
    "H-G": "L3 adapters",
    "H-H": "Redaction",
    "H-I": "Recipe evolution",
    "H-J": "Checker after learning, against static checkers",
}


def pool(smoke: bool) -> dict[str, list[Claim]]:
    found = load_pool(ROOT / DEFAULT_SHARDS)
    if not smoke:
        return found
    return {name: found[name][:150] for name in list(found)[:3]}


def seeds_for(smoke: bool) -> tuple[int, ...]:
    return (0,) if smoke else common.SEEDS


NOT_MEASURED = "not run (not measured)"


def by_collection[T](found: Mapping[str, Sequence[T]]) -> tuple[dict[str, list[T]], dict[str, list[Hashable]]]:
    """One stratum, clustered by the last `|` part of each key, so every seed of a collection stays together."""
    units: list[T] = []
    names: list[Hashable] = []
    for key, values in found.items():
        units.extend(values)
        names.extend([key.split("|")[-1]] * len(values))
    return {"all": units}, {"all": names}


def measured(rival: Mapping[str, Any]) -> Mapping[str, Any]:
    if rival.get("status") != "ok" or not stats.unmeasured(rival.get("value"), rival.get("selection")):
        return rival
    detail = "no measured value on the report or the selection data"
    return {**rival, "status": NOT_MEASURED, "detail": detail, "value": None, "selection": None}


def comparison(
    identifier: str,
    metric: str,
    margin: float,
    higher_is_better: bool,
    lumen: Mapping[str, Any],
    rivals: Sequence[Mapping[str, Any]],
    strata: Callable[[Mapping[str, Any]], Mapping[str, Sequence[stats.Unit]]] | None = None,
    statistic: stats.Statistic = stats.mean,
    secondary: Any = None,
    notes: Sequence[str] = (),
    combine: Callable[[Sequence[stats.Unit]], float] | None = None,
    clusters: Mapping[str, Sequence[Hashable]] | None = None,
) -> dict[str, Any]:
    rivals = [measured(r) for r in rivals]
    not_measured: str | None = None
    if stats.unmeasured(lumen.get("value")):
        not_measured = "not measured: Lumen has no measured value"
        lumen = {**lumen, "value": None, "status": NOT_MEASURED}
    best = stats.best_rival(rivals, higher_is_better)
    draws: list[float] | None = None
    delta: float | None = None
    flat: list[stats.Unit] = []
    if not_measured is None and best is not None and strata is not None:
        units = strata(best)
        if all(units.values()) and units:
            draws = stats.paired_draws(units, statistic, higher_is_better, combine=combine, clusters=clusters)
            flat = [u for key in sorted(units) for u in units[key]]
            if combine is None:
                lumen_value, rival_value = statistic([u[0] for u in flat]), statistic([u[1] for u in flat])
                delta = stats.difference(lumen_value, rival_value, higher_is_better)
            else:
                delta = combine(flat)
            if stats.unmeasured(delta, *draws):
                not_measured = "not measured: a bootstrap sample or the difference has no measured value"
                draws, delta = None, None
    return {
        "comparison": identifier,
        "title": TITLES[identifier],
        "primary": {"name": metric, "margin": margin, "higher_is_better": higher_is_better},
        "lumen": dict(lumen),
        "rivals": [{k: v for k, v in r.items() if k != "units"} for r in rivals],
        "best_rival": None if best is None else best["name"],
        "delta": delta,
        "draws": draws,
        "secondary": secondary,
        "notes": list(notes),
        "no_signal": None if combine is not None or not draws else no_signal(flat, statistic),
        "not_measured": not_measured,
    }


def no_signal(units: Sequence[stats.Unit], statistic: stats.Statistic) -> str | None:
    values = {v for unit in units for v in unit}
    if len(values) == 1:
        value = next(iter(values))
        shown = "never" if math.isinf(value) else f"{value:g}"
        return f"every paired unit is {shown} for both arms, so the scenario leaves the metric nothing to separate"
    if all(lumen == rival for lumen, rival in units):
        return "every paired unit is identical for both arms"
    lumen, rival = statistic([u[0] for u in units]), statistic([u[1] for u in units])
    if math.isinf(lumen) and math.isinf(rival):
        return "the statistic is never for both arms, so the scenario leaves the metric nothing to separate"
    return None


def blocked(identifier: str, reason: str, detail: str, secondary: Any = None) -> dict[str, Any]:
    return {
        "comparison": identifier,
        "title": TITLES[identifier],
        "primary": None,
        "lumen": {"status": f"not run ({reason})", "detail": detail},
        "rivals": [],
        "best_rival": None,
        "delta": None,
        "draws": None,
        "secondary": secondary,
        "notes": [detail],
    }


def errors(values: Sequence[float]) -> float:
    kept = [v for v in values if v >= 0]
    return sum(kept) / len(kept) if kept else math.nan


def finite_or_none(value: Any) -> Any:
    if isinstance(value, dict):
        return {k: finite_or_none(v) for k, v in value.items()}
    if isinstance(value, list | tuple):
        return [finite_or_none(v) for v in value]
    return None if stats.unmeasured(value) else value


def write(out: Path, job: str, comparisons: Sequence[dict[str, Any]], provenance: common.Provenance) -> dict[str, Any]:
    value = {"job": job, "comparisons": list(comparisons), "provenance": provenance.finish()}
    if rivals.repeats:
        value["self_check_repeat_identical"] = dict(rivals.repeats)
    value = {key: finite_or_none(item) for key, item in value.items()}
    common.write_json(out / f"{job}.json", value)
    return value
