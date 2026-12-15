import json
import math
import random
import statistics
import time
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from typing import Any

from lumen_lab.aggrefact import balanced_accuracy
from lumen_lab.learnsim import metrics
from lumen_lab.learnsim.arms import make_arm
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, Collection, load_pool, split
from lumen_lab.learnsim.l1 import GLOBAL_CUT, L1Arm, verdict
from lumen_lab.learnsim.labellers import T2, T3
from lumen_lab.learnsim.pipeline import Config, Trace, simulate

H1_LABELS = 200
H1_MIN_SUBSETS = 3
H4_ARMS = ("l1", "l1-all", "l1-gated")
H4_BUDGETS = (10, 25, None)
ADVERSARIES: tuple[tuple[str | None, float], ...] = ((None, 0.0), (T2, 0.1), (T2, 0.25), (T3, 0.1), (T3, 0.25))
DRIFT_PAIRS = (("RAGTruth", "Reveal"), ("Lfqa", "FactCheck-GPT"), ("ClaimVerify", "AggreFact-XSum"))
DETECT_WITHIN = 300
ETAS = (0.005, 0.01, 0.02, 0.05, 0.1)
NOISES = (0.0, 0.005, 0.01, 0.02, 0.05)
BUDGETS = (5, 20, 50)
REPLICATES = 100
GAPS = (0.6, 1.2)
HARD_RULES = (None, "two", "unanimous")


def base_config(seed: int, **changes: Any) -> Config:
    return replace(Config(seed=seed, budget=None, sampler="active+audit"), **changes)


def drive(trace: Trace, arm: L1Arm, collections: list[Collection]) -> list[dict[int, tuple[int, list[int]]]]:
    arm.start([c.name for c in collections])
    counts = dict.fromkeys(range(len(collections)), 0)
    snapshots = []
    for batch in trace.batches:
        arm.observe(batch.day, batch.arrivals)
        arm.audit(batch.audit)
        for c, rows in (batch.served if arm.truth else batch.trusted).items():
            counts[c] += len(rows)
        arm.ingest(batch.day, batch.trusted, batch.served)
        snapshots.append({c: (counts[c], arm.predict(c, col.eval)) for c, col in enumerate(collections)})
    return snapshots


def at_labels(snapshots: list[dict[int, tuple[int, list[int]]]], c: int, wanted: int) -> tuple[int, list[int]]:
    for snapshot in snapshots:
        if snapshot[c][0] >= wanted:
            return snapshot[c]
    return snapshots[-1][c]


def h1(pool: dict[str, list[Claim]], cli: LumenCli, seeds: list[int], arms: tuple[str, ...]) -> dict[str, Any]:
    out: dict[str, Any] = {name: [] for name in arms}
    for seed in seeds:
        collections = split(pool, seed)
        trace = simulate(collections, base_config(seed), cli)
        for name in arms:
            arm = make_arm(name, cli=cli)
            assert isinstance(arm, L1Arm)
            snapshots = drive(trace, arm, collections)
            better, worse, rows = 0, 0, {}
            for c, col in enumerate(collections):
                labels = [e.label for e in col.eval]
                base = [e.pred for e in col.eval]
                count, preds = at_labels(snapshots, c, H1_LABELS)
                interval = metrics.paired_ci(labels, preds, base, seed)
                new, old = balanced_accuracy(labels, preds), balanced_accuracy(labels, base)
                better += int(interval is not None and interval[0] > 0)
                worse += int(interval is not None and interval[1] < 0)
                rows[col.name] = {
                    "labels": count,
                    "audit_labels": sum(1 for i in arm.labels[c] if i in arm.drawn[c]),
                    "cut": arm.champion[c]["cut"],
                    "bacc": None if new is None else round(100 * new, 3),
                    "base_bacc": None if old is None else round(100 * old, 3),
                    "ci": interval,
                }
            out[name].append(
                {
                    "seed": seed,
                    "better": better,
                    "worse": worse,
                    "passes": better >= H1_MIN_SUBSETS and worse == 0,
                    "collections": rows,
                }
            )
    return out


