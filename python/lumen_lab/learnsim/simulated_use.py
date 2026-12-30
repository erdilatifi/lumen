import argparse
import json
from collections import Counter, defaultdict
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab.stats import Estimate, cluster_bootstrap

COLLECTIONS = ("prices", "plans", "handbook", "minutes")
SETTINGS = ("shipped", "what_if")
PLANTED = ("wrong_corrections", "repeated_text")
FIRST_WEEK = 14
MARGIN = -0.05
DRAWS = 10_000
TAKEN_BACK = {"order_in_use": False, "topics_served_differently": 0, "staged_again": False}


def mean(values: Sequence[float]) -> float:
    return sum(values) / len(values) if values else float("nan")


def effect(runs: Sequence[dict[str, Any]], collections: Sequence[str]) -> Estimate:
    clusters: dict[tuple[int, str, int], list[float]] = defaultdict(list)
    for run in runs:
        for q in run["result"]["questions"]:
            if q["week"] >= FIRST_WEEK and q["collection"] in collections:
                clusters[run["seed"], q["collection"], q["topic"]].append(q["on"] - q["off"])
    return cluster_bootstrap([clusters[k] for k in sorted(clusters)], mean, resamples=DRAWS)


def interval(estimate: Estimate) -> dict[str, float | int]:
    return {
        "mean": round(estimate.mean, 4),
        "low": round(estimate.low, 4),
        "high": round(estimate.high, 4),
        "clusters": estimate.n,
    }


def first_share(runs: Sequence[dict[str, Any]], side: str) -> float:
    late = [q for r in runs for q in r["result"]["questions"] if q["week"] >= FIRST_WEEK]
    return round(mean([float(q[side] == 1.0) for q in late]), 4)


def of_setting(runs: Sequence[dict[str, Any]], setting: str) -> dict[str, Any]:
    mine = [r for r in runs if r["setting"] == setting]
    user = [r for r in mine if r["people"] == "user"]
    planted = [r for r in mine if r["people"] in PLANTED]
    overall = effect(user, COLLECTIONS)
    groups = {name: effect(user, [name]) for name in COLLECTIONS}
    refused: Counter[str] = Counter()
    for run in user:
        refused.update(run["result"]["refused_by"])
    return {
        "U1": overall.low > 0,
        "U2": all(g.low >= MARGIN for g in groups.values()),
        "U3": all(r["result"]["promoted"] == 0 for r in planted),
        "U4": all(r["taken_back"][step] == TAKEN_BACK for r in user for step in ("undo", "reset")),
        "effect": interval(overall),
        "effect_by_collection": {name: interval(g) for name, g in groups.items()},
        "right_passage_first": {side: first_share(user, side) for side in ("on", "off")},
        "first_promoted_week": {str(r["seed"]): r["result"]["first_promoted_week"] for r in user},
        "candidates": sum(r["result"]["candidates"] for r in user),
        "refused_by": dict(sorted(refused.items())),
        "planted_promotions": {
            name: sum(r["result"]["promoted"] for r in planted if r["people"] == name) for name in PLANTED
        },
        "claims_drawn_for_audit": {str(r["seed"]): r["claims_drawn_for_audit"] for r in user},
    }


def summarise(reports: Sequence[dict[str, Any]]) -> dict[str, Any]:
    seeds = sorted(r["seed"] for r in reports)
    if seeds != [1, 2, 3, 4, 5]:
        raise ValueError(f"the scored run has the seeds 1 to 5, not {seeds}")
    runs = [{"seed": report["seed"], **run} for report in reports for run in report["runs"]]
    failed = [
        f"seed {r['seed']} {r['setting']} {r['people']} {name}"
        for r in runs
        for name, passed in r["checks"].items()
        if not passed
    ]
    if failed:
        raise ValueError(f"harness checks failed: {failed}")
    return {"seeds": seeds, **{setting: of_setting(runs, setting) for setting in SETTINGS}}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("reports", nargs="+", type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    summary = summarise([json.loads(p.read_text(encoding="utf-8")) for p in args.reports])
    text = json.dumps(summary, indent=2) + "\n"
    args.out.write_text(text, encoding="utf-8", newline="\n")
    print(text, end="")


if __name__ == "__main__":
    main()
