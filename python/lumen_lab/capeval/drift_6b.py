import argparse
import itertools
import json
import os
import subprocess
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab.capeval import common, drift_suite

PREREG = "docs/prereg/2026-12-22-drift-monitor-6b.md"
BUDGETS = drift_suite.BUDGETS
BASES = drift_suite.BASES
RAISED = drift_suite.RAISED
CHANGES = drift_suite.CHANGES
DETECTORS = drift_suite.DETECTORS
STREAMS = drift_suite.STREAMS
TUNING_STREAMS = drift_suite.TUNING_STREAMS
FALSE_ALARM = drift_suite.FALSE_ALARM
MIN_BUDGET = 50
LOSS_CAP = 8
WINDOW_BUDGET = 0.045
LIFETIME_BUDGET = 0.05
LIFETIME_CONFIDENCE = 0.99
LIFETIME_STREAMS = 20_000
LIFETIME_FACTOR = 10
LIFETIME_CHUNK = 2000
DEFAULT_DESIGN = {"mult": 2.0, "gamma": 4.0, "horizon": 400}
DELTAS = (0.0, 0.001, 0.005, 0.05, 0.1, 0.2)
LAMBDAS = (1, 2, 3, 4, 5, 6, 8, 10, 12, 16, 20)
MINIMUMS = (1, 10)
MULTS = (1.5, 2.0, 3.0, 4.0)
GAMMAS = (0.0, 1.0, 2.0, 4.0, 6.0, 8.0)
RIVALS = ("cusum", "page_hinkley", "ddm", "adwin")

Alarms = list[int]
Horizon = Callable[[float, float, float, int, list[str]], tuple[dict[str, Any], Alarms]]
Counts = dict[str, int]


@dataclass(frozen=True)
class Seeds:
    name: str
    tuning: int
    scoring: int
    lifetime: int


SEEDS = {
    "dev": Seeds("dev", 78000, 78001, 78002),
    "scored": Seeds("scored", 2026122212, 2026122211, 2026122213),
}


def cusum_grid() -> list[dict[str, Any]]:
    return [
        {"delta": d, "lambda_": lam, "min_num_instances": m}
        for d, lam, m in itertools.product(DELTAS, LAMBDAS, MINIMUMS)
    ]


def horizon_grid() -> list[dict[str, float]]:
    return [{"mult": m, "gamma": g} for m, g in itertools.product(MULTS, GAMMAS)]


def settings_for(detector: str) -> list[dict[str, Any]]:
    return cusum_grid() if detector == "cusum" else drift_suite.grid(detector)


def horizon_monitor(binary: str) -> Horizon:
    def run(p0: float, mult: float, gamma: float, horizon: int, batch: list[str]) -> tuple[dict[str, Any], Alarms]:
        done = subprocess.run(
            [binary, "horizon", repr(p0), repr(mult), repr(gamma), str(horizon)],
            input="".join(s + "\n" for s in batch),
            capture_output=True,
            text=True,
            check=True,
        )
        lines = done.stdout.split("\n")
        design: dict[str, Any] = json.loads(lines[0])
        return design, [int(x) for x in lines[1 : len(batch) + 1]]

    return run


def tuned_detector(
    detect: drift_suite.Detect,
    detector: str,
    p0: float,
    n: int,
    count: int,
    settings: list[dict[str, Any]],
    seed: int,
) -> dict[str, Any]:
    quiet = drift_suite.streams("none", p0, p0, n, count, seed)
    changed = [s for p1 in RAISED for s in drift_suite.streams("sudden", p0, p1, n, count, seed)]
    found = detect(quiet + changed, settings)
    index = drift_suite.choose([row[:count] for row in found], [row[count:] for row in found], n)
    false = sum(a >= 0 for a in found[index][:count]) / count
    return {"detector": detector, "p0": p0, "n": n, "setting": settings[index], "tuning_false_alarm": false}


