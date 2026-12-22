import argparse

import numpy as np

from lumen_lab.repair.stats import SEED, Item, Row, estimate

SENSITIVITY = 0.80
FALSE_SUPPORT = 0.30
SHEET = 150
SETTINGS = ((600, 0.25, 0.05, 0.05), (600, 0.25, 0.05, 0.15), (600, 0.60, 0.10, 0.20))
SPREADS = (50.0, 2.0)
POPULATION_QUESTIONS = 200_000


def questions(rng: np.random.Generator, count: int, lost: float, wrong: float, wrong_repaired: float, spread: float):
    drafted = 1 + rng.poisson(1.5, count)
    dropped = rng.binomial(drafted, lost)
    back = rng.binomial(dropped, 0.6)
    rates = []
    for base in (wrong, wrong_repaired):
        rates.append(rng.beta(base * spread, (1 - base) * spread, count))
    return drafted, drafted - dropped, back, rates[0], rates[1]


def sample(rng: np.random.Generator, count: int, lost: float, wrong: float, wrong_repaired: float, spread: float):
    drafted, kept, back, rate_kept, rate_back = questions(rng, count, lost, wrong, wrong_repaired, spread)
    groups = []
    for sizes, rates in ((kept, rate_kept), (back, rate_back)):
        total = int(sizes.sum())
        supported = rng.random(total) >= np.repeat(rates, sizes)
        judged = rng.random(total) < np.where(supported, SENSITIVITY, FALSE_SUPPORT)
        labelled = np.zeros(total, dtype=bool)
        labelled[rng.choice(total, size=min(SHEET, total), replace=False)] = True
        items = [Item(bool(j), bool(s) if on else None) for j, s, on in zip(judged, supported, labelled, strict=True)]
        ends = np.cumsum(sizes)
        groups.append([tuple(items[end - size : end]) for end, size in zip(ends, sizes, strict=True)])
    return [Row("docs", int(d), k, r) for d, k, r in zip(drafted, *groups, strict=True)]


def truth(lost: float, wrong: float, wrong_repaired: float) -> dict[str, float]:
    rng = np.random.default_rng(SEED)
    drafted, _, back, _, _ = questions(rng, POPULATION_QUESTIONS, lost, wrong, wrong_repaired, 50.0)
    return {"gain": back.sum() / drafted.sum() * (1 - wrong_repaired), "gap": wrong_repaired - wrong}


def coverage(setting: tuple[int, float, float, float], spread: float, repeats: int, draws: int, seed: int = SEED):
    count, lost, wrong, wrong_repaired = setting
    target = truth(lost, wrong, wrong_repaired)
    rng = np.random.default_rng(seed)
    held = {"gain": 0, "gap": 0, "gap upper": 0}
    for _ in range(repeats):
        figures = estimate(sample(rng, count, lost, wrong, wrong_repaired, spread), judge_only=False, draws=draws)
        for name in ("gain", "gap"):
            held[name] += figures[name]["low"] <= target[name] <= figures[name]["high"]
        held["gap upper"] += target["gap"] <= figures["upper"]["gap"]
    return {name: value / repeats for name, value in held.items()}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repeats", type=int, default=1000)
    parser.add_argument("--draws", type=int, default=2000)
    args = parser.parse_args()
    print("| Questions | Dropped | Wrong, drop | Wrong, repaired | Clustering | Gain | Gap | Gap upper bound |")
    print("| --- " * 8 + "|")
    for setting in SETTINGS:
        for spread in SPREADS:
            held = coverage(setting, spread, args.repeats, args.draws)
            name = "weak" if spread == SPREADS[0] else "strong"
            cells = [*setting, name, *(f"{held[k]:.3f}" for k in ("gain", "gap", "gap upper"))]
            print("| " + " | ".join(map(str, cells)) + " |")


if __name__ == "__main__":
    main()
