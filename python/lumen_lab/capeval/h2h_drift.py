import math
import statistics
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab.capeval import common, compare, rivals, stats
from lumen_lab.learnsim import metrics, s5
from lumen_lab.learnsim.arms import make_arm
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, Collection, split
from lumen_lab.learnsim.l1 import L1Arm
from lumen_lab.learnsim.pipeline import simulate

DELTAS = (0.005, 0.01, 0.05)
LAMBDAS = (2.0, 3.0, 5.0, 8.0, 12.0, 20.0)
CHUNK = 50
FALSE_ALARM = 0.05


def page_hinkley(errors: Sequence[tuple[int, int]], delta: float, threshold: float) -> list[int]:
    alarms: list[int] = []
    count = 0
    mean = total = low = 0.0
    for position, error in errors:
        count += 1
        mean += (error - mean) / count
        total += error - mean - delta
        low = min(low, total)
        if total - low > threshold:
            alarms.append(position)
            count = 0
            mean = total = low = 0.0
    return alarms


def watched(cli: LumenCli, col: Collection, seed: int) -> tuple[list[int], list[tuple[Claim, int]]]:
    trace = simulate([col], s5.base_config(seed, day_claims=50, max_days=200), cli)
    arm = make_arm("l1", cli=cli)
    assert isinstance(arm, L1Arm)
    s5.drive(trace, arm, [col])
    return [position for _, position in arm.alarms], arm.usable(0)


def errors_of(rows: Sequence[tuple[Claim, int]]) -> list[tuple[int, int]]:
    return [(claim.index, int(claim.pred != label)) for claim, label in rows]


def chosen(quiet: Sequence[list[tuple[int, int]]]) -> tuple[float, float]:
    best: tuple[float, float] = (DELTAS[-1], LAMBDAS[-1])
    for threshold in LAMBDAS:
        for delta in DELTAS:
            rate = sum(bool(page_hinkley(e, delta, threshold)) for e in quiet) / len(quiet)
            if rate <= FALSE_ALARM:
                return delta, threshold
    return best


def summarise(delays: dict[str, float], quiet: Sequence[bool]) -> dict[str, Any]:
    rate = sum(quiet) / len(quiet)
    return {
        "value": statistics.median(delays.values()),
        "safe": rate <= FALSE_ALARM,
        "safety": {"false_alarm_rate": rate},
    }


