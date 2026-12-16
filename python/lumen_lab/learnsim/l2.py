import json
import random
from pathlib import Path
from typing import Any

from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, Collection, load_pool, split
from lumen_lab.learnsim.pipeline import Config, simulate

CANDIDATES = 8
CONTEXT = 4
RRF_K = 10
SWAP_P = 0.05
CLICK_RELEVANT = 0.9
CLICK_OTHER = 0.1
WRONG_SOURCE_P = 0.5
REPLAY_EVERY = 10
REPLAY_BELOW = 3
ARMS = ("explicit", "explore", "noexplore")


def clip(value: float) -> float:
    return max(0.0, min(1.0, value))


def retrieval(seed: int, claim: Claim) -> tuple[list[dict[str, Any]], int | None]:
    rng = random.Random(f"{seed}:l2:{claim.subset}:{claim.index}")
    relevant = rng.randrange(CANDIDATES) if claim.label == 1 else None
    raw = []
    for i in range(CANDIDATES):
        rel = 1.0 if i == relevant else 0.0
        raw.append(
            {
                "dense": clip(rng.gauss(0.5 + 0.15 * rel, 0.15)),
                "bm25": clip(rng.gauss(0.4 + 0.2 * rel, 0.25)),
                "support": rng.gauss(0.15 * rel, 0.15),
                "age": rng.uniform(0.3, 1.0),
                "affinity": clip(rng.gauss(0.3 + 0.2 * rel, 0.2)),
            }
        )
    ranks = {
        key: {i: r for r, i in enumerate(sorted(range(CANDIDATES), key=lambda i: -raw[i][key]))}
        for key in ("dense", "bm25")
    }
    base = [(1 / (RRF_K + ranks["dense"][i]) + 1 / (RRF_K + ranks["bm25"][i])) * (RRF_K + 1) for i in range(CANDIDATES)]
    order = sorted(range(CANDIDATES), key=lambda i: -base[i])
    out = []
    for rank, i in enumerate(order):
        c = raw[i]
        x = [c["dense"], c["bm25"], 1 / (1 + rank), 0.0, c["support"], c["age"], c["affinity"]]
        out.append({"base": base[i], "x": x, "position": rank if rank < CONTEXT else None})
    return out, None if relevant is None else order.index(relevant)


def shown(seed: int, claim: Claim, candidates: list[dict[str, Any]], explored: bool) -> list[dict[str, Any]]:
    out = [dict(c, explored=explored, pair=None, swapped=False) for c in candidates]
    if not explored:
        return out
    rng = random.Random(f"{seed}:explore:{claim.subset}:{claim.index}")
    top = rng.randrange(2)
    while top + 1 < CONTEXT:
        swapped = rng.random() < SWAP_P
        for offset in (0, 1):
            out[top + offset]["pair"] = top
            out[top + offset]["swapped"] = swapped
            if swapped:
                out[top + offset]["position"] = top + 1 - offset
        top += 2
    return out


def clicks(seed: int, claim: Claim, candidates: list[dict[str, Any]], relevant: int | None) -> list[int]:
    rng = random.Random(f"{seed}:click:{claim.subset}:{claim.index}")
    looked = sorted((c["position"], i) for i, c in enumerate(candidates) if c["position"] is not None)
    out = []
    for position, i in looked:
        attractive = CLICK_RELEVANT if i == relevant else CLICK_OTHER
        if rng.random() < attractive / (position + 1):
            out.append(i)
    return out


def judged(seed: int, claim: Claim, relevant: int | None, trusted: bool | None) -> list[dict[str, Any]]:
    if trusted is None:
        return []
    if trusted and relevant is not None:
        return [{"candidate": relevant, "relevant": True, "weight": 1.0}]
    rng = random.Random(f"{seed}:reason:{claim.subset}:{claim.index}")
    if not trusted and rng.random() < WRONG_SOURCE_P:
        return [{"candidate": 0, "relevant": False, "weight": 0.7}]
    return []


def query(seed: int, claim: Claim, trusted: bool | None, arm: str) -> dict[str, Any]:
    candidates, relevant = retrieval(seed, claim)
    view = shown(seed, claim, candidates, arm == "explore")
    return {
        "candidates": view,
        "judged": judged(seed, claim, relevant, trusted),
        "clicks": [] if arm == "explicit" else clicks(seed, claim, view, relevant),
        "context": CONTEXT,
    }