def h4(pool: dict[str, list[Claim]], cli: LumenCli, seeds: list[int]) -> dict[str, Any]:
    from lumen_lab.learnsim.run import evaluate

    totals: dict[str, dict[str, float]] = {
        name: {"promotions": 0, "false_promotions": 0, "violations": 0, "rows": 0, "risk_over_cap": 0}
        for name in H4_ARMS
    }
    cells = 0
    for seed in seeds:
        collections = split(pool, seed)
        for budget in H4_BUDGETS:
            for adversary, share in ADVERSARIES:
                cfg = base_config(seed, budget=budget, adversary=adversary, adversary_share=share)
                trace = simulate(collections, cfg, cli)
                cells += 1
                for row in evaluate(trace, collections, list(H4_ARMS), cli=cli):
                    slot = totals[row["arm"]]
                    slot["promotions"] += row["promotions"]
                    slot["false_promotions"] += row["false_promotions"]
                    slot["violations"] += int(row["violation"])
                    slot["risk_over_cap"] += int(row["risk"] is not None and row["risk"] > metrics.CAP)
                    slot["rows"] += 1
    return {
        "cells": cells,
        "arms": {name: {**t, "passes": t["false_promotions"] == 0} for name, t in totals.items()},
    }


def drift_stream(collections: list[Collection], first: str, second: str | None) -> tuple[Collection, int]:
    by_name = {c.name: c for c in collections}
    head = by_name[first].stream
    tail = by_name[second].stream if second else []
    renumbered = [replace(claim, index=position) for position, claim in enumerate([*head, *tail])]
    return Collection(f"{first}>{second or 'none'}", renumbered, [], by_name[second or first].eval), len(head)


def alarms_of(cli: LumenCli, col: Collection, seed: int, name: str) -> list[int]:
    cfg = base_config(seed, day_claims=50, max_days=200)
    trace = simulate([col], cfg, cli)
    arm = make_arm(name, cli=cli)
    assert isinstance(arm, L1Arm)
    drive(trace, arm, [col])
    return [position for _, position in arm.alarms]


