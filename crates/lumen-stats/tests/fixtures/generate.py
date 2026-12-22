import importlib.metadata
import importlib.util
import json
import math
from pathlib import Path

import numpy as np
from scipy import optimize, special, stats

HERE = Path(__file__).parent
SELF_IMPLEMENTED = "self-implemented reference"
EDGE = 1e-6
SPLIT = 0.05
MAX_BET = 0.5


def write(path: Path, payload: dict) -> None:
    path.write_text(json.dumps(payload, indent=1) + "\n", encoding="utf-8")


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
    return {
        "estimate": estimate,
        "lambda": lam,
        "std_error": std_error,
        "lower": estimate - half,
        "upper": estimate + half,
    }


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
    if importlib.util.find_spec("ppi_py") is None:
        note = "ppi-python did not install; PPI++ mean written from Angelopoulos et al. 2023 (power tuning, clipped "
        note += "lambda)"
        return {"source": SELF_IMPLEMENTED, "note": note, "cases": cases}
    cases, worst = [ppi_package(case) for case in cases], 0.0
    for case in cases:
        y, f, fu = (np.array(case[k]) for k in ("y", "f_labelled", "f_unlabelled"))
        own = ppi_reference(y, f, fu, case["level"])
        worst = max(worst, *(abs(own[k] - case[k]) for k in own))
    if worst > 1e-12:
        raise SystemExit(f"ppi-python disagrees with the reference by {worst}")
    version = importlib.metadata.version("ppi-python")
    note = (
        f"estimate and interval from ppi-python {version} ppi_mean_pointestimate and ppi_mean_ci; lambda is the "
        "power-tuned value the package's estimate reproduces and std_error the package's half-width over the normal "
        f"quantile; the formulas of Angelopoulos et al. 2023 agree within {worst:.1e}"
    )
    return {"source": f"ppi-python {version}", "note": note, "cases": cases}


def ppi_package(case: dict) -> dict:
    import ppi_py

    y, f, fu = (np.array(case[k]) for k in ("y", "f_labelled", "f_unlabelled"))
    alpha = 1 - case["level"]
    estimate = float(np.ravel(ppi_py.ppi_mean_pointestimate(y, f, fu))[0])
    tuned = float(np.ravel(ppi_py.ppi_mean_pointestimate(y, f, fu, case["lambda"]))[0])
    if abs(tuned - estimate) > 1e-12:
        raise SystemExit(f"ppi-python does not reproduce its estimate at lambda {case['lambda']}")
    lower, upper = (float(np.ravel(v)[0]) for v in ppi_py.ppi_mean_ci(y, f, fu, alpha=alpha))
    std_error = (upper - lower) / 2 / float(stats.norm.ppf(1 - alpha / 2))
    return {**case, "estimate": estimate, "std_error": std_error, "lower": lower, "upper": upper}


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
    for long, short in zip(log_long, log_short, strict=True):
        top = max(long, short)
        out.append(top + math.log(0.5 * math.exp(long - top) + 0.5 * math.exp(short - top)))
    return out


def package_log_capital(xs: list[float], delta: float, points: int) -> list[float]:
    from confseq.betting import betting_mart
    from confseq.betting_strategies import lambda_predmix_eb

    x = np.array(xs)
    bets = lambda_predmix_eb(x, alpha=delta / 2)
    out = []
    for m in candidate_means(points):
        log_long = float(np.sum(np.log1p(np.minimum(bets, MAX_BET / m) * (x - m))))
        log_short = float(np.sum(np.log1p(-np.minimum(bets, MAX_BET / (1 - m)) * (x - m))))
        top = max(log_long, log_short)
        hedged = top + math.log(0.5 * math.exp(log_long - top) + 0.5 * math.exp(log_short - top))
        capital = float(betting_mart(x, m, alpha=delta, convex_comb=True, theta=0.5, trunc_scale=MAX_BET)[-1])
        if 0 < capital < math.inf and abs(math.log(capital) - hedged) > 1e-9:
            raise SystemExit(f"confseq betting_mart disagrees with its own bets at m={m}: {math.log(capital)} {hedged}")
        out.append(hedged)
    return out


