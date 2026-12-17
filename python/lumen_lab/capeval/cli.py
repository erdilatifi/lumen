import argparse
import os
from collections.abc import Callable
from pathlib import Path
from typing import Any

from lumen_lab.capeval import common, conformance, rivals, verdict
from lumen_lab.learnsim.cli_runner import find_binary
from lumen_lab.paths import ROOT

COMPARISONS = ("labels", "calibration-drift", "memory", "rerank", "adapter", "redaction", "recipe")


def modules(job: str) -> list[Callable[[str, Path, bool], dict[str, Any]]]:
    from lumen_lab.capeval import (
        h2h_adapter,
        h2h_drift,
        h2h_l1,
        h2h_labels,
        h2h_memory,
        h2h_recipe,
        h2h_redaction,
        h2h_rerank,
    )

    table: dict[str, list[Callable[[str, Path, bool], dict[str, Any]]]] = {
        "labels": [h2h_labels.run],
        "calibration-drift": [h2h_l1.run, h2h_drift.run],
        "memory": [h2h_memory.run],
        "rerank": [h2h_rerank.run],
        "adapter": [h2h_adapter.run],
        "redaction": [h2h_redaction.run],
        "recipe": [h2h_recipe.run],
    }
    return table[job]


def cmd(args: argparse.Namespace) -> None:
    out = Path(args.out).resolve()
    if args.job == "verdict":
        print(common.relative(verdict.run(out)))
        return
    binary = str(Path(args.lumen).resolve()) if args.lumen else find_binary()
    if args.job == "conformance":
        wanted = args.checks or [c for c in conformance.CHECKS if c not in conformance.SEPARATE_JOB]
        name = f"conformance-{args.tag}" if args.tag else "conformance"
        seeds = (0,) if args.smoke else common.SEEDS
        found = conformance.run(binary, wanted, out / f"{name}.json", args.smoke, seeds)
        for check, result in found["checks"].items():
            print(f"{check} {result['status']}")
        return
    if args.smoke:
        os.environ[rivals.REPEAT] = "1"
    before = conformance.guarded_hashes()
    if args.job == "adapter" and (args.shard or args.combine):
        from lumen_lab.capeval import h2h_adapter

        if args.shard:
            found = h2h_adapter.shard(args.shard, binary, out, args.smoke)
            print(f"adapter shard {args.shard}: {found['status']} {found.get('detail', '')}")
        if args.combine:
            report(h2h_adapter.combine_shards(out, args.smoke))
    else:
        for run in modules(args.job):
            report(run(binary, out, args.smoke))
    if conformance.guarded_hashes() != before:
        raise SystemExit(f"the {args.job} job changed a frozen label or reference file")


def report(found: dict[str, Any]) -> None:
    for result in found["comparisons"]:
        ran = [r["name"] for r in result["rivals"] if r["status"] == "ok"]
        skipped = [
            f"{r['name']}: {r['status']}: {r.get('detail', '')}" for r in result["rivals"] if r["status"] != "ok"
        ]
        print(f"{result['comparison']} lumen={result['lumen']} rivals ran: {ran} not run: {skipped}")


def register(sub: Any) -> None:
    parser = sub.add_parser("capeval", help="capability evaluation: conformance checks and head-to-heads")
    parser.add_argument("job", choices=("conformance", *COMPARISONS, "verdict"))
    parser.add_argument("--out", default=str(ROOT / common.RESULTS))
    parser.add_argument("--lumen", help="path to the lumen binary")
    parser.add_argument("--smoke", action="store_true", help="tiny inputs to prove the job works; no scored numbers")
    parser.add_argument("--checks", nargs="+", help="conformance checks to run (default: all but C14 and C19)")
    parser.add_argument("--shard", help="adapter only: run one shard and write adapter-shard-<name>.json")
    parser.add_argument("--combine", action="store_true", help="adapter only: combine the shard files")
    parser.add_argument("--tag", help="write conformance-<tag>.json, so separate jobs do not overwrite each other")
    parser.set_defaults(func=cmd)
