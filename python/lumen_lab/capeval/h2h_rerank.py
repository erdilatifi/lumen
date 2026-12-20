import json
import math
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab.capeval import common, compare, rivals, stats
from lumen_lab.learnsim import l2
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, Collection, split

GRID = [{"learning_rate": lr, "leaves": lv, "rounds": r} for lr in (0.05, 0.1) for lv in (7, 15) for r in (50, 200)]
LUMEN_ARMS = ("explicit", "explore")
LIGHTGBM = {"lightgbm_labels": False, "lightgbm_clicks": True}
SMALL = (10, 50)
HARM = 0.10


def training(queries: Sequence[dict[str, Any]], clicks: bool) -> list[dict[str, Any]]:
    out = []
    for q in queries:
        relevance = [0] * len(q["candidates"])
        judged = [j for j in q["judged"] if j["relevant"]]
        for j in judged:
            relevance[j["candidate"]] = 2 if clicks else 1
        if clicks:
            for i in q["clicks"]:
                relevance[i] = max(relevance[i], 1)
        if not any(relevance):
            continue
        out.append(
            {
                "features": [c["x"] for c in q["candidates"]],
                "relevance": relevance,
                "positions": [l2.CANDIDATES if c["position"] is None else c["position"] for c in q["candidates"]],
            }
        )
    return out


def first_labels(trusted: dict[int, bool], col: Collection, count: int) -> dict[int, bool]:
    order = [claim.index for claim in col.stream if claim.index in trusted]
    return {i: trusted[i] for i in order[:count]}


def recall(seed: int, claims: list[Claim], rankings: list[list[int]]) -> list[float]:
    out = []
    for claim, ranking in zip(claims, rankings, strict=True):
        _, relevant = l2.retrieval(seed, claim)
        out.append(-1.0 if relevant is None else float(relevant in ranking[: l2.CONTEXT]))
    return out


def keeps_order(rival: rivals.Runner, train: Any, rank: Any, position: bool) -> bool:
    grid = [{"rounds": 0, "learning_rate": 0.1, "leaves": 2}]
    reply = rival("ranker", {"train": train, "grid": grid, "rank": rank, "position": position})
    return all(order == list(range(len(rows))) for order, rows in zip(reply["rankings"][0], rank, strict=True))


def harm(found: dict[str, list[float]], base: dict[str, list[float]], keys: Sequence[str]) -> float:
    pairs = [(compare.errors(found[k]), compare.errors(base[k])) for k in keys]
    harmed = [own < none for own, none in pairs if not stats.unmeasured(own, none)]
    return sum(harmed) / len(harmed) if harmed else math.nan


def run(binary: str, out: Path, smoke: bool, rival: rivals.Rival | None = None) -> dict[str, Any]:
    provenance = common.Provenance("rerank", (), smoke)
    cli = LumenCli(binary)
    rival = rival or rivals.Rival("classic")
    pool = compare.pool(smoke)
    grid = GRID[:2] if smoke else GRID
    sizes: tuple[int | None, ...] = (*SMALL, None)
    hits: dict[str, dict[str, list[float]]] = {}
    base: dict[str, list[float]] = {}
    selection: dict[str, list[list[float]]] = {name: [[] for _ in grid] for name in LIGHTGBM}
    per_grid: dict[str, list[dict[str, list[float]]]] = {name: [{} for _ in grid] for name in LIGHTGBM}
    failure: rivals.NotRun | None = None
    zero_rounds: bool | None = None
    seeds = compare.seeds_for(smoke)
    provenance.stage("seeds", len(seeds))
    for seed in seeds:
        provenance.tick()
        collections = split(pool, seed)
        trusted = l2.labels_of(collections, seed, cli)
        for c, col in enumerate(collections):
            for size in sizes:
                known = trusted[c] if size is None else first_labels(trusted[c], col, size)
                key = f"{size or 'all'}|seed={seed}|{col.name}"
                calls = {arm: l2.call_for(seed, col, known, arm) for arm in (*LUMEN_ARMS, "noexplore")}
                results = cli.run(["learn", "rerank"], json.dumps({"calls": [calls[a] for a in LUMEN_ARMS]}))
                for arm, result in zip(LUMEN_ARMS, results["results"], strict=True):
                    hits.setdefault(arm, {})[key] = recall(seed, col.eval, result["rankings"])
                base[key] = recall(seed, col.eval, [list(range(l2.CANDIDATES))] * len(col.eval))
                if failure is not None:
                    continue
                for name, clicks in LIGHTGBM.items():
                    call = calls["noexplore"]
                    replay = [[x["x"] for x in q["candidates"]] for q in call["holdout"]]
                    ranked = [[x["x"] for x in q["candidates"]] for q in call["rank"]]
                    try:
                        reply = rival(
                            "ranker",
                            {
                                "train": training(call["train"], clicks),
                                "grid": grid,
                                "rank": replay + ranked,
                                "position": clicks,
                            },
                        )
                        if zero_rounds is None:
                            zero_rounds = keeps_order(rival, training(call["train"], clicks), replay + ranked, clicks)
                    except rivals.NotRun as error:
                        failure = error
                        break
                    for g, rankings in enumerate(reply["rankings"]):
                        per_grid[name][g][key] = recall(seed, col.eval, rankings[len(replay) :])
                        if size is None:
                            for q, ranking in zip(call["holdout"], rankings[: len(replay)], strict=True):
                                wanted = [j["candidate"] for j in q["judged"] if j["relevant"]]
                                if wanted:
                                    selection[name][g].append(float(wanted[0] in ranking[: l2.CONTEXT]))

    def summary(found: dict[str, list[float]]) -> dict[str, Any]:
        everything = [v for k, values in found.items() if k.startswith("all|") for v in values]
        small = [k for k in found if not k.startswith("all|")]
        rate = harm(found, base, small)
        value = math.nan if math.isnan(rate) else compare.errors(everything)
        return {"value": value, "safe": rate <= HARM, "safety": {"small_data_harm": rate}}

    main = "explicit"
    entries: list[dict[str, Any]] = []
    for name in LIGHTGBM:
        if failure is not None:
            entries.append(rivals.not_run(name, failure))
            continue
        scores = [compare.errors(v) for v in selection[name]]
        best = max(range(len(grid)), key=lambda g: (-math.inf if math.isnan(scores[g]) else scores[g], -g))
        found = per_grid[name][best]
        entries.append(
            {
                "name": name,
                "status": "ok",
                **summary(found),
                "selection": scores[best],
                "params": grid[best],
                "units": found,
            }
        )

    def strata(best: Any) -> dict[str, list[stats.Unit]]:
        return compare.by_collection(
            {
                key: list(zip(values, best["units"][key], strict=True))
                for key, values in hits[main].items()
                if key.startswith("all|")
            }
        )[0]

    result = compare.comparison(
        "H-F",
        "recall at 4 on the eval slice",
        0.01,
        True,
        summary(hits[main]),
        entries,
        strata,
        compare.errors,
        clusters=compare.by_collection({k: v for k, v in hits[main].items() if k.startswith("all|")})[1],
        secondary={
            "lumen_explore": summary(hits["explore"]),
            "self_check_zero_rounds_keeps_order": zero_rounds,
            "none": compare.errors([v for k, values in base.items() if k.startswith("all|") for v in values]),
        },
        notes=[
            "Synthetic retrieval; G3 refuses every re-ranker at this version, so no arm is served.",
            "LightGBM parameters are chosen on the replay slice of the labelled queries.",
        ],
    )
    return compare.write(out, "rerank", [result], provenance)