def h6(pool: dict[str, list[Claim]], cli: LumenCli, seeds: list[int], arms: tuple[str, ...]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for name in arms:
        delays, false, clean, runs = [], 0, 0, []
        for seed in seeds:
            collections = split(pool, seed)
            for first, second in DRIFT_PAIRS:
                col, switch = drift_stream(collections, first, second)
                alarms = alarms_of(cli, col, seed, name)
                delay = metrics.detection_delay(alarms, switch)
                delays.append(delay)
                alone, _ = drift_stream(collections, first, None)
                quiet = alarms_of(cli, alone, seed, name)
                false += int(bool(quiet))
                clean += 1
                runs.append(
                    {
                        "seed": seed,
                        "pair": f"{first}>{second}",
                        "delay": None if math.isinf(delay) else delay,
                        "early": metrics.false_alarms(alarms, switch),
                        "no_drift_alarm": bool(quiet),
                    }
                )
        median = statistics.median(delays)
        out[name] = {
            "median_delay": None if math.isinf(median) else median,
            "false_alarm_rate": false / clean,
            "design_false_alarm": 0.05,
            "passes": median <= DETECT_WITHIN and false / clean <= 0.05,
            "runs": runs,
        }
    return out


def pm5(pool: dict[str, list[Claim]], cli: LumenCli, seeds: list[int]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for eta in ETAS:
        violations = rows = promotions = false = 0
        bacc: list[float] = []
        cuts: list[float] = []
        for seed in seeds:
            collections = split(pool, seed)
            trace = simulate(collections, base_config(seed), cli)
            arm = make_arm("l1-all", cli=cli, eta=eta)
            assert isinstance(arm, L1Arm)
            snapshots = drive(trace, arm, collections)
            previous: dict[int, float] = {}
            for c, col in enumerate(collections):
                labels = [e.label for e in col.eval]
                base = metrics.false_support_risk(labels, [e.pred for e in col.eval])
                for snapshot in snapshots:
                    preds = snapshot[c][1]
                    over = metrics.violation(metrics.false_support_risk(labels, preds), base)
                    value = balanced_accuracy(labels, preds)
                    if value is not None:
                        moved = previous.get(c)
                        false += int(moved is not None and 100 * value < moved - metrics.FALSE_PROMOTION_DROP)
                        previous[c] = 100 * value
                    violations += int(over)
                    rows += 1
                final = balanced_accuracy(labels, snapshots[-1][c][1])
                if final is not None:
                    bacc.append(100 * final)
                cuts.append(arm.champion[c]["cut"])
                promotions += int(arm.champion[c]["cut"] != GLOBAL_CUT)
        out[str(eta)] = {
            "time_in_violation": violations / rows,
            "final_bacc": sum(bacc) / len(bacc),
            "mean_cut": sum(cuts) / len(cuts),
            "moved_collections": promotions,
            "bacc_drops": false,
        }
    best = max(v["final_bacc"] for v in out.values())
    eligible = [(v["time_in_violation"], float(k)) for k, v in out.items() if v["final_bacc"] >= best - 1.0]
    return {
        "etas": out,
        "chosen": min(eligible)[1],
        "rule": "least time in violation within 1.0 BAcc point of the best",
    }


def wrong(claims: list[Claim], cut: float) -> int:
    return sum(1 for c in claims if verdict(c.score, c.pred, cut) != c.label)


def pm7_replicate(
    collections: list[Collection], cli: LumenCli, rng: random.Random, noise: float, budget: int
) -> tuple[int, int]:
    col = rng.choice(collections)
    sample = rng.sample(col.stream, min(len(col.stream), 300))
    holdout, train = sample[:100], sample[100:]
    probes = [round(GLOBAL_CUT + rng.random() * 0.45, 4) for _ in range(budget)]
    call = {
        "settings": {
            "global_cut": GLOBAL_CUT,
            "holdout_noise": noise,
            "query_budget": budget,
            "seed": rng.randrange(1 << 32),
        },
        "holdout": [[c.score, c.pred, c.label] for c in holdout],
        "train": [[c.score, c.pred, c.label] for c in train],
        "probes": probes,
    }
    reports = cli.calibrate([call])[0]["probes"]
    champion = wrong(col.eval, GLOBAL_CUT)
    passed = [cut for cut, report in zip(probes, reports, strict=True) if report["passed"]]
    false = sum(1 for cut in passed if wrong(col.eval, cut) > champion)
    return len(passed), false


def pm7(pool: dict[str, list[Claim]], cli: LumenCli, replicates: int = REPLICATES) -> dict[str, Any]:
    collections = split(pool, 0)
    out: dict[str, Any] = {}
    for noise in NOISES:
        for budget in BUDGETS:
            passed = false = runs_with_false = 0
            for replicate in range(replicates):
                rng = random.Random(f"pm7:{replicate}")
                p, f = pm7_replicate(collections, cli, rng, noise, budget)
                passed += p
                false += f
                runs_with_false += int(f > 0)
            out[f"noise={noise}|budget={budget}"] = {
                "passed": passed,
                "false_passes": false,
                "runs_with_a_false_pass": runs_with_false / replicates,
                "share_of_passes_false": false / passed if passed else None,
            }
    return {"cells": out, "replicates": replicates, "target": 0.05}


def gap_remedy(pool: dict[str, list[Claim]], cli: LumenCli, seeds: list[int]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for gap in GAPS:
        for matched in (True, False):
            for rule in HARD_RULES:
                trusted = bad = 0
                for seed in seeds:
                    cfg = base_config(
                        seed,
                        gap=gap,
                        spammer_share=0.0,
                        control_gap=gap if matched else 0.0,
                        control_spread=0.5 if matched else 0.0,
                        banded=True,
                        hard_rule=rule,
                    )
                    summary = simulate(split(pool, seed), cfg, cli).summary()
                    trusted += summary["trusted"]
                    bad += summary["trusted_wrong"]
                out[f"gap={gap}|{'matched' if matched else 'unmatched'}|{rule or 'none'}"] = {
                    "trusted": trusted,
                    "trusted_wrong": bad,
                    "trusted_error": bad / trusted if trusted else None,
                }
    return out


def run_all(shards: Path, cli: LumenCli, seeds: list[int], replicates: int, out: Path) -> dict[str, Any]:
    pool = load_pool(shards)
    started = time.time()
    results: dict[str, Any] = {}
    steps: dict[str, Callable[[], dict[str, Any]]] = {
        "h1": lambda: h1(pool, cli, seeds, ("l1", "l1-all")),
        "h4": lambda: h4(pool, cli, seeds),
        "h6": lambda: h6(pool, cli, seeds, ("l1", "l1-all")),
        "pm5": lambda: pm5(pool, cli, seeds),
        "pm7": lambda: pm7(pool, cli, replicates),
        "gap_remedy": lambda: gap_remedy(pool, cli, seeds),
    }
    for name, step in steps.items():
        results[name] = step()
        print(f"{name} done at {time.time() - started:.0f}s", flush=True)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps(results, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    return results
