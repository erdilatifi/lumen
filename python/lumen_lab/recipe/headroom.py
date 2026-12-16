import json
from pathlib import Path
from typing import Any

from lumen_lab.learnsim.data import Claim, Collection, load_pool, split
from lumen_lab.learnsim.l1 import GLOBAL_CUT, verdict
from lumen_lab.recipe.fitness import MARGIN, bacc

RESULTS = "benchmarks/results/recipe/headroom.json"


def cuts(claims: list[Claim]) -> list[float]:
    return sorted({GLOBAL_CUT} | {c.score for c in claims if c.pred and c.score > GLOBAL_CUT})


def at(claims: list[Claim], cut: float) -> float:
    return bacc(claims, [verdict(c.score, c.pred, cut) for c in claims])


def best(claims: list[Claim], candidates: list[float]) -> tuple[float, float]:
    value, negative = max((at(claims, cut), -cut) for cut in candidates)
    return value, -negative


def collection(col: Collection) -> dict[str, Any]:
    seen = col.stream + col.holdout
    candidates = cuts(seen + col.eval)
    start = at(col.eval, GLOBAL_CUT)
    hindsight, hindsight_cut = best(col.eval, candidates)
    _, chosen = best(seen, candidates)
    learned = at(col.eval, chosen)
    supported = [c.score for c in seen + col.eval if c.pred]
    return {
        "subset": col.name,
        "eval_claims": len(col.eval),
        "labelled_claims": len(seen),
        "recorded": round(start, 3),
        "hindsight_best": round(hindsight, 3),
        "hindsight_cut": round(hindsight_cut, 4),
        "cut_from_all_labels": round(chosen, 4),
        "eval_at_that_cut": round(learned, 3),
        "gain": round(learned - start, 3),
        "beats_margin": learned - start > MARGIN,
        "lowest_supported_score": round(min(supported), 4) if supported else None,
    }


def headroom(shards: Path, split_seed: int = 0) -> dict[str, Any]:
    rows = [collection(col) for col in split(load_pool(shards), split_seed)]
    return {
        "command": "lumen-lab recipe headroom",
        "split_seed": split_seed,
        "margin": MARGIN,
        "subsets": rows,
        "beats_margin": sum(r["beats_margin"] for r in rows),
        "hindsight_beats_margin": sum(r["hindsight_best"] - r["recorded"] > MARGIN for r in rows),
    }


def write(path: Path, value: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
