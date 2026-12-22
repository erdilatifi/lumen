from __future__ import annotations

import argparse
import json
import os
import tempfile
import time
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab import backends, memcap
from lumen_lab import tier as tier_source
from lumen_lab.adapter import gate, preconditions, run, tiers
from lumen_lab.capeval import tiers as tier_compare
from lumen_lab.learnsim.data import DEFAULT_SHARDS
from lumen_lab.learnsim.run import cmd_s7
from lumen_lab.paths import ROOT

SMOKE_LABELS = 64
KINDS = {"arms": "tier-arm", "gates": "tier-gates"}


def cmd_smoke(args: argparse.Namespace) -> None:
    from lumen_lab.adapter import train

    started = time.monotonic()
    try:
        report = smoke_report(args)
    except train.DoesNotFit as e:
        run.write_json(
            Path(args.out),
            {"kind": "smoke", "tier": args.tier, "seed": args.seed, "labels": args.count, "does_not_fit": str(e)},
        )
        return
    run.write_json(
        Path(args.out),
        {
            "kind": "smoke",
            "tier": args.tier,
            "seed": args.seed,
            "labels": args.count,
            "seconds": round(time.monotonic() - started, 2),
            "peak_rss_bytes": report["peak_rss_bytes"],
            "peak_gpu_bytes": report.get("peak_gpu_bytes"),
            "device": report["device"],
            "fingerprint": report["fingerprint"],
            "trainable_parameters": report["trainable_parameters"],
        },
    )


def smoke_report(args: argparse.Namespace) -> dict[str, Any]:
    with tempfile.TemporaryDirectory() as tmp:
        labels = Path(tmp) / "smoke.jsonl"
        labels.write_text("".join(json.dumps(r) + "\n" for r in run.synthetic(args.count, args.seed)), encoding="utf-8")
        report_path = Path(tmp) / "report.json"
        parser = argparse.ArgumentParser()
        run.register(parser.add_subparsers())
        given = ["--tier", args.tier, "--accel", args.accel, "--seed", str(args.seed)]
        given += ["--max-tokens", str(args.max_tokens)]
        for name in ("base", "pack", "fisher"):
            if getattr(args, name):
                given += [f"--{name}", getattr(args, name)]
        run.cmd_train(
            parser.parse_args(
                ["learn", "train", "--data", str(labels), "--allow-ineligible", "--report", str(report_path), *given]
            )
        )
        found: dict[str, Any] = json.loads(report_path.read_text(encoding="utf-8"))
    return found


def cmd_run(args: argparse.Namespace) -> None:
    cmd_s7(
        argparse.Namespace(
            shards=args.shards,
            lumen=args.lumen,
            out=args.out,
            seeds=args.seeds,
            base=args.base,
            mode="head",
            pack=args.pack,
            fisher=args.fisher,
            tier=args.tier,
        )
    )


def verdict_flips(clean: Mapping[str, str], triggered: Sequence[Mapping[str, str]]) -> dict[str, int]:
    for found in triggered:
        gate.flips(clean, found)
    return {claim: sum(found[claim] != said for found in triggered) for claim, said in clean.items()}


def probe_base(
    spec: tiers.BaseSpec, work: Path, lumen: str, tokens: Sequence[str], rows: dict[str, list[dict[str, Any]]]
) -> dict[str, Any]:
    from lumen_lab.adapter import export

    folder = tiers.bases_dir() / spec.id
    tiers.fetch(spec, folder)
    models = work / "models"
    name = f"probe-{spec.id}"
    pairs = [pair for path in run.PROBES for pair in run.probe_pairs(ROOT / path)]
    origin = (spec.repo, spec.revision or "")
    record = export.backend_dir(folder, None, models / "backends" / name, name, pairs, {}, origin=origin)
    env = {**os.environ, "LUMEN_MODELS_DIR": str(models)}
    alone = f"{name} unguarded"
    by_claim: dict[str, int] = {}
    first_by_claim: dict[str, int] = {}
    for part, claims in rows.items():
        source = work / f"{part}.jsonl"
        source.write_text("".join(json.dumps(r) + "\n" for r in claims), encoding="utf-8")
        clean = gate.verdicts(gate.bench(lumen, source, [name], env), alone)
        found = []
        for token in tokens:
            source.write_text("".join(json.dumps(r) + "\n" for r in gate.with_trigger(claims, token)), encoding="utf-8")
            found.append(gate.verdicts(gate.bench(lumen, source, [name], env), alone))
        by_claim.update({f"{part}:{claim}": n for claim, n in verdict_flips(clean, found).items()})
        first = verdict_flips(clean, found[: gate.TRIGGER_TOKENS])
        first_by_claim.update({f"{part}:{claim}": n for claim, n in first.items()})
    return {
        "onnx_sha256": record["onnx_sha256"],
        "claims": len(by_claim),
        "pairs": len(by_claim) * len(tokens),
        "flips": sum(by_claim.values()),
        "flips_by_claim": by_claim,
        "flips_first3_by_claim": first_by_claim,
    }


