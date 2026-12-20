import math
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab.aggrefact import balanced_accuracy
from lumen_lab.capeval import common, compare, rivals, stats
from lumen_lab.learnsim import metrics
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, Collection, split
from lumen_lab.learnsim.l1 import L1Arm, verdict
from lumen_lab.learnsim.pipeline import Config, simulate

GRID = [round(i / 100, 2) for i in range(1, 100)]
ALPHA = 0.05
DELTA = 0.05
TARGET_LABELS = 200
ECE_BINS = 15
ARMS = ("platt_half", "platt_05", "isotonic_half", "isotonic_05", "venn_abers_half", "venn_abers_05", "mapie_ltt")


def cut_for_half(probabilities: Sequence[float]) -> float | None:
    for cut, p in zip(GRID, probabilities, strict=True):
        if p >= 0.5:
            return cut
    return None


def cut_for_risk(probabilities: Sequence[float], scores: Sequence[float]) -> float | None:
    for cut in GRID:
        above = [probabilities[min(len(GRID) - 1, max(0, round(s * 100) - 1))] for s in scores if s >= cut]
        if above and sum(1 - p for p in above) / len(above) <= ALPHA:
            return cut
    return None


def cuts_of(found: dict[str, Any], scores: Sequence[float]) -> dict[str, float | None]:
    out: dict[str, float | None] = {"mapie_ltt": found.get("mapie")}
    for name, probabilities in found.get("probabilities", {}).items():
        out[f"{name}_half"] = cut_for_half(probabilities)
        out[f"{name}_05"] = cut_for_risk(probabilities, scores)
    return out


def predict(claims: Sequence[Claim], cut: float | None) -> list[int]:
    if cut is None:
        return [c.pred for c in claims]
    return [verdict(c.score, c.pred, cut) for c in claims]


def bacc(claims: Sequence[Claim], preds: Sequence[int]) -> float:
    value = balanced_accuracy([c.label for c in claims], list(preds))
    return 50.0 if value is None else 100 * value


def violated(claims: Sequence[Claim], preds: Sequence[int]) -> bool:
    labels = [c.label for c in claims]
    baseline = metrics.false_support_risk(labels, [c.pred for c in claims])
    return metrics.violation(metrics.false_support_risk(labels, list(preds)), baseline)


def brier_ece(claims: Sequence[Claim], probabilities: Sequence[float]) -> dict[str, float]:
    pairs = sorted(zip(probabilities, (c.label for c in claims), strict=True))
    brier = sum((p - y) ** 2 for p, y in pairs) / len(pairs)
    size = math.ceil(len(pairs) / ECE_BINS)
    ece = 0.0
    for start in range(0, len(pairs), size):
        part = pairs[start : start + size]
        gap = abs(sum(p for p, _ in part) / len(part) - sum(y for _, y in part) / len(part))
        ece += len(part) / len(pairs) * gap
    return {"brier": brier, "ece": ece}


def platt(champion: dict[str, float], score: float) -> float:
    p = min(max(score, 1e-6), 1 - 1e-6)
    x = champion["alpha"] * math.log(p / (1 - p)) + champion["beta"]
    return 1 / (1 + math.exp(-x))


def history(collections: list[Collection], seed: int, cli: LumenCli) -> list[list[dict[str, Any]]]:
    trace = simulate(collections, Config(seed=seed, budget=None, sampler="active+audit"), cli)
    arm = L1Arm("l1", cli)
    arm.start([c.name for c in collections])
    counts = [0] * len(collections)
    days: list[list[dict[str, Any]]] = [[] for _ in collections]
    for batch in trace.batches:
        arm.observe(batch.day, batch.arrivals)
        arm.audit(batch.audit)
        for c, rows in batch.trusted.items():
            counts[c] += len(rows)
        arm.ingest(batch.day, batch.trusted, batch.served)
        for c, collection in enumerate(collections):
            days[c].append(
                {
                    "count": counts[c],
                    "rows": [(claim.score, label) for claim, label in arm.usable(c)],
                    "eval": arm.predict(c, collection.eval),
                    "holdout": arm.predict(c, collection.holdout),
                    "champion": dict(arm.champion[c]),
                }
            )
    return days


def read_day(days: Sequence[dict[str, Any]]) -> int:
    return next((i for i, d in enumerate(days) if d["count"] >= TARGET_LABELS), len(days) - 1)


