from __future__ import annotations

import random
from collections.abc import Sequence

SIZES = (459, 777, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 349)
STREAM_SHARE = 0.6
REPEAT_P = 0.5
LABELLED = 0.5
SEED = 1
TRIALS = 2000


def one_seed(
    rng: random.Random, error: float, labelled: float = LABELLED, sizes: Sequence[int] = SIZES
) -> tuple[float, float]:
    weighted_wrong = weighted_total = 0
    pooled_wrong = pooled_total = 0
    for size in sizes:
        n = int(STREAM_SHARE * size)
        arrivals: dict[int, int] = {}
        weights: list[float] = []
        for _ in range(n):
            while weights and rng.random() < REPEAT_P:
                pair = rng.choices(range(len(weights)), weights=weights)[0]
                arrivals[pair] = arrivals.get(pair, 0) + 1
            weights.append(1 / (len(weights) + 1))
        wrong = {pair: rng.random() < error for pair in range(n) if rng.random() < labelled}
        pooled_total += len(wrong)
        pooled_wrong += sum(wrong.values())
        for pair, count in arrivals.items():
            if pair in wrong:
                weighted_total += count
                weighted_wrong += count * wrong[pair]
    memory = weighted_wrong / weighted_total if weighted_total else 0.0
    return memory, pooled_wrong / pooled_total


def null_power(error: float, trials: int = TRIALS, seed: int = SEED) -> dict[str, float]:
    rng = random.Random(seed)
    passed = 0
    ratios: list[float] = []
    for _ in range(trials):
        memory, labeller = one_seed(rng, error)
        passed += memory <= labeller
        ratios.append(memory / labeller if labeller else 0.0)
    ratios.sort()
    one = passed / trials
    return {
        "error": error,
        "pass_one_seed": round(one, 3),
        "pass_five_of_five": round(one**5, 4),
        "ratio_q10": round(ratios[trials // 10], 2),
        "ratio_q50": round(ratios[trials // 2], 2),
        "ratio_q90": round(ratios[9 * trials // 10], 2),
    }


if __name__ == "__main__":
    for level in (0.03, 0.05, 0.07):
        print(null_power(level))
