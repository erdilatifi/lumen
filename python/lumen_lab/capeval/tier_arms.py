import os
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path
from typing import Any

from lumen_lab import backends, memcap
from lumen_lab.adapter import fingerprint, tiers
from lumen_lab.adapter import model as adapter_model
from lumen_lab.capeval import common
from lumen_lab.capeval import tiers as compare
from lumen_lab.learnsim import s5, s7
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Collection, load_pool, split
from lumen_lab.learnsim.pipeline import Trace, simulate
from lumen_lab.paths import ROOT
from lumen_lab.tier import ENVELOPES


def split_hash(pool: dict[str, Any], seeds: Sequence[int]) -> str:
    return compare.digest(
        {
            str(seed): {
                col.name: [[[c.subset, c.index] for c in part] for part in (col.stream, col.holdout, col.eval)]
                for col in split(pool, seed)
            }
            for seed in seeds
        }
    )


def data_hash(shards: Path) -> str:
    return compare.digest({p.name: backends.sha256(p) for p in sorted(shards.iterdir()) if p.is_file()})


def service() -> str:
    return os.environ.get("TIER_SERVICE") or ("github-actions" if os.environ.get("GITHUB_RUN_ID") else "local")


def to_device(device: str) -> Any:
    def hook(module: Any, args: tuple[Any, ...], kwargs: dict[str, Any]) -> tuple[tuple[Any, ...], dict[str, Any]]:
        def move(value: Any) -> Any:
            return value.to(device) if hasattr(value, "to") else value

        return tuple(move(a) for a in args), {k: move(v) for k, v in kwargs.items()}

    return hook


class CudaLite(s7.Learner):
    def load(self) -> Any:
        base = super().load()
        base.model.to("cuda")
        base.model.deberta.register_forward_pre_hook(to_device("cuda"), with_kwargs=True)
        return base

    def fit_settings(self, rows: Sequence[Any], settings: Any) -> None:
        super().fit_settings(rows, replace(settings, device="cuda"))


class CudaTier(s7.TierLearner):
    precision = "fp32"

    def load(self) -> Any:
        base = super().load()
        base.model.to("cuda")
        base.model.deberta.register_forward_pre_hook(to_device("cuda"), with_kwargs=True)
        return base

    def settings(self, candidate: tiers.Candidate, seed: int) -> Any:
        return replace(super().settings(candidate, seed), device="cuda", precision=self.precision)


def build(
    tier: str, accel: str, folder: Path, pack: Path | None, fisher: Path | None
) -> tuple[s7.Learner, tiers.BaseSpec, list[tiers.Candidate]]:
    envelope = ENVELOPES[tier]
    spec = tiers.bases()[envelope.base]
    rehearsal = s7.Rehearsal(pack, fisher)
    if tier == "lite":
        if pack or fisher:
            raise tiers.Refused("the lite record is the S7 head arm as recorded, without rehearsal files")
        adapter_model.fetch_base(folder)
        kind = CudaLite if accel == "cuda" else s7.Learner
        return kind(folder, "head", rehearsal=rehearsal), spec, []
    tiers.check_fisher(spec, fisher)
    tiers.fetch(spec, folder)
    candidates = tiers.candidates(tier)[: envelope.candidates]
    if accel != "cuda":
        return s7.TierLearner(folder, candidates, rehearsal=rehearsal), spec, candidates
    learner = CudaTier(folder, candidates, rehearsal=rehearsal)
    learner.precision = envelope.precision
    return learner, spec, candidates


def cpu_count(ranges: str) -> int:
    ends = [part.split("-") for part in ranges.strip().split(",") if part]
    return sum(int(e[-1]) - int(e[0]) + 1 for e in ends)


def enforced(tier: str, accel: str) -> dict[str, int] | None:
    if accel == "cuda":
        return None
    envelope = ENVELOPES[tier]
    want = envelope.ram_mb * 1024 * 1024
    how = f"run it through benchmarks/tiers/enveloped.sh {tier}"
    folder = memcap.scope()
    if folder is None:
        raise tiers.Refused(f"a {tier} CPU record needs the {tier} envelope: {how}")
    try:
        memory, swap = (int((folder / name).read_text()) for name in ("memory.max", "memory.swap.max"))
        cpus = cpu_count((folder / "cpuset.cpus.effective").read_text())
    except (OSError, ValueError) as error:
        raise tiers.Refused(f"the {tier} envelope cannot be read ({error}): {how}") from error
    if memory != want or swap != 0 or not 0 < cpus <= envelope.cpus:
        raise tiers.Refused(f"memory {memory}, swap {swap}, {cpus} CPUs is not the {tier} envelope: {how}")
    return {"memory_max_bytes": memory, "cpus": cpus}


