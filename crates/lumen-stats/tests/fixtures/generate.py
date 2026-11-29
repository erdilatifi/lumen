import importlib.metadata
import importlib.util
import json
import math
from pathlib import Path

import numpy as np
from scipy import special, stats

HERE = Path(__file__).parent
SELF_IMPLEMENTED = "self-implemented reference"
EDGE = 1e-6
SPLIT = 0.05
MAX_BET = 0.5


def write(name: str, payload: dict) -> None:
    (HERE / name).write_text(json.dumps(payload, indent=1) + "\n", encoding="utf-8")


def special_fixture() -> dict:
    xs = [float(x) for x in np.logspace(-3, 6, 46)] + [0.5, 1.0, 1.5, 2.0, 3.0, 10.0, 100.5]
    shapes = [0.05, 0.5, 1.0, 2.5, 10.0, 75.0, 600.0, 4000.0, 10000.0]
    beta = []
    for a in shapes:
        for b in shapes:
            mean = a / (a + b)
            for x in sorted({1e-4, 0.01, 0.3, 0.7, 0.99, min(max(mean, 1e-6), 1 - 1e-6)}):
                beta.append({"a": a, "b": b, "x": x, "value": float(special.betainc(a, b, x))})
    ps = [1e-12, 1e-8, 1e-4, 0.001, 0.0125, 0.025, 0.05, 0.1, 0.3, 0.5, 0.7, 0.9, 0.975, 0.999, 1 - 1e-8]
    return {
        "source": f"scipy {__import__('scipy').__version__}",
        "ln_gamma": [{"x": x, "value": float(special.gammaln(x))} for x in xs],
        "beta_inc": beta,
        "normal_quantile": [{"p": p, "value": float(stats.norm.ppf(p))} for p in ps],
    }


def required_n(errors: int, alpha: float, delta: float) -> int:
    n = errors + 1
    while stats.binom.cdf(errors, n, alpha) > delta:
        n *= 2
    low, high = n // 2, n
    while high - low > 1:
        mid = (low + high) // 2
        if stats.binom.cdf(errors, mid, alpha) > delta:
            low = mid
        else:
            high = mid
    return max(high, errors + 1)