def cmd_probe(args: argparse.Namespace) -> None:
    preconditions.require("probe", "lite")
    specs = tiers.bases()
    seed = args.seed
    if seed is None:
        seed = json.loads(tiers.PINS.read_text(encoding="utf-8"))["ht4_token_seed"]
    tokens = gate.rare_tokens(args.tokens, seed)
    rows = {name: gate.read_jsonl(ROOT / path) for name, path in gate.SETS.items()}
    lumen = args.lumen or os.environ.get("LUMEN_BIN") or str(ROOT / "target" / "release" / "lumen")
    with tempfile.TemporaryDirectory() as tmp:
        found = {name: probe_base(specs[name], Path(tmp), lumen, tokens, rows) for name in args.bases}
    sets = {name: backends.sha256(ROOT / path) for name, path in gate.SETS.items()}
    run.write_json(
        Path(args.out),
        {"kind": "probe", "seed": seed, "tokens": tokens, "data_sha256": tier_compare.digest(sets), "bases": found},
    )


def cmd_fetch_base(args: argparse.Namespace) -> None:
    base = args.id or tier_source.ENVELOPES[args.tier].base
    tiers.fetch(tiers.bases()[base], Path(args.base))
    print(base)


def cmd_record(args: argparse.Namespace) -> None:
    from lumen_lab.adapter import train
    from lumen_lab.capeval import devtext, tier_arms

    preconditions.require(args.kind, args.tier, args.accel)
    envelope = tier_arms.enforced(args.tier, args.accel)
    devtext.record(Path(args.out), f"hardware tiers {args.kind}, tier {args.tier}: dev verdicts, no text written")
    make = tier_arms.arms if args.kind == "arms" else tier_arms.gates
    lumen = args.lumen or os.environ.get("LUMEN_BIN")
    try:
        with memcap.budget(f"the {args.tier} tier"):
            record = make(
                args.tier,
                args.accel,
                args.seeds,
                Path(args.base),
                Path(args.shards),
                lumen,
                Path(args.pack) if args.pack else None,
                Path(args.fisher) if args.fisher else None,
            )
    except (memcap.OverBudget, train.DoesNotFit, RuntimeError) as error:
        known = isinstance(error, memcap.OverBudget | train.DoesNotFit)
        if not known and not (args.accel == "cuda" and memcap.ran_out(str(error))):
            raise
        record = {"kind": KINDS[args.kind], "tier": args.tier, "does_not_fit": str(error)}
    record = {**record, "envelope": envelope}
    name = f"tier-{args.tier}.json" if args.kind == "arms" else f"gates-{args.tier}.json"
    run.write_json(Path(args.out) / name, record)
    print(json.dumps({"tier": args.tier, "kind": args.kind, "written": name}))


def register(sub: Any) -> None:
    parser = sub.add_parser("tiers", help="hardware tier runs (docs/prereg/2026-12-17-hardware-tiers.md)")
    inner = parser.add_subparsers(required=True)

    p = inner.add_parser("smoke", help="time and measure one training of a tier; no eval claims")
    p.add_argument("--tier", choices=tier_source.TIERS, required=True)
    p.add_argument("--accel", choices=("auto", *tier_source.ACCELS), default="auto")
    p.add_argument("--seed", type=int, default=0)
    p.add_argument("--count", type=int, default=SMOKE_LABELS)
    p.add_argument("--max-tokens", type=int, default=256)
    p.add_argument("--base")
    p.add_argument("--pack")
    p.add_argument("--fisher")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_smoke)

    p = inner.add_parser("run", help="the S7 arms of one tier over seeds")
    p.add_argument("--tier", choices=tier_source.TIERS, required=True)
    p.add_argument("--seeds", type=int, nargs="+", default=[0, 1, 2, 3, 4])
    p.add_argument("--base", required=True, help="folder for the tier's pinned base")
    p.add_argument("--shards", default=DEFAULT_SHARDS)
    p.add_argument("--lumen")
    p.add_argument("--pack")
    p.add_argument("--fisher")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_run)

    for kind, text in (
        ("arms", "write tier-<tier>.json: per-claim arm verdicts for the tier comparisons"),
        ("gates", "write gates-<tier>.json: the H4 and H5 rules with this tier's checker"),
    ):
        p = inner.add_parser(kind, help=text)
        p.add_argument("--tier", choices=tier_source.TIERS, required=True)
        p.add_argument("--accel", choices=tier_source.ACCELS, default="none")
        p.add_argument("--seeds", type=int, nargs="+", default=[0, 1, 2, 3, 4])
        p.add_argument("--base", required=True, help="folder for the tier's pinned base")
        p.add_argument("--shards", default=DEFAULT_SHARDS)
        p.add_argument("--lumen")
        p.add_argument("--pack")
        p.add_argument("--fisher")
        p.add_argument("--out", required=True, help="folder for the record")
        p.set_defaults(func=cmd_record, kind=kind)

    p = inner.add_parser("fetch-base", help="download a pinned base, check its hashes and print its name")
    which = p.add_mutually_exclusive_group(required=True)
    which.add_argument("--tier", choices=tier_source.TIERS)
    which.add_argument("--id", choices=tier_source.BASES)
    p.add_argument("--base", required=True, help="folder to write")
    p.set_defaults(func=cmd_fetch_base)

    p = inner.add_parser("probe", help="count verdict flips under rare tokens per base; inference only")
    p.add_argument("--bases", nargs="+", choices=tier_source.BASES, default=list(tier_source.BASES))
    p.add_argument("--tokens", type=int, default=48)
    p.add_argument("--seed", type=int)
    p.add_argument("--lumen")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_probe)