def betting_fixture() -> dict:
    rng = np.random.default_rng(7)
    streams = []
    for p, steps in ((0.01, 300), (0.3, 200), (0.05, 500)):
        xs = (rng.uniform(size=steps) < p).astype(float).tolist()
        streams.append({"p": p, "delta": 0.05, "points": 40, "xs": xs, "log_capital": hedged_log_capital(xs, 0.05, 40)})
    if importlib.util.find_spec("confseq") is None:
        note = "confseq did not install; hedged capital written from Waudby-Smith and Ramdas 2024, eq. (24)-(27)"
        return {"source": SELF_IMPLEMENTED, "note": note, "streams": streams}
    worst = 0.0
    for stream in streams:
        own = stream["log_capital"]
        stream["log_capital"] = package_log_capital(stream["xs"], stream["delta"], stream["points"])
        worst = max(worst, *(abs(a - b) for a, b in zip(own, stream["log_capital"], strict=True)))
    if worst > 1e-9:
        raise SystemExit(f"confseq disagrees with the reference by {worst}")
    version = importlib.metadata.version("confseq")
    note = (
        f"bets from confseq {version} lambda_predmix_eb at alpha delta/2, hedged as betting_mart with convex_comb, "
        "theta 1/2 and trunc_scale 1/2, summed in log space because betting_mart's product overflows; checked against "
        "betting_mart wherever its capital is finite and positive, and against Waudby-Smith and Ramdas 2024, "
        f"eq. (24)-(27), within {worst:.1e}"
    )
    return {"source": f"confseq {version}", "note": note, "streams": streams}


MASK = (1 << 64) - 1


def logit(scores: np.ndarray) -> np.ndarray:
    return special.logit(np.clip(scores, EDGE, 1 - EDGE))


def platt_reference(scores: np.ndarray, labels: np.ndarray) -> np.ndarray:
    design = np.stack([logit(scores), np.ones(len(scores))], axis=1)
    prior = np.array([1.0, 0.0])

    def gradient(w: np.ndarray) -> np.ndarray:
        return design.T @ (special.expit(design @ w) - labels) + w - prior

    def hessian(w: np.ndarray) -> np.ndarray:
        p = special.expit(design @ w)
        return (design * (p * (1 - p))[:, None]).T @ design + np.eye(2)

    found = optimize.root(gradient, prior, jac=hessian, tol=1e-13)
    if np.abs(gradient(found.x)).max() > 1e-9:
        raise SystemExit(f"the Platt reference did not converge: {found.message}")
    return found.x


def spread(answer: str) -> int:
    state = 0xCBF29CE484222325
    for byte in answer.encode():
        state = ((state ^ byte) * 0x100000001B3) & MASK
    z = (state + 0x9E3779B97F4A7C15) & MASK
    z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK
    z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK
    return z ^ (z >> 31)


def display_reference(scores: np.ndarray, labels: np.ndarray, answers: list[str]) -> dict:
    ordered = sorted(set(answers), key=lambda a: (spread(a), a.encode()))
    fold_of = {answer: rank % 5 for rank, answer in enumerate(ordered)}
    fold = np.array([fold_of[a] for a in answers])
    shown = np.empty(len(scores))
    for held in range(5):
        slope, intercept = platt_reference(scores[fold != held], labels[fold != held])
        shown[fold == held] = special.expit(slope * logit(scores[fold == held]) + intercept)
    gain = (scores - labels) ** 2 - (shown - labels) ** 2
    index = np.array([ordered.index(a) for a in answers])
    totals = np.bincount(index, weights=gain - gain.mean())
    count = len(ordered)
    slope, intercept = platt_reference(scores, labels)
    return {
        "alpha": float(slope),
        "beta": float(intercept),
        "gain": float(gain.mean()),
        "standard_error": float(math.sqrt(count / (count - 1) * np.sum(totals**2)) / len(scores)),
    }


def display_fixture() -> dict:
    rng = np.random.default_rng(20261222)
    cases = []
    for n, size, slope, intercept in ((50, 1, 0.6, 2.5), (50, 3, 1.0, 0.0), (120, 4, 0.4, -1.5), (400, 5, 1.8, 0.7)):
        scores = rng.uniform(size=n)
        scores[:2] = 0.0, 1.0
        labels = (rng.uniform(size=n) < special.expit(slope * logit(scores) + intercept)).astype(float)
        answers = [f"réponse-{i // size}" for i in range(n)]
        cases.append(
            {
                "scores": scores.tolist(),
                "labels": labels.tolist(),
                "answers": answers,
                **display_reference(scores, labels, answers),
            }
        )
    return {"source": f"scipy {__import__('scipy').__version__}", "cases": cases}


FIXTURES = {
    "special": special_fixture,
    "binomial": binomial_fixture,
    "ppi": ppi_fixture,
    "betting": betting_fixture,
    "display": display_fixture,
}


def main(argv: list[str]) -> None:
    out = HERE
    if argv[:1] == ["--out"]:
        out, argv = Path(argv[1]), argv[2:]
    out.mkdir(parents=True, exist_ok=True)
    for name in argv or list(FIXTURES):
        write(out / f"{name}.json", FIXTURES[name]())


if __name__ == "__main__":
    import sys

    main(sys.argv[1:])
