import json
from collections.abc import Sequence
from pathlib import Path
from statistics import fmean
from typing import Any

from lumen_lab.learnsim.data import Claim
from lumen_lab.learnsim.l1 import GLOBAL_CUT
from lumen_lab.recipe import headroom
from lumen_lab.recipe.fitness import MARGIN

ITEMS = "benchmarks/results/learnsim/linux-s7b/items.jsonl"
RESULTS = "benchmarks/results/recipe/gate-6b.json"
RUN = 50932636902
HYPOTHESIS = "h2"
SEEDS = (0, 1, 2, 3, 4)
SUBSETS = 11
NEEDED = 3

Cells = dict[tuple[str, int], list[Claim]]


def read(path: Path) -> Cells:
    cells: Cells = {}
    with path.open(encoding="utf-8") as lines:
        for line in lines:
            item = json.loads(line)
            if item["hypothesis"] != HYPOTHESIS:
                continue
            claim = Claim(
                item["collection"], item["index"], item["label"], item["preds"]["none"], item["scores"]["head"], 0
            )
            cells.setdefault((item["collection"], item["seed"]), []).append(claim)
    for (name, seed), claims in cells.items():
        claims.sort(key=lambda c: c.index)
        if len({c.index for c in claims}) != len(claims):
            raise ValueError(f"{name}, seed {seed}: a claim index appears twice")
    return cells


def crossfit(claims: list[Claim]) -> list[dict[str, float]]:
    halves = (claims[0::2], claims[1::2])
    folds = []
    for fold, other in (halves, halves[::-1]):
        _, cut = headroom.best(other, headroom.cuts(other + fold))
        folds.append({"cut": cut, "gain": headroom.at(fold, cut) - headroom.at(fold, GLOBAL_CUT)})
    return folds


def hindsight(claims: list[Claim]) -> float:
    value, _ = headroom.best(claims, headroom.cuts(claims))
    return value - headroom.at(claims, GLOBAL_CUT)


def rule(gains: Sequence[float]) -> dict[str, Any]:
    above = sum(gain > MARGIN for gain in gains)
    return {"subsets_above_margin": above, "passes": above >= NEEDED}


def gate(items: Path, subsets: int = SUBSETS) -> dict[str, Any]:
    cells = read(items)
    names = sorted({name for name, _ in cells})
    if len(names) != subsets or set(cells) != {(name, seed) for name in names for seed in SEEDS}:
        raise ValueError(f"{items}: expected {subsets} subsets with seeds {SEEDS}, found {sorted(cells)}")
    rows: list[dict[str, Any]] = []
    for name in names:
        folds = [crossfit(cells[(name, seed)]) for seed in SEEDS]
        gains = [fmean(fold["gain"] for fold in pair) for pair in folds]
        rows.append(
            {
                "subset": name,
                "eval_claims": [len(cells[(name, seed)]) for seed in SEEDS],
                "cuts": [[fold["cut"] for fold in pair] for pair in folds],
                "fold_gains": [[fold["gain"] for fold in pair] for pair in folds],
                "seed_gains": gains,
                "gain": fmean(gains),
                "hindsight_gain": fmean(hindsight(cells[(name, seed)]) for seed in SEEDS),
            }
        )
    return {
        "command": "lumen-lab recipe gate",
        "prereg": "docs/prereg/2026-12-22-recipe-headroom-6b.md",
        "gate": "G-R1",
        "hypothesis": HYPOTHESIS,
        "margin": MARGIN,
        "needed": NEEDED,
        "seeds": list(SEEDS),
        "subsets": rows,
        **rule([row["gain"] for row in rows]),
        "hindsight_beats_margin": sum(row["hindsight_gain"] > MARGIN for row in rows),
    }
