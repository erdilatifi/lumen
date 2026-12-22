from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

import numpy as np

EDGE = 1e-6
STEPS = 100

Array = np.ndarray[Any, Any]
Method = Callable[[Array], Array]


def logit(scores: Array) -> Array:
    p = np.clip(scores, EDGE, 1 - EDGE)
    return np.asarray(np.log(p / (1 - p)))


def sigmoid(x: Array) -> Array:
    return np.asarray(1 / (1 + np.exp(-np.clip(x, -500, 500))))


def logistic(x: Array, y: Array, mean: Array, sd: Array) -> Array:
    precision = 1 / sd**2

    def objective(w: Array) -> float:
        z = x @ w
        return float(np.logaddexp(0, z).sum() - y @ z + 0.5 * (precision * (w - mean) ** 2).sum())

    w = mean.astype(float)
    best = objective(w)
    for _ in range(STEPS):
        p = sigmoid(x @ w)
        gradient = x.T @ (p - y) + precision * (w - mean)
        hessian = (x * (p * (1 - p))[:, None]).T @ x + np.diag(precision)
        step = np.linalg.solve(hessian, gradient)
        scale = 1.0
        value = objective(w - step)
        while value > best and scale > EDGE:
            scale /= 2
            value = objective(w - scale * step)
        if value > best:
            break
        w = w - scale * step
        best = value
        if scale * np.abs(step).sum() < 1e-10:
            break
    return w


def platt_inputs(scores: Array) -> Array:
    return np.column_stack((logit(scores), np.ones(len(scores))))


def beta_inputs(scores: Array) -> Array:
    p = np.clip(scores, EDGE, 1 - EDGE)
    return np.column_stack((np.log(p), -np.log1p(-p), np.ones(len(p))))


def platt_fit(scores: Array, labels: Array) -> Array:
    return logistic(platt_inputs(scores), labels, np.array([1.0, 0.0]), np.ones(2))


def platt(scores: Array, labels: Array) -> Method:
    w = platt_fit(scores, labels)
    return lambda s: sigmoid(platt_inputs(s) @ w)


def beta(scores: Array, labels: Array) -> Method:
    w = logistic(beta_inputs(scores), labels, np.array([1.0, 1.0, 0.0]), np.ones(3))
    return lambda s: sigmoid(beta_inputs(s) @ w)


def constant(scores: Array, labels: Array) -> Method:
    share = (labels.sum() + 1) / (len(labels) + 2)
    return lambda s: np.full(len(s), share)


def raw(scores: Array, labels: Array) -> Method:
    return lambda s: s


@dataclass(frozen=True)
class Blocks:
    scores: Array
    counts: Array
    positives: Array

    @classmethod
    def of(cls, scores: Array, labels: Array) -> "Blocks":
        unique, where = np.unique(scores, return_inverse=True)
        counts = np.bincount(where, minlength=len(unique))
        positives = np.bincount(where, weights=labels, minlength=len(unique))
        return cls(unique, np.r_[0, np.cumsum(counts)], np.r_[0, np.cumsum(positives)])

    def max_min(self, added: int, label: float) -> Array:
        size = self.counts[None, :] - self.counts[:, None] + added
        total = self.positives[None, :] - self.positives[:, None] + label
        mean = np.divide(total, size, out=np.full(size.shape, np.inf), where=size > 0)
        smallest = np.minimum.accumulate(mean[:, ::-1], axis=1)[:, ::-1]
        return np.asarray(np.maximum.accumulate(smallest, axis=0))


def isotonic(scores: Array, labels: Array) -> Method:
    blocks = Blocks.of(scores, labels)
    fitted = np.diagonal(blocks.max_min(0, 0.0), offset=1)
    return lambda s: np.interp(s, blocks.scores, fitted)


def venn_abers(scores: Array, labels: Array) -> Method:
    blocks = Blocks.of(scores, labels)
    low, high = blocks.max_min(1, 0.0), blocks.max_min(1, 1.0)
    between = np.diagonal(high) / (1 - np.diagonal(low) + np.diagonal(high))
    tied_low, tied_high = np.diagonal(low, offset=1), np.diagonal(high, offset=1)
    tied = tied_high / (1 - tied_low + tied_high)

    def value(s: Array) -> Array:
        at = np.searchsorted(blocks.scores, s)
        inside = np.minimum(at, len(blocks.scores) - 1)
        return np.asarray(np.where(blocks.scores[inside] == s, tied[inside], between[at]))

    return value


METHODS: dict[str, Callable[[Array, Array], Method]] = {
    "raw": raw,
    "platt": platt,
    "beta": beta,
    "isotonic": isotonic,
    "venn_abers": venn_abers,
    "constant": constant,
}
RIVALS = ("beta", "isotonic", "venn_abers")