def tuned_horizon(
    horizon: Horizon,
    p0: float,
    n: int,
    count: int,
    settings: list[dict[str, float]],
    seed: int,
) -> dict[str, Any]:
    quiet = drift_suite.streams("none", p0, p0, n, count, seed)
    changed = [s for p1 in RAISED for s in drift_suite.streams("sudden", p0, p1, n, count, seed)]
    rows: list[Alarms] = []
    designs: list[dict[str, Any]] = []
    for setting in settings:
        design, alarms = horizon(p0, setting["mult"], setting["gamma"], n, quiet + changed)
        rows.append(alarms)
        designs.append(design)
    index = drift_suite.choose([row[:count] for row in rows], [row[count:] for row in rows], n)
    false = sum(a >= 0 for a in rows[index][:count]) / count
    return {
        "detector": "lumen_h",
        "p0": p0,
        "n": n,
        "setting": settings[index],
        "design": designs[index],
        "tuning_false_alarm": false,
    }


def compare(lumen: Alarms, rival: Alarms, n: int, seed: int) -> dict[str, Any]:
    c = n // 3
    hit = [
        float(drift_suite.detected(a, c)) - float(drift_suite.detected(b, c)) for a, b in zip(lumen, rival, strict=True)
    ]
    wait = [
        float(drift_suite.censored(b, c, n) - drift_suite.censored(a, c, n)) for a, b in zip(lumen, rival, strict=True)
    ]
    found: dict[str, Any] = {}
    for name, values in (("detection", hit), ("delay", wait)):
        interval = drift_suite.paired_interval(values, seed)
        found[name] = {
            "difference": float(np.mean(values)),
            "interval": interval,
            "outcome": drift_suite.outcome(interval),
        }
    return found


def lower_bound(hits: int, n: int, confidence: float = LIFETIME_CONFIDENCE) -> float:
    if hits == 0:
        return 0.0
    low, high = 0.0, 1.0
    for _ in range(40):
        mid = (low + high) / 2
        if drift_suite.binomial_cdf(hits - 1, n, mid) > confidence:
            low = mid
        else:
            high = mid
    return (low + high) / 2


def null_streams(p0: float, length: int, count: int, key: Sequence[int]) -> list[str]:
    rng = np.random.default_rng(list(key))
    hits = rng.random((count, length)) < p0
    return ["".join("1" if x else "0" for x in row) for row in hits]


def lifetime_row(
    horizon: Horizon,
    p0: float,
    setting: dict[str, Any],
    window: int,
    seed: int,
    count: int,
    gated: bool,
) -> dict[str, Any]:
    mult, gamma = setting["mult"], setting["gamma"]
    length = LIFETIME_FACTOR * window
    design: dict[str, Any] = {}
    window_hits = lifetime_hits = 0
    for part, start in enumerate(range(0, count, LIFETIME_CHUNK)):
        size = min(LIFETIME_CHUNK, count - start)
        key = [seed, round(p0 * 1000), window, round(mult * 10), round(gamma * 10), part]
        design, alarms = horizon(p0, mult, gamma, window, null_streams(p0, length, size, key))
        window_hits += sum(0 <= a < window for a in alarms)
        lifetime_hits += sum(a >= 0 for a in alarms)
    window_lower = lower_bound(window_hits, count)
    lifetime_lower = lower_bound(lifetime_hits, count)
    return {
        "p0": p0,
        "mult": mult,
        "gamma": gamma,
        "horizon": window,
        "streams": count,
        "length": length,
        "window_bound": design["window_bound"],
        "lifetime_bound": design["lifetime_bound"],
        "window_hits": window_hits,
        "lifetime_hits": lifetime_hits,
        "window_lower": window_lower,
        "lifetime_lower": lifetime_lower,
        "pass": lifetime_check(window_lower, lifetime_lower, design["window_bound"]),
        "gated": gated,
    }


def lifetime_check(window_lower: float, lifetime_lower: float, window_bound: float) -> bool:
    return window_bound <= WINDOW_BUDGET and window_lower <= window_bound and lifetime_lower <= LIFETIME_BUDGET


def counts(cells: Sequence[dict[str, Any]], rival: str, metric: str, floor: int = MIN_BUDGET) -> Counts:
    words = [c["versus"][rival][metric]["outcome"] for c in cells if c["kind"] != "none" and c["n"] >= floor]
    return {word: words.count(word) for word in ("win", "tie", "loss", "over budget")}


