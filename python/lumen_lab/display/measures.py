import numpy as np

from lumen_lab.display.methods import Array, logistic, platt_inputs

LOG_LOSS_EDGE = 0.001
ECE_BINS = 15
DEBIASED_BINS = 10
TABLE_BINS = 10
COVERAGES = tuple(round(0.1 * k, 1) for k in range(1, 11))
FLAT_SD = 1000.0


def brier(p: Array, y: Array) -> float:
    return float(((p - y) ** 2).mean())


def log_loss(p: Array, y: Array) -> float:
    q = np.clip(p, LOG_LOSS_EDGE, 1 - LOG_LOSS_EDGE)
    return float(-(y * np.log(q) + (1 - y) * np.log(1 - q)).mean())


def equal_mass(p: Array, bins: int) -> list[Array]:
    return [part for part in np.array_split(np.argsort(p, kind="stable"), bins) if len(part)]


def calibration_error(p: Array, y: Array) -> float:
    return float(sum(abs((p[part] - y[part]).sum()) for part in equal_mass(p, ECE_BINS)) / len(p))


def debiased_error(p: Array, y: Array) -> float:
    total = 0.0
    for part in equal_mass(p, DEBIASED_BINS):
        gap = p[part] - y[part]
        noise = gap.var(ddof=1) / len(gap) if len(gap) > 1 else 0.0
        total += len(gap) / len(p) * (gap.mean() ** 2 - noise)
    return float(np.sqrt(max(total, 0.0)))


def slope_intercept(p: Array, y: Array) -> tuple[float, float] | None:
    if np.ptp(p) == 0 or np.ptp(y) == 0:
        return None
    w = logistic(platt_inputs(p), y, np.zeros(2), np.full(2, FLAT_SD))
    return float(w[0]), float(w[1])


def reliability(p: Array, y: Array) -> Array:
    which = np.minimum((p * TABLE_BINS).astype(int), TABLE_BINS - 1)
    return np.column_stack([np.bincount(which, weights=w, minlength=TABLE_BINS) for w in (np.ones(len(p)), p, y)])


def risk_coverage(p: Array, y: Array) -> Array:
    values, where, counts = np.unique(-p, return_inverse=True, return_counts=True)
    expected = (np.bincount(where, weights=y, minlength=len(values)) / counts)[where]
    ranked = np.cumsum(1 - expected[np.argsort(-p, kind="stable")])
    kept = np.maximum(np.ceil(np.array(COVERAGES) * len(p) - 1e-9).astype(int), 1)
    return np.asarray(ranked[kept - 1] / kept)