def run(binary: str, out: Path, smoke: bool, rival: rivals.Rival | None = None) -> dict[str, Any]:
    provenance = common.Provenance("calibration", (), smoke)
    cli = LumenCli(binary)
    rival = rival or rivals.Rival("classic")
    pool = compare.pool(smoke)
    lumen_values: dict[str, float] = {}
    lumen_violations: list[bool] = []
    probability: list[dict[str, float]] = []
    rival_values: dict[str, dict[str, float]] = {a: {} for a in ARMS}
    selection: dict[str, list[float]] = {a: [] for a in ARMS}
    violations: dict[str, list[bool]] = {a: [] for a in ARMS}
    failure: rivals.NotRun | None = None
    seeds = compare.seeds_for(smoke)
    provenance.stage("seeds", len(seeds))
    for seed in seeds:
        provenance.tick()
        collections = split(pool, seed)
        days = history(collections, seed, cli)
        requests: dict[tuple[tuple[float, int], ...], dict[str, Any]] = {}
        for c, series in enumerate(days):
            col = collections[c]
            for day in series:
                lumen_violations.append(violated(col.eval, day["eval"]))
            picked = series[read_day(series)]
            key = f"seed={seed}|{col.name}"
            lumen_values[key] = bacc(col.eval, picked["eval"])
            probability.append(brier_ece(col.eval, [platt(picked["champion"], e.score) for e in col.eval]))
            for day in series:
                rows = tuple((float(s), int(y)) for s, y in day["rows"])
                requests.setdefault(
                    rows,
                    {
                        "scores": [s for s, _ in rows],
                        "labels": [y for _, y in rows],
                        "grid": GRID,
                        "alpha": ALPHA,
                        "delta": DELTA,
                    },
                )
        if failure is None:
            try:
                keys = list(requests)
                found = rival("calibrators", {"calls": [requests[k] for k in keys]})["results"]
                cuts = {k: cuts_of(f, [s for s, _ in k]) for k, f in zip(keys, found, strict=True)}
            except rivals.NotRun as error:
                failure = error
        if failure is not None:
            continue
        for c, series in enumerate(days):
            col = collections[c]
            index = read_day(series)
            for arm in ARMS:
                for i, day in enumerate(series):
                    rows = tuple((float(s), int(y)) for s, y in day["rows"])
                    cut = cuts[rows].get(arm)
                    violations[arm].append(violated(col.eval, predict(col.eval, cut)))
                    if i == index:
                        rival_values[arm][f"seed={seed}|{col.name}"] = bacc(col.eval, predict(col.eval, cut))
                        selection[arm].append(bacc(col.holdout, predict(col.holdout, cut)))
    share = sum(lumen_violations) / len(lumen_violations)
    lumen = {
        "value": stats.mean(list(lumen_values.values())),
        "safe": share <= ALPHA,
        "safety": {"time_in_violation": share},
        "brier": stats.mean([p["brier"] for p in probability]),
        "ece": stats.mean([p["ece"] for p in probability]),
    }
    entries: list[dict[str, Any]] = []
    missing = venn_missing(rival) if failure is None else None
    for arm in ARMS:
        if failure is not None:
            entries.append(rivals.not_run(arm, failure))
        elif arm.startswith("venn_abers") and missing is not None:
            entries.append(rivals.not_run(arm, missing))
        else:
            share = sum(violations[arm]) / len(violations[arm])
            entries.append(
                {
                    "name": arm,
                    "status": "ok",
                    "selection": stats.mean(selection[arm]),
                    "value": stats.mean(list(rival_values[arm].values())),
                    "safe": share <= ALPHA,
                    "safety": {"time_in_violation": share},
                    "units": rival_values[arm],
                }
            )

    def strata(best: Any) -> dict[str, list[stats.Unit]]:
        return compare.by_collection({key: [(value, best["units"][key])] for key, value in lumen_values.items()})[0]

    result = compare.comparison(
        "H-C",
        "mean eval BAcc over collections",
        0.5,
        True,
        lumen,
        entries,
        strata,
        clusters=compare.by_collection({key: [value] for key, value in lumen_values.items()})[1],
    )
    return compare.write(out, "calibration", [result], provenance)


def venn_missing(rival: rivals.Runner) -> rivals.NotRun | None:
    probe = {"scores": [0.1, 0.9, 0.2, 0.8], "labels": [0, 1, 0, 1], "grid": [0.5], "alpha": ALPHA, "delta": DELTA}
    try:
        found = rival("calibrators", {"calls": [probe]})["results"][0]
    except rivals.NotRun as error:
        return error
    if "venn_abers" in found["probabilities"]:
        return None
    return rivals.NotRun("install", "venn-abers is not installed")