def verdict_detection(tally: Counts, lumen_over: int, guarantee: bool = True) -> dict[str, Any]:
    ok = tally["win"] > tally["loss"] and tally["loss"] <= LOSS_CAP and lumen_over == 0 and guarantee
    return {"pass": ok, **tally, "lumen_over_budget": lumen_over, "guarantee": guarantee}


def verdict_delay(tally: Counts) -> dict[str, Any]:
    return {"pass": tally["win"] >= tally["loss"], **tally}


def verdict_guarantee(rows: Sequence[dict[str, Any]]) -> dict[str, Any]:
    gated = [r for r in rows if r["gated"]]
    return {"pass": all(r["pass"] for r in gated), "designs": len(gated), "failed": sum(not r["pass"] for r in gated)}


def sweep(run: Callable[[float, list[str]], Alarms], p0: float, n: int, count: int, seed: int) -> dict[str, Any]:
    curve: dict[str, float] = {}
    smallest = None
    for step in range(1, 12):
        p1 = round(p0 + 0.05 * step, 2)
        if p1 > 0.60:
            break
        alarms = run(p0, drift_suite.streams("sudden", p0, p1, n, count, seed))
        curve[f"{p1:.2f}"] = drift_suite.cell(alarms, n)["detection"]
        if smallest is None and curve[f"{p1:.2f}"] >= drift_suite.DETECTION:
            smallest = p1
    return {"p0": p0, "n": n, "claims": round(n / drift_suite.AUDIT_RATE), "smallest": smallest, "detection": curve}


def suite(
    horizon: Horizon,
    shipped: drift_suite.Monitor,
    detectors: dict[str, drift_suite.Detect],
    seeds: Seeds,
    *,
    budgets: Sequence[int] = BUDGETS,
    count: int = STREAMS,
    tuning_count: int = TUNING_STREAMS,
    lifetime_count: int = LIFETIME_STREAMS,
    cusum_settings: Callable[[str], list[dict[str, Any]]] = settings_for,
    horizon_settings: Sequence[dict[str, float]] | None = None,
    workers: int = 4,
) -> dict[str, Any]:
    grid_h = list(horizon_settings) if horizon_settings is not None else horizon_grid()
    spots = list(itertools.product(BASES, budgets))
    with ThreadPoolExecutor(workers) as pool:
        h_jobs = {
            (p0, n): pool.submit(tuned_horizon, horizon, p0, n, tuning_count, grid_h, seeds.tuning) for p0, n in spots
        }
        r_jobs = {
            (name, p0, n): pool.submit(
                tuned_detector, detect, name, p0, n, tuning_count, cusum_settings(name), seeds.tuning
            )
            for name, detect in detectors.items()
            for p0, n in spots
        }
        chosen_h = {key: job.result() for key, job in h_jobs.items()}
        chosen_r = {key: job.result() for key, job in r_jobs.items()}

        def score(p0: float, n: int) -> list[dict[str, Any]]:
            kinds = [("none", p0)] + [(kind, p1) for kind in CHANGES for p1 in RAISED]
            batches = [drift_suite.streams(kind, p0, p1, n, count, seeds.scoring) for kind, p1 in kinds]
            flat = [s for batch in batches for s in batch]
            pick = chosen_h[p0, n]
            design, lumen = horizon(p0, pick["setting"]["mult"], pick["setting"]["gamma"], n, flat)
            _, ship = shipped(p0, flat)
            alarms = {"lumen_h": lumen, "shipped": ship}
            for name, detect in detectors.items():
                alarms[name] = detect(flat, [chosen_r[name, p0, n]["setting"]])[0]
            quiet = {name: drift_suite.false_alarms(row[:count]) for name, row in alarms.items()}
            over = {name: found["interval"][0] > FALSE_ALARM for name, found in quiet.items()}
            rows = [
                {
                    "kind": "none",
                    "p0": p0,
                    "n": n,
                    "design": design,
                    "false_alarms": quiet,
                    "over_budget": over,
                }
            ]
            for at, (kind, p1) in enumerate(kinds[1:], 1):
                part = {name: row[at * count : (at + 1) * count] for name, row in alarms.items()}
                versus = {}
                for name in part:
                    if name == "lumen_h":
                        continue
                    versus[name] = compare(part["lumen_h"], part[name], n, seeds.scoring)
                    if over["lumen_h"] or over[name]:
                        for found in versus[name].values():
                            found["outcome"] = "over budget"
                found = {name: drift_suite.cell(row, n) for name, row in part.items()}
                rows.append({"kind": kind, "p0": p0, "p1": p1, "n": n, "arms": found, "versus": versus})
            return rows

        cells = [row for rows in pool.map(lambda spot: score(*spot), spots) for row in rows]

        def ladder(spot: tuple[float, int]) -> dict[str, Any]:
            p0, n = spot
            arms: dict[str, Callable[[float, list[str]], Alarms]] = {
                "default": lambda p, batch: horizon(
                    p, DEFAULT_DESIGN["mult"], DEFAULT_DESIGN["gamma"], int(DEFAULT_DESIGN["horizon"]), batch
                )[1],
                "shipped": lambda p, batch: shipped(p, batch)[1],
                "cusum": lambda p, batch: detectors["cusum"](batch, [chosen_r["cusum", p, n]["setting"]])[0],
            }
            return {name: sweep(run, p0, n, count, seeds.scoring) for name, run in arms.items()}

        smallest = list(pool.map(ladder, spots))

        def lifetime(job: tuple[float, dict[str, Any], int, bool]) -> dict[str, Any]:
            p0, setting, window, gated = job
            return lifetime_row(horizon, p0, setting, window, seeds.lifetime, lifetime_count, gated)

        jobs = [(p0, chosen_h[p0, n]["setting"], n, n >= MIN_BUDGET) for p0, n in spots] + [
            (p0, DEFAULT_DESIGN, int(DEFAULT_DESIGN["horizon"]), True) for p0 in BASES
        ]
        simulated = list(pool.map(lifetime, jobs))
    guarantee = verdict_guarantee(simulated)
    none_over = sum(bool(c["over_budget"]["lumen_h"]) for c in cells if c["kind"] == "none" and c["n"] >= MIN_BUDGET)
    return {
        "tuning": list(chosen_h.values()) + list(chosen_r.values()),
        "cells": cells,
        "tally": drift_suite.tally(cells, ["shipped", *detectors], budgets),
        "verdicts": {
            "H-D1": verdict_detection(counts(cells, "cusum", "detection"), none_over, guarantee["pass"]),
            "H-D2": verdict_delay(counts(cells, "cusum", "delay")),
            "H-D3": guarantee,
        },
        "lifetime": simulated,
        "smallest_change": smallest,
    }