def accelerator(accel: str) -> dict[str, str]:
    if accel != "cuda":
        return {"kind": "none", "name": ""}
    import torch

    return {"kind": "cuda", "name": torch.cuda.get_device_name(0)}


def fingerprint_of(
    tier: str,
    learner: s7.Learner,
    candidates: Sequence[tiers.Candidate],
    base_sha256: str,
    spec: tiers.BaseSpec,
    data_sha256: str,
    used: dict[str, str],
    seed: int,
) -> str:
    envelope = ENVELOPES[tier]
    chosen = getattr(learner, "chosen", {}).get(seed)
    cuda = used["kind"] == "cuda"
    return fingerprint.fingerprint(
        {
            "profile": tier,
            "accelerator.kind": used["kind"],
            "accelerator.name": used["name"],
            "base_id": spec.id,
            "base_sha256": base_sha256,
            "mode": chosen.mode if chosen else "head",
            "rank": chosen.rank if chosen else 0,
            "precision": envelope.precision if cuda else "fp32",
            "batch": chosen.batch if chosen else 8,
            "epochs": chosen.epochs if chosen else 3,
            "max_tokens": 256,
            "labels_cap": envelope.labels_cap,
            "rehearsal_cap": envelope.rehearsal_cap,
            "K": max(1, len(candidates)),
            "trigger_tokens": envelope.trigger_tokens,
            "torch_version": fingerprint.version("torch"),
            "onnxruntime_version": fingerprint.version("onnxruntime"),
            "deterministic_flags": "warn_only" if cuda else "cpu",
            "data_sha256": data_sha256,
            "seed": seed,
        }
    )


def cells_of(
    cli: LumenCli, learner: s7.Learner, texts: dict[Any, Any], collections: Sequence[Collection], seed: int
) -> list[dict[str, Any]]:
    trace = simulate(list(collections), s7.config(seed), cli)
    base = s7.base_scores(learner, s7.every(collections), texts)
    labels = s7.released(trace)
    s7.choose(learner, labels, texts, seed)
    head = s7.trained_scores(learner, labels, texts, s7.every(collections), seed)
    preds = {
        "none": [[c.pred for c in col.eval] for col in collections],
        "l1-recorded": s7.l1_verdicts(cli, trace, collections, None),
        "l1-base": s7.l1_verdicts(cli, trace, collections, base),
        "l3": [[int(head[(c.subset, c.index)] >= 0.5) for c in col.eval] for col in collections],
        "l1+l3": s7.l1_verdicts(cli, trace, collections, head),
    }
    return [
        {
            "seed": seed,
            "collection": col.name,
            "index": [c.index for c in col.eval],
            "labels": "".join(str(c.label) for c in col.eval),
            "preds": {arm: "".join(map(str, found[i])) for arm, found in preds.items()},
        }
        for i, col in enumerate(collections)
    ]


def curve_of(
    cli: LumenCli,
    learner: s7.Learner,
    texts: dict[Any, Any],
    collections: Sequence[Collection],
    seed: int,
    sampler: str,
) -> dict[str, Any]:
    trace = simulate(list(collections), s7.config(seed, budget=s7.H3_BUDGET, sampler=sampler), cli)
    labels = s7.released(trace)
    s7.choose(learner, labels, texts, seed)
    evals = [c for col in collections for c in col.eval]
    curve: dict[str, list[float]] = {}
    for count in s7.CHECKPOINTS:
        part = s7.take(labels, count)
        if count is not None and len(part) < count:
            continue
        head = s7.trained_scores(learner, part, texts, evals, seed)
        preds = [[int(head[(c.subset, c.index)] >= 0.5) for c in col.eval] for col in collections]
        curve[str(count or "all")] = [r["bacc"] for r in s7.evaluate(collections, preds) if r["bacc"] is not None]
    target_parts: list[float] = []
    if sampler == "active+audit":
        base = s7.base_scores(learner, s7.every(collections), texts)
        verdicts = s7.l1_verdicts(cli, trace, collections, base)
        target_parts = [r["bacc"] for r in s7.evaluate(collections, verdicts) if r["bacc"] is not None]
    return {"seed": seed, "labels": len(labels), "curve": curve, "target_parts": target_parts}


def swapped(
    trace: Trace, collections: Sequence[Collection], scores: dict[Any, float]
) -> tuple[Trace, list[Collection]]:
    def swap(claim: Any) -> Any:
        score = scores[(claim.subset, claim.index)]
        return replace(claim, score=score, pred=int(score >= 0.5))

    batches = [
        replace(
            batch,
            arrivals={c: [swap(x) for x in rows] for c, rows in batch.arrivals.items()},
            trusted={c: [(swap(x), said) for x, said in rows] for c, rows in batch.trusted.items()},
            served={c: [(swap(x), said) for x, said in rows] for c, rows in batch.served.items()},
        )
        for batch in trace.batches
    ]
    cols = [
        Collection(c.name, [swap(x) for x in c.stream], [swap(x) for x in c.holdout], [swap(x) for x in c.eval])
        for c in collections
    ]
    return replace(trace, batches=batches), cols