def outcome(seed: int, claims: list[Claim], rankings: list[list[int]]) -> dict[str, int]:
    found = relevant_total = released = errors = 0
    for claim, ranking in zip(claims, rankings, strict=True):
        _, relevant = retrieval(seed, claim)
        inside = relevant is not None and relevant in ranking[:CONTEXT]
        if relevant is not None:
            relevant_total += 1
            found += int(inside)
        verdict = claim.pred if relevant is None or inside else 0
        released += verdict
        errors += int(verdict == 1 and claim.label == 0)
    return {"found": found, "relevant": relevant_total, "released": released, "errors": errors}


def add(total: dict[str, int], part: dict[str, int]) -> None:
    for key, value in part.items():
        total[key] = total.get(key, 0) + value


def rates(total: dict[str, int]) -> dict[str, Any]:
    return {
        **total,
        "recall_at_4": total["found"] / total["relevant"] if total["relevant"] else None,
        "false_support_risk": total["errors"] / total["released"] if total["released"] else None,
    }


def labels_of(collections: list[Collection], seed: int, cli: LumenCli) -> list[dict[int, bool]]:
    trace = simulate(collections, Config(seed=seed, budget=None, sampler="active+audit"), cli)
    out: list[dict[int, bool]] = [{} for _ in collections]
    for batch in trace.batches:
        for c, rows in batch.trusted.items():
            for claim, label in rows:
                out[c][claim.index] = label
    return out


def call_for(seed: int, col: Collection, trusted: dict[int, bool], arm: str) -> dict[str, Any]:
    train, holdout = [], []
    for claim in col.stream:
        q = query(seed, claim, trusted.get(claim.index), arm)
        if claim.index % REPLAY_EVERY < REPLAY_BELOW:
            holdout.append(q)
        else:
            train.append(q)
    rank = [{"candidates": retrieval(seed, claim)[0]} for claim in col.eval]
    return {"train": train, "holdout": holdout, "rank": rank}


def run_all(shards: Path, cli: LumenCli, seeds: list[int]) -> dict[str, Any]:
    pool = load_pool(shards)
    totals: dict[str, dict[str, int]] = {}
    seeds_out: dict[str, dict[str, Any]] = {}
    replay: dict[str, dict[str, int]] = {a: {"passed": 0, "no_drop": 0, "fitted": 0, "runs": 0} for a in ARMS}
    propensities: list[list[float]] = [[] for _ in range(CONTEXT)]
    identical = True
    for seed in seeds:
        collections = split(pool, seed)
        trusted = labels_of(collections, seed, cli)
        per_seed: dict[str, dict[str, int]] = {}
        for c, col in enumerate(collections):
            calls = [call_for(seed, col, trusted[c], arm) for arm in ARMS]
            results = cli.run(["learn", "rerank"], json.dumps({"calls": calls}))["results"]
            by_arm = dict(zip(ARMS, results, strict=True))
            identical &= by_arm["explicit"]["weights"] == by_arm["noexplore"]["weights"]
            for position, p in enumerate(by_arm["explore"]["propensities"][:CONTEXT]):
                if p is not None:
                    propensities[position].append(p)
            baseline = outcome(seed, col.eval, [list(range(CANDIDATES))] * len(col.eval))
            for bucket in (totals, per_seed):
                add(bucket.setdefault("none", {}), baseline)
            for arm, result in by_arm.items():
                part = outcome(seed, col.eval, result["rankings"])
                for bucket in (totals, per_seed):
                    add(bucket.setdefault(arm, {}), part)
                replay[arm]["runs"] += 1
                replay[arm]["fitted"] += int(any(w != 0 for w in result["weights"]))
                replay[arm]["passed"] += int(result["replay"]["passed"])
                replay[arm]["no_drop"] += int(result["replay"]["no_drop"])
        seeds_out[str(seed)] = {name: rates(total) for name, total in per_seed.items()}
    return {
        "synthetic_retrieval": True,
        "candidates": CANDIDATES,
        "context": CONTEXT,
        "eval": {name: rates(total) for name, total in totals.items()},
        "seeds": seeds_out,
        "replay": replay,
        "propensities": {
            "true": [1 / (k + 1) for k in range(CONTEXT)],
            "mean": [sum(v) / len(v) if v else None for v in propensities],
            "estimates": [len(v) for v in propensities],
        },
        "noexplore_equals_explicit": identical,
        "g3": {"noise_floor": 0.055, "alpha": 0.05, "served": "none", "gate": "G3_noise_charge"},
    }
