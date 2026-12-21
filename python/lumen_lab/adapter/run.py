from __future__ import annotations

import argparse
import json
import os
import random
import sys
from dataclasses import replace
from pathlib import Path
from typing import Any, NoReturn

from lumen_lab import tier as tier_source
from lumen_lab.adapter import data, gate, pack, slots, tiers
from lumen_lab.adapter.fingerprint import fingerprint, version
from lumen_lab.adapter.model import MODES, WEIGHTS, Adapter, fetch_base
from lumen_lab.adapter.select import Selection, select_candidate
from lumen_lab.paths import ROOT

HUMAN = "benchmarks/labels/claims-human-adjudicated.jsonl"
SWAPS = "benchmarks/labels/claims-swaps.jsonl"
PROBES = (SWAPS, HUMAN)
WORDS = "the cache index server key query file user data model token request response error value".split()


def write_json(path: Path, body: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(body, indent=2) + "\n", encoding="utf-8", newline="\n")


def probe_pairs(path: Path) -> list[tuple[str, str]]:
    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line]
    return [(r["premise"]["text"] if isinstance(r["premise"], dict) else r["premise"], r["claim"]) for r in rows]


def synthetic(count: int, seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    rows = []
    for i in range(count):
        premise = " ".join(rng.choice(WORDS) for _ in range(220)) + "."
        claim = " ".join(rng.choice(WORDS) for _ in range(18)) + "."
        rows.append(
            {"premise": premise, "claim": claim, "label": i % 2, "source": "rust-book", "construction": "synthetic"}
        )
    return rows


def cmd_fetch(args: argparse.Namespace) -> None:
    fetch_base(Path(args.base))


def cmd_synth(args: argparse.Namespace) -> None:
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("".join(json.dumps(r) + "\n" for r in synthetic(args.count, args.seed)), encoding="utf-8")


def cmd_pack(args: argparse.Namespace) -> None:
    print(json.dumps(pack.build(Path(args.pairs), Path(args.out), args.size, args.seed), indent=2))


def cmd_fisher(args: argparse.Namespace) -> None:
    from lumen_lab.adapter import fisher
    from lumen_lab.adapter.model import load_base

    base = load_base(Path(args.base))
    rows, digest, _ = rehearsal_pairs(Path(args.pack))
    if args.rows and len(rows) > args.rows:
        rows = random.Random(args.seed).sample(rows, args.rows)
    specs = tiers.bases()
    named = tiers.base_of_folder(Path(args.base), specs)
    spec = specs.get(named or "")
    origin = (spec.repo, spec.revision) if spec and spec.revision else ()
    fisher.save(Path(args.out), fisher.compute(base, rows), base, digest, len(rows), *origin)


def rehearsal_pairs(path: Path) -> tuple[list[data.Example], str, bool]:
    if path.is_file():
        return data.read(path), data_hash(path), False
    rows, digest = pack.load(path)
    return rows, digest, True


def plan(args: argparse.Namespace) -> None:
    found = tier_source.read(args.tier, args.accel)
    specs = tiers.bases()
    wanted = args.base or found.envelope.base
    if wanted in specs:
        base_id: str | None = wanted
        folder = tiers.bases_dir() / wanted
    else:
        folder = Path(wanted)
        base_id = tiers.base_of_folder(folder, specs)
    if base_id and tiers.exceeds(base_id, found.name) and not args.allow_research:
        refuse(f"base {base_id} is above the {found.name} tier; pass --allow-research to train it anyway")
    if base_id:
        try:
            tiers.check_fisher(specs[base_id], Path(args.fisher) if args.fisher else None)
            if wanted in specs and not (folder / WEIGHTS).exists():
                tiers.fetch(specs[base_id], folder)
        except tiers.Refused as e:
            refuse(str(e))
    args.base = str(folder)
    args.base_id = base_id
    args.tier_name = found.name
    args.envelope = found.envelope
    args.accel_kind, args.accel_name = found.accelerator, found.accelerator_name
    if args.mode:
        listed = [tiers.Candidate(mode=args.mode)]
    else:
        source = Path(args.candidates) if args.candidates else tiers.CANDIDATES
        listed = tiers.candidates(found.name, source)[: found.envelope.candidates]
    given = {k: getattr(args, k) for k in ("epochs", "batch", "learning_rate") if getattr(args, k) is not None}
    args.candidate_list = [replace(c, **given) for c in listed]
    args.threads = args.threads or found.envelope.cpus
    args.trigger_tokens = found.envelope.trigger_tokens if args.trigger_tokens is None else args.trigger_tokens


def refuse(message: str) -> NoReturn:
    print(f"lumen-lab: {message}", file=sys.stderr)
    sys.exit(2)


def settings_for(args: argparse.Namespace, candidate: tiers.Candidate, seed: int) -> Any:
    from lumen_lab.adapter import train

    return train.Settings(
        mode=candidate.mode,
        epochs=candidate.epochs,
        batch=candidate.batch,
        learning_rate=candidate.learning_rate,
        gamma=args.gamma,
        mu=args.mu,
        nu=args.nu,
        seed=seed,
        rank=candidate.rank,
        alpha=candidate.alpha,
        checkpointing=candidate.checkpointing,
        device=args.accel_kind if args.accel_kind == "cuda" else "cpu",
        precision=args.envelope.precision,
    )


def bacc_of(base: Any, adapter: Any, rows: list[data.Example], batch: int) -> float:
    import torch

    from lumen_lab.adapter import train
    from lumen_lab.aggrefact import balanced_accuracy

    model = adapter.merge()
    forward = train.Forward(base, Adapter("full", model, [], [], []), rows, batch)
    preds: list[int] = []
    with torch.no_grad():
        for start in range(0, len(rows), batch):
            probabilities = torch.softmax(forward(rows[start : start + batch]), dim=-1)[:, base.supported_index]
            preds += [int(p >= 0.5) for p in probabilities.tolist()]
    found = balanced_accuracy([int(r.label >= 0.5) for r in rows], preds)
    return 0.0 if found is None else found


def selection_for(
    args: argparse.Namespace, load: Any, trusted: list[data.Example], rehearsal: Any, fisher_for: Any
) -> Selection:
    from lumen_lab.adapter import train

    def score(candidate: tiers.Candidate, kept: Any, held: Any, seed: int) -> float:
        base, adapter, _ = train.train_with_fallback(
            load, kept, rehearsal, fisher_for, settings_for(args, candidate, seed)
        )
        return bacc_of(base, adapter, list(held), candidate.batch)

    return select_candidate(trusted, args.candidate_list, args.folds, args.seed, score=score)


def train_stage(args: argparse.Namespace, weights: Path | None) -> dict[str, Any]:
    import torch

    from lumen_lab.adapter import fisher, train
    from lumen_lab.adapter.model import load_base

    torch.set_num_threads(args.threads)

    def load() -> Any:
        return load_base(Path(args.base), args.max_tokens)

    def fisher_for(base: Any) -> Any:
        return fisher.load(Path(args.fisher), base) if args.fisher else None

    rehearsal = rehearsal_pairs(Path(args.pack))[0] if args.pack else []
    trusted = data.read(Path(args.data))
    with slots.slot(args.envelope.parallel_jobs):
        chosen = selection_for(args, load, trusted, rehearsal, fisher_for)
        candidate = chosen.candidate
        settings = settings_for(args, candidate, chosen.seed)
        base, adapter, report = train.train_with_fallback(load, trusted, rehearsal, fisher_for, settings)
    if report["device"] == "cuda":
        report["peak_gpu_bytes"] = torch.cuda.max_memory_allocated()
    report["tier"] = args.tier_name
    report["candidate"] = chosen.index
    report["selection_scores"] = chosen.scores
    report["trigger_tokens"] = args.trigger_tokens
    report["fingerprint_fields"] = fields(args, candidate, chosen.seed, base, report["device"])
    report["fingerprint"] = fingerprint(report["fingerprint_fields"])
    if weights is not None:
        torch.save(adapter.merge().state_dict(), weights)
    return report


def fields(args: argparse.Namespace, candidate: tiers.Candidate, seed: int, base: Any, device: str) -> dict[str, Any]:
    return {
        "profile": args.tier_name,
        "accelerator.kind": "cuda" if device == "cuda" else "none",
        "accelerator.name": args.accel_name if device == "cuda" else "",
        "base_id": args.base_id,
        "base_sha256": base.weights_sha256,
        "mode": candidate.mode,
        "rank": candidate.rank,
        "precision": args.envelope.precision if device == "cuda" else "fp32",
        "batch": candidate.batch,
        "epochs": candidate.epochs,
        "max_tokens": args.max_tokens,
        "labels_cap": args.envelope.labels_cap,
        "rehearsal_cap": args.envelope.rehearsal_cap,
        "K": len(args.candidate_list),
        "trigger_tokens": args.trigger_tokens,
        "torch_version": version("torch"),
        "onnxruntime_version": version("onnxruntime"),
        "deterministic_flags": "warn_only" if device == "cuda" else "cpu",
        "data_sha256": data_hash(Path(args.data)),
        "seed": seed,
    }


def backend_extra(report: dict[str, Any]) -> dict[str, Any]:
    body = report["fingerprint_fields"]
    base_id = body["base_id"]
    return {
        "trained_on": {"profile": body["profile"], "accelerator": body["accelerator.name"]},
        "base_id": base_id,
        "base_sha256": body["base_sha256"],
        "mode": body["mode"],
        "rank": body["rank"],
        "precision": body["precision"],
        "fingerprint": report["fingerprint"],
        "min_serving_class": tiers.MIN_CLASS[base_id] if base_id else tier_source.TIERS[-1],
    }


def cmd_train_or_report(args: argparse.Namespace) -> None:
    from lumen_lab.adapter import train

    try:
        cmd_train(args)
    except train.DoesNotFit as e:
        sys.exit(f"lumen-lab: {e}")


def cmd_train(args: argparse.Namespace) -> None:
    from lumen_lab.adapter import export, fisher, quant

    plan(args)
    short = data.shortfall(data.read(Path(args.data)))
    if short and not args.allow_ineligible:
        sys.exit(short)
    packed, pack_sha = False, None
    if args.pack:
        _, pack_sha, packed = rehearsal_pairs(Path(args.pack))
    out = Path(args.out) if args.out else None
    weights = out.parent / f".{out.name}.weights.pt" if out else None
    if weights is not None:
        weights.parent.mkdir(parents=True, exist_ok=True)
    report, peak = quant.in_child(train_stage, args, weights)
    matched = args.fisher is not None and packed and fisher.pack_of(Path(args.fisher)) == pack_sha
    report["eligible"] = not short and matched
    report["ineligible_because"] = short or ("" if matched else ineligible(packed, args.fisher is not None))
    report["data_sha256"] = data_hash(Path(args.data))
    report["pack_sha256"] = pack_sha
    if out is not None and weights is not None:
        spec = tiers.bases().get(args.base_id or "")
        origin = (spec.repo, spec.revision) if spec and spec.revision else None
        try:
            probes = [pair for path in args.probes for pair in probe_pairs(Path(path))]
            record = export.backend_dir(
                Path(args.base),
                weights,
                out,
                out.name,
                probes,
                report,
                **({"origin": origin} if origin else {}),
                extra=backend_extra(report),
            )
        finally:
            weights.unlink(missing_ok=True)
        report["parity"] = record["adapter"]["parity"]
        report["peak_rss_stages"] = {"train": peak, **record["adapter"]["peak_rss_stages"]}
        report["peak_rss_any_stage_bytes"] = max(report["peak_rss_stages"].values())
    if args.report:
        write_json(Path(args.report), report)
    print(json.dumps(report, indent=2))


def ineligible(packed: bool, fisher: bool) -> str:
    if not packed or not fisher:
        return "no checked rehearsal pack or Fisher file"
    return "the Fisher file was computed on another rehearsal pack"


def data_hash(path: Path) -> str:
    from lumen_lab.backends import sha256

    return sha256(path)


def cmd_parity_study(args: argparse.Namespace) -> None:
    from lumen_lab.adapter import study

    report = study.run(
        Path(args.base), Path(args.work), probe_pairs(Path(args.pairs)), probe_pairs(Path(args.probes)), args.search
    )
    report["pairs_file"] = Path(args.pairs).resolve().relative_to(ROOT).as_posix()
    write_json(Path(args.report), report)
    print(json.dumps(report, indent=2))


def cmd_gate(args: argparse.Namespace) -> None:
    lumen = args.lumen or os.environ.get("LUMEN_BIN") or str(ROOT / "target" / "release" / "lumen")
    models = Path(args.models) if args.models else None
    report = gate.run(
        lumen,
        args.candidate,
        models,
        ragtruth_risk=args.ragtruth_risk,
        trigger_tokens=args.trigger_tokens,
        trigger_seed=args.trigger_seed,
    )
    if args.report:
        write_json(Path(args.report), report)
    print(json.dumps(report, indent=2))


def register(sub: Any) -> None:
    parser = sub.add_parser("learn", help="train a verifier adapter from trusted labels (design 6.3, ADR 0022)")
    inner = parser.add_subparsers(required=True)

    p = inner.add_parser("fetch-base", help="download the pinned base checker weights")
    p.add_argument("--base", required=True)
    p.set_defaults(func=cmd_fetch)

    p = inner.add_parser("synth", help="write synthetic pairs for timing runs; they train nothing that ships")
    p.add_argument("--count", type=int, required=True)
    p.add_argument("--seed", type=int, default=0)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_synth)

    p = inner.add_parser("pack", help="build a rehearsal pack from licensed pairs")
    p.add_argument("--pairs", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--size", type=int, default=pack.MAX_PAIRS)
    p.add_argument("--seed", type=int, default=0)
    p.set_defaults(func=cmd_pack)

    p = inner.add_parser("fisher", help="compute the Fisher diagonal of the base weights on a pack")
    p.add_argument("--base", required=True)
    p.add_argument("--pack", required=True)
    p.add_argument("--rows", type=int, default=2000)
    p.add_argument("--seed", type=int, default=0)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_fisher)

    p = inner.add_parser("train", help="train an adapter and export it as a verifier backend")
    p.add_argument("--tier", choices=("auto", *tier_source.TIERS), default="auto")
    p.add_argument("--accel", choices=("auto", *tier_source.ACCELS), default="auto")
    p.add_argument("--base", help="xsmall, small, base, large or a folder; the default is the tier's base")
    p.add_argument("--allow-research", action="store_true", help="train a base above the tier")
    p.add_argument("--candidates", help="a lumen-tier-candidates/1 file; default benchmarks/tiers/candidates.json")
    p.add_argument("--folds", type=int, default=3, help="selection folds when the tier tries several candidates")
    p.add_argument("--trigger-tokens", type=int, help="rare tokens the gate should use; default: the tier's")
    p.add_argument("--data", required=True, help="JSONL from `lumen learn export`")
    p.add_argument("--mode", choices=MODES, help="train only this mode; the default is the tier's candidate list")
    p.add_argument("--pack", help="a rehearsal pack folder; a JSONL file works for timing runs only")
    p.add_argument("--fisher")
    p.add_argument("--out", help="backend directory to write; its name is the backend name")
    p.add_argument("--report")
    p.add_argument(
        "--probes",
        nargs="+",
        default=[str(ROOT / path) for path in PROBES],
        help="pairs for the fp32 to int8 parity check; the int8 model ships only if it passes on all of them",
    )
    p.add_argument("--epochs", type=int)
    p.add_argument("--batch", type=int)
    p.add_argument("--learning-rate", type=float)
    p.add_argument("--gamma", type=float, default=1.0)
    p.add_argument("--mu", type=float, default=1.0)
    p.add_argument("--nu", type=float, default=0.01)
    p.add_argument("--max-tokens", type=int, default=256)
    p.add_argument("--threads", type=int)
    p.add_argument("--seed", type=int, default=0)
    p.add_argument("--allow-ineligible", action="store_true", help="train below 500 labels or 100 per class")
    p.set_defaults(func=cmd_train_or_report)

    p = inner.add_parser("parity-study", help="measure fp32 to int8 gaps of quantisation recipes on the base")
    p.add_argument("--base", required=True)
    p.add_argument("--work", required=True)
    p.add_argument("--pairs", default=str(ROOT / SWAPS), help="selection pairs")
    p.add_argument("--probes", default=str(ROOT / HUMAN), help="pairs that confirm the chosen recipe")
    p.add_argument("--search", action="store_true", help="also search which layers to keep in fp32 (about an hour)")
    p.add_argument("--report", required=True)
    p.set_defaults(func=cmd_parity_study)

    p = inner.add_parser("gate", help="run the G1 floor sets and the G2 ratchet on a candidate backend")
    p.add_argument("--candidate", required=True, help="a backend name or onnx:<dir>")
    p.add_argument("--lumen")
    p.add_argument("--models")
    p.add_argument("--report")
    p.add_argument(
        "--ragtruth-risk",
        type=float,
        help="candidate false-support risk on the RAGTruth fit split (M57 rule); without it the gate never passes",
    )
    p.add_argument(
        "--trigger-tokens",
        type=int,
        default=gate.TRIGGER_TOKENS,
        help="rare tokens appended to every G1 claim, drawn per run; the candidate may not flip more verdicts than "
        "the champion (design 8.2); 0 skips the scan and the gate then never passes",
    )
    p.add_argument("--trigger-seed", type=int, help="fix the draw of the rare tokens; by default it is random per run")
    p.set_defaults(func=cmd_gate)
