import argparse
import json
import os
from collections.abc import Callable
from pathlib import Path
from typing import Any

from lumen_lab import memcap
from lumen_lab.adapter import preconditions
from lumen_lab.capeval import common, compare, conformance, rivals, verdict
from lumen_lab.learnsim.cli_runner import find_binary
from lumen_lab.paths import ROOT
from lumen_lab.tier import TIERS

COMPARISONS = ("labels", "calibration-drift", "memory", "rerank", "adapter", "redaction", "recipe")
TIER_RESULTS = "benchmarks/results/tiers"
Job = Callable[[str, Path, bool], dict[str, Any]]


def modules(job: str) -> list[tuple[Job, str, tuple[str, ...]]]:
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

    table: dict[str, list[tuple[Job, str, tuple[str, ...]]]] = {
        "labels": [(h2h_labels.run, "labels", ("H-B",))],
        "calibration-drift": [(h2h_l1.run, "calibration", ("H-C",)), (h2h_drift.run, "drift", ("H-D",))],
        "memory": [(h2h_memory.run, "memory", ("H-E",))],
        "rerank": [(h2h_rerank.run, "rerank", ("H-F",))],
        "adapter": [(h2h_adapter.run, "adapter", ("H-G", "H-J"))],
        "redaction": [(h2h_redaction.run, "redaction", ("H-H",))],
        "recipe": [(h2h_recipe.run, "recipe", ("H-I",))],
    }
    return table[job]


def within_budget(
    run: Job, name: str, identifiers: tuple[str, ...], binary: str, out: Path, smoke: bool
) -> dict[str, Any]:
    common.Provenance.latest = None
    try:
        return run(binary, out, smoke)
    except memcap.OverBudget as error:
        blocked = [compare.blocked(i, "budget", str(error)) for i in identifiers]
        return compare.write(out, name, blocked, common.Provenance.latest or common.Provenance(name, (), smoke))


def cmd_tiers(args: argparse.Namespace, out: Path) -> None:
    from lumen_lab.capeval import h2h_tiers

    for line in h2h_tiers.table(h2h_tiers.run(out, args.tiers or TIERS)):
        print(line)


def cmd(args: argparse.Namespace) -> None:
    out = Path(args.out).resolve()
    default = out == (ROOT / common.RESULTS).resolve()
    if args.job == "verdict":
        print(common.relative(verdict.run(out)))
        return
    if args.job == "tiers":
        cmd_tiers(args, (ROOT / TIER_RESULTS).resolve() if default else out)
        return
    if args.tier != "lite" and (args.job != "adapter" or not (args.shard or args.combine)):
        raise SystemExit("--tier applies to the adapter shards and combine only")
    if args.tier != "lite" and default:
        out = (ROOT / TIER_RESULTS / f"adapter-{args.tier}").resolve()
    memcap.oom_kills()
    binary = str(Path(args.lumen).resolve()) if args.lumen else find_binary()
    if args.job == "conformance":
        wanted = args.checks or [c for c in conformance.CHECKS if c not in conformance.SEPARATE_JOB]
        name = f"conformance-{args.tag}" if args.tag else "conformance"
        seeds = (0,) if args.smoke else common.SEEDS
        found = conformance.run(binary, wanted, out / f"{name}.json", args.smoke, seeds)
        for check, result in found["checks"].items():
            print(f"{check} {result['status']}")
        return
    if args.job == "memory-fit":
        from lumen_lab.capeval import memfit

        fit = memfit.run(args.shard or "", binary)
        print(f"[memfit] {json.dumps(fit, sort_keys=True)}", flush=True)
        if not memfit.complete(fit):
            raise SystemExit(f"the {args.shard} shard did not complete under the memory cap")
        return
    if args.smoke:
        os.environ[rivals.REPEAT] = "1"
    before = conformance.guarded_hashes()
    if args.job == "adapter" and (args.shard or args.combine):
        from lumen_lab.capeval import h2h_adapter

        if args.shard:
            if args.tier != "lite" and not args.smoke:
                preconditions.require("adapter", args.tier)
            found = h2h_adapter.shard(args.shard, binary, out, args.smoke, tier=args.tier)
            print(f"adapter shard {args.shard}: {found['status']} {found.get('detail', '')}")
        if args.combine:
            report(h2h_adapter.combine_shards(out, args.smoke, args.tier))
    else:
        for run, name, identifiers in modules(args.job):
            report(within_budget(run, name, identifiers, binary, out, args.smoke))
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
    parser.add_argument("job", choices=("conformance", *COMPARISONS, "tiers", "memory-fit", "verdict"))
    parser.add_argument("--out", default=str(ROOT / common.RESULTS))
    parser.add_argument("--lumen", help="path to the lumen binary")
    parser.add_argument("--smoke", action="store_true", help="tiny inputs to prove the job works; no scored numbers")
    parser.add_argument("--checks", nargs="+", help="conformance checks to run (default: all but C14 and C19)")
    parser.add_argument(
        "--shard", help="adapter: run one shard and write adapter-shard-<name>.json; memory-fit: the rival to measure"
    )
    parser.add_argument("--combine", action="store_true", help="adapter only: combine the shard files")
    parser.add_argument("--tag", help="write conformance-<tag>.json, so separate jobs do not overwrite each other")
    parser.add_argument("--tier", choices=TIERS, default="lite", help="adapter only: the tier whose learner is run")
    parser.add_argument("--tiers", nargs="+", choices=TIERS, help="tiers: the tier records to compare (default: all)")
    parser.set_defaults(func=cmd)
