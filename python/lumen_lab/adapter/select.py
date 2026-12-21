from __future__ import annotations

import random
import statistics
from collections.abc import Callable, Sequence
from dataclasses import dataclass

from lumen_lab.adapter.data import Example
from lumen_lab.adapter.tiers import Candidate

SEED_STRIDE = 10_007
Score = Callable[[Candidate, Sequence[Example], Sequence[Example], int], float]


@dataclass(frozen=True)
class Selection:
    index: int
    candidate: Candidate
    seed: int
    scores: list[list[float]]


def candidate_seed(seed: int, index: int) -> int:
    return seed + SEED_STRIDE * index


def folds_of(count: int, folds: int, seed: int) -> list[list[int]]:
    order = list(range(count))
    random.Random(f"{seed}:folds").shuffle(order)
    return [order[k::folds] for k in range(folds)]


def select_candidate(
    examples: Sequence[Example],
    candidates: Sequence[Candidate],
    folds: int = 3,
    seed: int = 0,
    *,
    score: Score,
) -> Selection:
    if not candidates:
        raise ValueError("no candidate to select from")
    if len(candidates) == 1:
        return Selection(0, candidates[0], seed, [])
    if folds < 2 or len(examples) < folds:
        raise ValueError(f"selection needs at least 2 folds and {folds} labels")
    parts = folds_of(len(examples), folds, seed)
    scores = []
    for index, candidate in enumerate(candidates):
        own = []
        for held in parts:
            out = set(held)
            kept = [examples[i] for i in range(len(examples)) if i not in out]
            own.append(score(candidate, kept, [examples[i] for i in held], candidate_seed(seed, index)))
        scores.append(own)
    means = [statistics.fmean(s) for s in scores]
    best = means.index(max(means))
    return Selection(best, candidates[best], candidate_seed(seed, best), scores)
