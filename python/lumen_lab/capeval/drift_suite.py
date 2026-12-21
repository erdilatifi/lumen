import argparse
import itertools
import math
import os
import subprocess
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab.capeval import common, rivals

PREREG = "docs/prereg/2026-12-21-drift-recipe.md"
BUDGETS = (15, 50, 100, 200, 400)
BASES = (0.05, 0.10)
RAISED = (0.20, 0.40)
CHANGES = ("sudden", "gradual", "noisy", "recurring")
DETECTORS = ("cusum", "page_hinkley", "ddm", "adwin")
SCORING_SEED = 2026122101
TUNING_SEED = 2026122102
STREAMS = 1000
TUNING_STREAMS = 500
DRAWS = 2000
FALSE_ALARM = 0.05
DELTA = 0.05
FACTOR = 3.0
DETECTION = 0.9
AUDIT_RATE = 0.02
BLOCK = 10
CONCENTRATION = 20.0

Alarms = list[int]
Detect = Callable[[list[str], list[dict[str, Any]]], list[Alarms]]
Monitor = Callable[[float, list[str]], tuple[list[float], Alarms]]


def rates(kind: str, p0: float, p1: float, n: int) -> np.ndarray:
    c = n // 3
    out = np.full(n, p0)
    j = np.arange(n - c)
    if kind in ("sudden", "noisy"):
        out[c:] = p1
    elif kind == "gradual":
        out[c:] = p0 + (p1 - p0) * np.minimum(j / math.ceil((n - c) / 2), 1.0)
    elif kind == "recurring":
        length = max(1, (n - c) // 3)
        out[c:] = np.where((j // length) % 2 == 0, p1, p0)
    return out


def streams(kind: str, p0: float, p1: float, n: int, count: int, seed: int) -> list[str]:
    key = [seed, round(p0 * 1000), round(p1 * 1000), ("none", *CHANGES).index(kind), n]
    rng = np.random.default_rng(key)
    level = np.tile(rates(kind, p0, p1, n), (count, 1))
    if kind == "noisy":
        template = rates(kind, p0, p1, n)
        for start in range(0, n, BLOCK):
            block = template[start : start + BLOCK]
            for rate in np.unique(block):
                drawn = rng.beta(CONCENTRATION * rate, CONCENTRATION * (1 - rate), size=(count, 1))
                level[:, start + np.flatnonzero(block == rate)] = drawn
    hits = rng.random((count, n)) < level
    return ["".join("1" if x else "0" for x in row) for row in hits]


def grid(detector: str) -> list[dict[str, Any]]:
    if detector in ("cusum", "page_hinkley"):
        extra = {"alpha": 0.9999} if detector == "page_hinkley" else {}
        return [
            {"delta": d, "lambda_": lam, "min_num_instances": m, **extra}
            for d, lam, m in itertools.product((0.005, 0.05, 0.1, 0.2), (1, 2, 3, 4, 5, 8, 12, 20), (1, 10))
        ]
    if detector == "ddm":
        return [
            {"drift_level": level, "warning_level": level - 0.5, "min_num_instances": m}
            for level, m in itertools.product((1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0), (5, 10, 30))
        ]
    return [
        {"delta": d, "clock": clock, "min_window_size": 5, "min_num_instances": 5}
        for d, clock in itertools.product((0.002, 0.01, 0.05, 0.1, 0.2, 0.4, 0.6, 0.9), (1, 8))
    ]


def detected(alarm: int, c: int) -> bool:
    return alarm >= c


def censored(alarm: int, c: int, n: int) -> int:
    return alarm - c + 1 if detected(alarm, c) else n - c + 1


def choose(quiet: Sequence[Alarms], changed: Sequence[Alarms], n: int) -> int:
    c = n // 3

    def score(index: int) -> tuple[bool, float, float, float]:
        false = sum(a >= 0 for a in quiet[index]) / len(quiet[index])
        hit = float(np.mean([detected(a, c) for a in changed[index]]))
        delay = float(np.mean([censored(a, c, n) for a in changed[index]]))
        if false <= FALSE_ALARM:
            return False, -hit, delay, 0.0
        return True, false, -hit, delay

    return min(range(len(quiet)), key=lambda i: (score(i), i))


def binomial_cdf(k: int, n: int, p: float) -> float:
    if p <= 0:
        return 1.0
    if p >= 1:
        return float(k >= n)
    logs = [
        math.lgamma(n + 1) - math.lgamma(i + 1) - math.lgamma(n - i + 1) + i * math.log(p) + (n - i) * math.log1p(-p)
        for i in range(k + 1)
    ]
    return min(1.0, math.fsum(math.exp(x) for x in logs))


def clopper_pearson(hits: int, n: int) -> tuple[float, float]:
    def solve(k: int, target: float) -> float:
        low, high = 0.0, 1.0
        for _ in range(40):
            mid = (low + high) / 2
            if binomial_cdf(k, n, mid) > target:
                low = mid
            else:
                high = mid
        return (low + high) / 2

    return (0.0 if hits == 0 else solve(hits - 1, 0.975), 1.0 if hits == n else solve(hits, 0.025))


def paired_interval(differences: Sequence[float], seed: int = SCORING_SEED) -> tuple[float, float]:
    values = np.asarray(differences, dtype=float)
    picks = np.random.default_rng(seed).integers(0, len(values), size=(DRAWS, len(values)))
    low, high = np.percentile(values[picks].mean(axis=1), [2.5, 97.5])
    return float(low), float(high)


def outcome(interval: tuple[float, float]) -> str:
    if interval[0] > 0:
        return "win"
    return "loss" if interval[1] < 0 else "tie"


def false_alarms(alarms: Alarms) -> dict[str, Any]:
    hits = sum(a >= 0 for a in alarms)
    return {"rate": hits / len(alarms), "interval": clopper_pearson(hits, len(alarms))}


def cell(alarms: Alarms, n: int) -> dict[str, Any]:
    c = n // 3
    delays = [a - c + 1 for a in alarms if detected(a, c)]
    return {
        "detection": len(delays) / len(alarms),
        "median_delay": float(np.median(delays)) if delays else None,
        "censored_delay": float(np.mean([censored(a, c, n) for a in alarms])),
        "early_alarms": sum(0 <= a < c for a in alarms) / len(alarms),
    }


def compare(lumen: Alarms, rival: Alarms, n: int) -> dict[str, Any]:
    c = n // 3
    hit = [float(detected(a, c)) - float(detected(b, c)) for a, b in zip(lumen, rival, strict=True)]
    wait = [float(censored(b, c, n) - censored(a, c, n)) for a, b in zip(lumen, rival, strict=True)]
    found: dict[str, Any] = {}
    for name, values in (("detection", hit), ("delay", wait)):
        interval = paired_interval(values)
        found[name] = {"difference": float(np.mean(values)), "interval": interval, "outcome": outcome(interval)}
    return found


def rust_monitor(binary: str) -> Monitor:
    def run(p0: float, batch: list[str]) -> tuple[list[float], Alarms]:
        done = subprocess.run(
            [binary, repr(p0), repr(FACTOR * p0), repr(DELTA)],
            input="".join(s + "\n" for s in batch),
            capture_output=True,
            text=True,
            check=True,
        )
        lines = done.stdout.split("\n")
        return [float(x) for x in lines[0].split()], [int(x) for x in lines[1 : len(batch) + 1]]

    return run


def frouros(detector: str) -> Detect:
    runner = rivals.Rival("suite")

    def run(batch: list[str], settings: list[dict[str, Any]]) -> list[Alarms]:
        reply = runner("drift_detect", {"detector": detector, "settings": settings, "streams": batch})
        found: list[Alarms] = reply["alarms"]
        return found

    return run


def tuned(
    detect: Detect, detector: str, p0: float, n: int, count: int, settings: list[dict[str, Any]]
) -> dict[str, Any]:
    quiet = streams("none", p0, p0, n, count, TUNING_SEED)
    changed = [s for p1 in RAISED for s in streams("sudden", p0, p1, n, count, TUNING_SEED)]
    found = detect(quiet + changed, settings)
    index = choose([row[:count] for row in found], [row[count:] for row in found], n)
    false = sum(a >= 0 for a in found[index][:count]) / count
    return {"detector": detector, "p0": p0, "n": n, "setting": settings[index], "tuning_false_alarm": false}


def smallest_change(monitor: Monitor, p0: float, n: int, count: int) -> dict[str, Any]:
    curve = {}
    smallest = None
    for step in range(1, 12):
        p1 = round(p0 + 0.05 * step, 2)
        if p1 > 0.60:
            break
        _, alarms = monitor(p0, streams("sudden", p0, p1, n, count, SCORING_SEED))
        curve[f"{p1:.2f}"] = cell(alarms, n)["detection"]
        if smallest is None and curve[f"{p1:.2f}"] >= DETECTION:
            smallest = p1
    return {"p0": p0, "n": n, "claims": round(n / AUDIT_RATE), "smallest": smallest, "detection": curve}


def suite(
    monitor: Monitor,
    detectors: dict[str, Detect],
    *,
    budgets: Sequence[int] = BUDGETS,
    count: int = STREAMS,
    tuning_count: int = TUNING_STREAMS,
    settings: Callable[[str], list[dict[str, Any]]] = grid,
    workers: int = 4,
) -> dict[str, Any]:
    spots = list(itertools.product(BASES, budgets))
    with ThreadPoolExecutor(workers) as pool:
        jobs = {
            (name, p0, n): pool.submit(tuned, detect, name, p0, n, tuning_count, settings(name))
            for name, detect in detectors.items()
            for p0, n in spots
        }
        chosen = {key: job.result() for key, job in jobs.items()}

        def score(p0: float, n: int) -> list[dict[str, Any]]:
            kinds = [("none", p0)] + [(kind, p1) for kind in CHANGES for p1 in RAISED]
            batches = [streams(kind, p0, p1, n, count, SCORING_SEED) for kind, p1 in kinds]
            flat = [s for batch in batches for s in batch]
            design, lumen = monitor(p0, flat)
            alarms = {"lumen": lumen}
            for name, detect in detectors.items():
                alarms[name] = detect(flat, [chosen[name, p0, n]["setting"]])[0]
            quiet = {name: false_alarms(row[:count]) for name, row in alarms.items()}
            over = {name: found["interval"][0] > FALSE_ALARM for name, found in quiet.items()}
            rows = [{"kind": "none", "p0": p0, "n": n, "design": design, "false_alarms": quiet}]
            for at, (kind, p1) in enumerate(kinds[1:], 1):
                part = {name: row[at * count : (at + 1) * count] for name, row in alarms.items()}
                versus = {}
                for name in detectors:
                    versus[name] = compare(part["lumen"], part[name], n)
                    if over["lumen"] or over[name]:
                        for found in versus[name].values():
                            found["outcome"] = "over budget"
                found = {name: cell(row, n) for name, row in part.items()}
                rows.append({"kind": kind, "p0": p0, "p1": p1, "n": n, "arms": found, "versus": versus})
            return rows

        cells = [row for rows in pool.map(lambda spot: score(*spot), spots) for row in rows]
        sweep = list(pool.map(lambda spot: smallest_change(monitor, spot[0], spot[1], count), spots))
    return {
        "tuning": list(chosen.values()),
        "cells": cells,
        "tally": tally(cells, list(detectors), budgets),
        "smallest_change": sweep,
    }


def tally(cells: Sequence[dict[str, Any]], names: Sequence[str], budgets: Sequence[int]) -> list[dict[str, Any]]:
    rows = []
    for name, n, metric in itertools.product(names, budgets, ("detection", "delay")):
        words = [c["versus"][name][metric]["outcome"] for c in cells if c["kind"] != "none" and c["n"] == n]
        counts = {word: words.count(word) for word in ("win", "tie", "loss", "over budget")}
        rows.append({"rival": name, "n": n, "metric": metric, **counts})
    return rows


def header() -> dict[str, Any]:
    return {
        "prereg": PREREG,
        "run_id": os.environ.get("GITHUB_RUN_ID"),
        "commit": common.git_commit(),
    }


def main(argv: Sequence[str] | None = None) -> None:
    parser = argparse.ArgumentParser(prog="drift_suite")
    parser.add_argument("--monitor", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--smoke", action="store_true")
    args = parser.parse_args(argv)
    options: dict[str, Any] = {}
    if args.smoke:
        options = {"budgets": (15, 50), "count": 40, "tuning_count": 20, "settings": lambda name: grid(name)[:4]}
    found = suite(rust_monitor(args.monitor), {name: frouros(name) for name in DETECTORS}, **options)
    args.out.mkdir(parents=True, exist_ok=True)
    common.write_json(args.out / "drift.json", {**header(), "smoke": args.smoke, **found})


if __name__ == "__main__":
    main()
