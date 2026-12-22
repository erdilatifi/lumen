import numpy as np

from lumen_lab.display.methods import Array, platt, platt_fit

FIRST_LOOK = 50
FOLDS = 5
LOWER_BOUND_Z = 1.96
MASK = (1 << 64) - 1


def spread(answer: str) -> int:
    state = 0xCBF29CE484222325
    for byte in answer.encode():
        state = ((state ^ byte) * 0x100000001B3) & MASK
    z = (state + 0x9E3779B97F4A7C15) & MASK
    z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK
    z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK
    return z ^ (z >> 31)


def folds(answers: Array) -> tuple[Array, Array]:
    unique, where = np.unique(answers, return_inverse=True)
    names = [str(a) for a in unique]
    order = sorted(range(len(names)), key=lambda i: (spread(names[i]), names[i].encode()))
    fold = np.empty(len(names), dtype=int)
    fold[order] = np.arange(len(names)) % FOLDS
    return fold[where], where


def cross_validated_gain(scores: Array, labels: Array, answers: Array) -> tuple[float, float]:
    fold, answer = folds(answers)
    count = int(answer.max()) + 1
    gain = np.empty(len(scores))
    for k in range(FOLDS):
        held = fold == k
        fitted = platt(scores[~held], labels[~held])(scores[held])
        gain[held] = (scores[held] - labels[held]) ** 2 - (fitted - labels[held]) ** 2
    by_answer = np.bincount(answer, weights=gain - gain.mean())
    error = np.sqrt(count / (count - 1) * (by_answer**2).sum()) / len(gain)
    return float(gain.mean()), float(error)


def shown(scores: Array, labels: Array, answers: Array) -> bool:
    if len(scores) < FIRST_LOOK or np.ptp(labels) == 0 or len(np.unique(answers)) < FOLDS:
        return False
    if platt_fit(scores, labels)[0] <= 0:
        return False
    mean, error = cross_validated_gain(scores, labels, answers)
    return mean - LOWER_BOUND_Z * error > 0