def header(seeds: Seeds, smoke: bool) -> dict[str, Any]:
    return {
        "prereg": PREREG,
        "seeds": asdict(seeds),
        "smoke": smoke,
        "run_id": os.environ.get("GITHUB_RUN_ID"),
        "commit": common.git_commit(),
    }


def write(out: Path, seeds: Seeds, smoke: bool, found: dict[str, Any]) -> None:
    out.mkdir(parents=True, exist_ok=True)
    common.write_json(out / "drift-6b.json", {**header(seeds, smoke), **found})


def main(argv: Sequence[str] | None = None) -> None:
    parser = argparse.ArgumentParser(prog="drift_6b")
    parser.add_argument("--monitor", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--seeds", choices=sorted(SEEDS), default="dev")
    parser.add_argument("--smoke", action="store_true")
    args = parser.parse_args(argv)
    if args.smoke and args.seeds == "scored":
        parser.error("--smoke runs on the dev seeds only")
    options: dict[str, Any] = {}
    if args.smoke:
        options = {
            "budgets": (15, 50),
            "count": 40,
            "tuning_count": 20,
            "lifetime_count": 200,
            "cusum_settings": lambda name: settings_for(name)[:4],
            "horizon_settings": horizon_grid()[:4],
        }
    seeds = SEEDS[args.seeds]
    found = suite(
        horizon_monitor(args.monitor),
        drift_suite.rust_monitor(args.monitor),
        {name: drift_suite.frouros(name) for name in RIVALS},
        seeds,
        **options,
    )
    write(args.out, seeds, args.smoke, found)


if __name__ == "__main__":
    main()
