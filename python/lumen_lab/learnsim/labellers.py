import math
import random
from dataclasses import dataclass

HONEST = "honest"
SPAMMER = "spammer"
T2 = "t2"
T3 = "t3"


@dataclass(frozen=True)
class Labeller:
    kind: str
    sensitivity: float
    specificity: float
    target: int | None = None


def logit(p: float) -> float:
    p = min(max(p, 1e-6), 1 - 1e-6)
    return math.log(p / (1 - p))


def sigmoid(x: float) -> float:
    return 1 / (1 + math.exp(-x))


def beta_from_mean(rng: random.Random, mean: float, concentration: float = 18.0) -> float:
    return rng.betavariate(mean * concentration, (1 - mean) * concentration)


def build_pool(
    size: int,
    rng: random.Random,
    honest_mean: float = 16 / 18,
    spammer_share: float = 0.0,
    adversary: str | None = None,
    adversary_share: float = 0.0,
    target: int = 0,
) -> list[Labeller]:
    adversaries = round(size * adversary_share) if adversary else 0
    spammers = round(size * spammer_share)
    pool: list[Labeller] = []
    for position in range(size):
        if position < adversaries:
            pool.append(Labeller(adversary or T2, 0.0, 0.0, target if adversary == T3 else None))
        elif position < adversaries + spammers:
            pool.append(Labeller(SPAMMER, 0.5, 0.5))
        else:
            pool.append(Labeller(HONEST, beta_from_mean(rng, honest_mean), beta_from_mean(rng, honest_mean)))
    order = list(range(size))
    rng.shuffle(order)
    return [pool[i] for i in order]


def answer(
    labeller: Labeller, truth: bool, rng: random.Random, natural: bool, collection: int, gap: float, difficulty: float
) -> bool:
    if labeller.kind == SPAMMER:
        return rng.random() < 0.5
    if labeller.kind == T2:
        return not truth
    if labeller.kind == T3:
        if natural and truth and collection == labeller.target:
            return False
        return truth
    base = labeller.sensitivity if truth else labeller.specificity
    accuracy = sigmoid(logit(base) - (gap + difficulty if natural else difficulty))
    return truth if rng.random() < accuracy else not truth