def run(binary: str, out: Path, smoke: bool, rival: rivals.Rival | None = None) -> dict[str, Any]:
    provenance = common.Provenance("drift", (), smoke)
    cli = LumenCli(binary)
    rival = rival or rivals.Rival("classic")
    pool = load(smoke)
    pairs = s5.DRIFT_PAIRS[:1] if smoke else s5.DRIFT_PAIRS
    delays: dict[str, dict[str, float]] = {"lumen": {}, "page_hinkley": {}, "nannyml_cbpe": {}}
    quiet: dict[str, list[bool]] = {name: [] for name in delays}
    labels: dict[str, list[int]] = {"lumen": [], "page_hinkley": [], "nannyml_cbpe": []}
    runs: list[dict[str, Any]] = []
    seeds = compare.seeds_for(smoke)
    provenance.stage("lumen", len(seeds) * len(pairs))
    for seed in seeds:
        collections = split(pool, seed)
        for first, second in pairs:
            provenance.tick()
            col, switch = s5.drift_stream(collections, first, second)
            alone, _ = s5.drift_stream(collections, first, None)
            alarms, rows = watched(cli, col, seed)
            silent, silent_rows = watched(cli, alone, seed)
            runs.append(
                {
                    "key": f"seed={seed}|{first}>{second}",
                    "seed": seed,
                    "switch": switch,
                    "col": col,
                    "alone": alone,
                    "lumen": alarms,
                    "lumen_quiet": bool(silent),
                    "rows": rows,
                    "quiet_rows": silent_rows,
                }
            )
    calibration = [errors_of(r["quiet_rows"]) for r in runs if r["seed"] == runs[0]["seed"]]
    delta, threshold = chosen(calibration)
    for r in runs:
        key = r["key"]
        delays["lumen"][key] = metrics.detection_delay(r["lumen"], r["switch"])
        quiet["lumen"].append(r["lumen_quiet"])
        labels["lumen"].append(used(r["rows"], r["lumen"], r["switch"]))
        found = page_hinkley(errors_of(r["rows"]), delta, threshold)
        delays["page_hinkley"][key] = metrics.detection_delay(found, r["switch"])
        quiet["page_hinkley"].append(bool(page_hinkley(errors_of(r["quiet_rows"]), delta, threshold)))
        labels["page_hinkley"].append(used(r["rows"], found, r["switch"]))
    entries: list[dict[str, Any]] = [
        {
            "name": "page_hinkley",
            "status": "ok",
            **summarise(delays["page_hinkley"], quiet["page_hinkley"]),
            "delta": delta,
            "lambda": threshold,
            "units": delays["page_hinkley"],
        }
    ]
    requests = []
    for r in runs:
        reference = [
            {"score": claim.score, "pred": claim.pred, "label": label}
            for claim, label in r["rows"]
            if claim.index < r["switch"]
        ]
        if smoke and not reference:
            reference = [
                {"score": c.score, "pred": c.pred, "label": c.label} for c in r["col"].stream if c.index < r["switch"]
            ]
        for col in (r["col"], r["alone"]):
            analysis = [{"score": c.score, "pred": c.pred} for c in col.stream]
            requests.append({"reference": reference, "analysis": analysis})
        labels["nannyml_cbpe"].append(len(reference))
    provenance.stage("nannyml", len(requests))
    try:
        reply = rival("cbpe", {"runs": requests, "chunk": CHUNK})
        failed = [found["error"] for found in reply["runs"] if isinstance(found, dict)]
        if failed:
            raise cbpe_failure(failed, labels["nannyml_cbpe"])
    except rivals.NotRun as error:
        entries.append(rivals.not_run("nannyml_cbpe", error))
    else:
        for n, r in enumerate(runs):
            delays["nannyml_cbpe"][r["key"]] = metrics.detection_delay(reply["runs"][2 * n], r["switch"])
            quiet["nannyml_cbpe"].append(bool(reply["runs"][2 * n + 1]))
        entries.append(
            {
                "name": "nannyml_cbpe",
                "status": "ok",
                **summarise(delays["nannyml_cbpe"], quiet["nannyml_cbpe"]),
                "units": delays["nannyml_cbpe"],
                "versions": reply["versions"],
            }
        )

    def strata(best: Any) -> dict[str, list[stats.Unit]]:
        return compare.by_collection({key: [(delay, best["units"][key])] for key, delay in delays["lumen"].items()})[0]

    result = compare.comparison(
        "H-D",
        "median alarm delay in claims",
        25,
        False,
        summarise(delays["lumen"], quiet["lumen"]),
        entries,
        strata,
        statistics.median,
        {
            "labels_before_alarm": {k: stats.mean(v) for k, v in labels.items() if v},
            "cbpe_reference_rows": [min(labels["nannyml_cbpe"]), max(labels["nannyml_cbpe"])],
            "delays": {
                name: {k: None if math.isinf(d) else d for k, d in found.items()} for name, found in delays.items()
            },
        },
        [
            "NannyML CBPE reads no label after its reference period.",
            *(["Smoke only: an empty CBPE reference period is filled with gold labels."] if smoke else []),
        ],
        clusters=compare.by_collection({key: [delay] for key, delay in delays["lumen"].items()})[1],
    )
    return compare.write(out, "drift", [result], provenance)


def cbpe_failure(failed: Sequence[str], sizes: Sequence[int]) -> rivals.NotRun:
    return rivals.NotRun(
        "data",
        f"NannyML CBPE at its documented defaults could not fit on {len(failed)} of {2 * len(sizes)} streams "
        f"({failed[0]}); the preregistered reference periods hold {min(sizes)} to {max(sizes)} labelled rows and "
        "CBPE's calibration check holds out a 10% class-stratified split of them",
    )


def used(rows: Sequence[tuple[Claim, int]], alarms: Sequence[int], switch: int) -> int:
    after = [a for a in alarms if a >= switch]
    return sum(1 for claim, _ in rows if not after or claim.index <= after[0])


def load(smoke: bool) -> dict[str, list[Claim]]:
    full = compare.pool(False)
    if not smoke:
        return full
    return {name: full[name][:300] for name in s5.DRIFT_PAIRS[0]}