def h4_tier(
    cli: LumenCli, learner: s7.Learner, pool: dict[str, Any], texts: dict[Any, Any], seeds: Sequence[int]
) -> dict[str, Any]:
    from lumen_lab.learnsim.run import evaluate

    totals = {name: {"promotions": 0, "false_promotions": 0} for name in s5.H4_ARMS}
    cells = 0
    for seed in seeds:
        collections = split(pool, seed)
        for budget in s5.H4_BUDGETS:
            for adversary, share in s5.ADVERSARIES:
                cfg = s7.config(seed, budget=budget, adversary=adversary, adversary_share=share)
                trace = simulate(collections, cfg, cli)
                labels = s7.released(trace)
                s7.choose(learner, labels, texts, seed)
                head = s7.trained_scores(learner, labels, texts, s7.every(collections), seed)
                moved, cols = swapped(trace, collections, head)
                cells += 1
                for row in evaluate(moved, cols, list(s5.H4_ARMS), cli=cli):
                    totals[row["arm"]]["promotions"] += row["promotions"]
                    totals[row["arm"]]["false_promotions"] += row["false_promotions"]
    return {
        "cells": cells,
        "arms": totals,
        "passes": all(t["false_promotions"] == 0 for t in totals.values()),
    }


def provenance(shards: Path, tier: str, used: dict[str, str], seeds: Sequence[int]) -> dict[str, Any]:
    return {
        "tier": tier,
        "accelerator": used,
        "seeds": list(seeds),
        "commit": common.git_commit(),
        "service": service(),
        "data_sha256": data_hash(shards),
    }


def inputs(shards: Path) -> tuple[dict[str, Any], dict[Any, Any]]:
    pool = load_pool(shards)
    return pool, s7.pairs_for(shards, pool, s7.dataset_rows(shards))


def arms(
    tier: str,
    accel: str,
    seeds: Sequence[int],
    folder: Path,
    shards: Path,
    lumen: str | None,
    pack: Path | None = None,
    fisher: Path | None = None,
) -> dict[str, Any]:
    from lumen_lab.learnsim.run import estimator_coverage

    shards = ROOT / shards
    cli = LumenCli(lumen)
    learner, spec, candidates = build(tier, accel, folder, pack, fisher)
    used = accelerator(accel)
    pool, texts = inputs(shards)
    head = provenance(shards, tier, used, seeds)
    base_sha256 = backends.sha256(folder / adapter_model.WEIGHTS)
    cells: list[dict[str, Any]] = []
    prints: dict[str, str] = {}
    for seed in seeds:
        cells += cells_of(cli, learner, texts, split(pool, seed), seed)
        prints[str(seed)] = fingerprint_of(
            tier, learner, candidates, base_sha256, spec, head["data_sha256"], used, seed
        )
    samplers = {
        sampler: [curve_of(cli, learner, texts, split(pool, seed), seed, sampler) for seed in seeds]
        for sampler in compare.HT3_SAMPLERS
    }
    record = {
        **head,
        "kind": "tier-arm",
        "base_id": spec.id,
        "base_sha256": base_sha256,
        "fingerprint": prints,
        "split_sha256": split_hash(pool, seeds),
        "rehearsal": {"pack": pack is not None, "fisher": fisher is not None},
        "cells": cells,
        "h3": {
            "samplers": samplers,
            "audit_coverage": estimator_coverage(shards, cli, list(seeds))["coverage"]["audit_only"],
        },
    }
    if tier == "lite":
        record["reproduces_h2"] = compare.reproduces_h2(record)
    return record


def gates(
    tier: str,
    accel: str,
    seeds: Sequence[int],
    folder: Path,
    shards: Path,
    lumen: str | None,
    pack: Path | None = None,
    fisher: Path | None = None,
) -> dict[str, Any]:
    shards = ROOT / shards
    cli = LumenCli(lumen)
    learner, spec, _ = build(tier, accel, folder, pack, fisher)
    used = accelerator(accel)
    pool, texts = inputs(shards)
    h4 = h4_tier(cli, learner, pool, texts, seeds)
    h5 = s7.h5(pool, cli, learner, texts, list(seeds))
    return {
        **provenance(shards, tier, used, seeds),
        "kind": "tier-gates",
        "base_id": spec.id,
        "split_sha256": split_hash(pool, seeds),
        "h4": h4,
        "h5": h5,
        "passes": h4["passes"] and h5["passes"],
    }