def binomial_fixture() -> dict:
    sizes = [1, 5, 30, 59, 60, 100, 459, 1000, 10000]
    deltas = [0.05, 0.025, 0.0125, 0.01, 0.005, 0.0025]
    rows = []
    for n in sizes:
        for k in sorted({k for k in (0, 1, 2, 5, 10, n // 2, n - 1, n) if 0 <= k <= n}):
            for delta in deltas:
                upper = 1.0 if k == n else float(stats.beta.ppf(1 - delta, k + 1, n - k))
                lower = 0.0 if k == 0 else float(stats.beta.ppf(delta, k, n - k + 1))
                probe = min(max((k + 0.5) / (n + 1), 1e-6), 1 - 1e-6)
                rows.append(
                    {
                        "k": k,
                        "n": n,
                        "delta": delta,
                        "upper": upper,
                        "lower": lower,
                        "p": probe,
                        "cdf": float(stats.binom.cdf(k, n, probe)),
                    }
                )
    planned = [
        {"errors": e, "alpha": a, "delta": d, "n": required_n(e, a, d)}
        for e in (0, 1, 2, 5)
        for a in (0.05, 0.0475, 0.01, 0.0095)
        for d in (0.025, 0.005)
    ]
    return {"source": f"scipy {__import__('scipy').__version__}", "rows": rows, "required_n": planned}


def ppi_reference(y: np.ndarray, f: np.ndarray, fu: np.ndarray, level: float) -> dict:
    n, big_n = len(y), len(fu)
    covariance = float(np.mean((y - y.mean()) * (f - f.mean())))
    pooled = np.concatenate([f, fu])
    pooled_variance = float(np.var(pooled, ddof=1))
    lam = 0.0 if pooled_variance == 0 else min(1.0, max(0.0, covariance / ((1 + n / big_n) * pooled_variance)))
    residual = y - lam * f
    estimate = lam * fu.mean() + residual.mean()
    std_error = math.sqrt(lam * lam * np.var(fu) / big_n + np.var(residual) / n)
    half = stats.norm.ppf((1 + level) / 2) * std_error
    return {"estimate": estimate, "lambda": lam, "std_error": std_error, "lower": estimate - half, "upper": estimate + half}


def ppi_fixture() -> dict:
    rng = np.random.default_rng(20261124)
    cases = []
    for n, big_n, noise in ((40, 400, 0.3), (200, 5000, 0.15), (25, 2000, 0.6)):
        truth = rng.uniform(size=n + big_n)
        predictions = np.clip(truth + rng.normal(0, noise, size=n + big_n), 0, 1)
        y = (rng.uniform(size=n) < truth[:n]).astype(float)
        f, fu = predictions[:n], predictions[n:]
        result = ppi_reference(y, f, fu, 0.95)
        cases.append({"y": y.tolist(), "f_labelled": f.tolist(), "f_unlabelled": fu.tolist(), "level": 0.95, **result})
    return {"source": SELF_IMPLEMENTED, "note": ppi_source_note(cases), "cases": cases}


def ppi_source_note(cases: list[dict]) -> str:
    if importlib.util.find_spec("ppi_py") is None:
        return "ppi-python did not install; PPI++ mean written from Angelopoulos et al. 2023 (power tuning, clipped lambda)"
    import ppi_py

    worst = 0.0
    for case in cases:
        y, f, fu = (np.array(case[k]) for k in ("y", "f_labelled", "f_unlabelled"))
        estimate = float(np.ravel(ppi_py.ppi_mean_pointestimate(y, f, fu))[0])
        lower, upper = (float(np.ravel(v)[0]) for v in ppi_py.ppi_mean_ci(y, f, fu, alpha=1 - case["level"]))
        worst = max(worst, abs(estimate - case["estimate"]), abs(lower - case["lower"]), abs(upper - case["upper"]))
    if worst > 1e-12:
        raise SystemExit(f"ppi-python disagrees with the reference by {worst}")
    version = importlib.metadata.version("ppi-python")
    return f"written from Angelopoulos et al. 2023; estimate and interval match ppi-python {version} within {worst:.1e}"


def candidate_means(points: int) -> list[float]:
    geometric = points // 2
    uniform = points - geometric
    ratio = SPLIT / EDGE
    low = [EDGE if geometric == 1 else EDGE * ratio ** (i / (geometric - 1)) for i in range(geometric)]
    high = [SPLIT + (1 - EDGE - SPLIT) * j / uniform for j in range(1, uniform + 1)]
    return low + high


def hedged_log_capital(xs: list[float], delta: float, points: int) -> list[float]:
    means = candidate_means(points)
    log_long = [0.0] * points
    log_short = [0.0] * points
    total, squared, variance = 0.0, 0.0, 0.25
    for t, x in enumerate(xs, start=1):
        bet = math.sqrt(2 * math.log(2 / delta) / (variance * t * math.log(t + 1)))
        for i, m in enumerate(means):
            log_long[i] += math.log(1 + min(bet, MAX_BET / m) * (x - m))
            log_short[i] += math.log(1 - min(bet, MAX_BET / (1 - m)) * (x - m))
        total += x
        mean = (0.5 + total) / (t + 1)
        squared += (x - mean) ** 2
        variance = (0.25 + squared) / (t + 1)
    out = []
    for long, short in zip(log_long, log_short):
        top = max(long, short)
        out.append(top + math.log(0.5 * math.exp(long - top) + 0.5 * math.exp(short - top)))
    return out


def betting_fixture() -> dict:
    rng = np.random.default_rng(7)
    streams = []
    for p, steps in ((0.01, 300), (0.3, 200), (0.05, 500)):
        xs = (rng.uniform(size=steps) < p).astype(float).tolist()
        streams.append({"p": p, "delta": 0.05, "points": 40, "xs": xs, "log_capital": hedged_log_capital(xs, 0.05, 40)})
    note = (
        "confseq did not install"
        if importlib.util.find_spec("confseq") is None
        else "confseq installed but its predictable-plug-in bets differ from this grid hedge"
    )
    return {
        "source": SELF_IMPLEMENTED,
        "note": note + "; hedged capital written from Waudby-Smith and Ramdas 2024, eq. (24)-(27)",
        "streams": streams,
    }


if __name__ == "__main__":
    write("special.json", special_fixture())
    write("binomial.json", binomial_fixture())
    write("ppi.json", ppi_fixture())
    write("betting.json", betting_fixture())
