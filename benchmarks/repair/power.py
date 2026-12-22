import math

import numpy as np

SEED = 20261222
DRAWS = 300
Z = 2.2414
SENSITIVITY = 0.80
FALSE_SUPPORT = 0.30
DESIGN_EFFECT = 1.2
SHEETS = (150, 250)
MINIMUM = 100
QUESTIONS = (340, 2340)
DRAFTS = ((0.75, 1.6, 0.10), (0.60, 2.5, 0.20), (0.60, 2.5, 0.30))
YIELDS = (0.4, 0.7)
ERRORS = ((0.05, 0.01), (0.05, 0.02), (0.05, 0.05), (0.05, 0.08))


def wilson(share, n):
    scale = 1 + Z * Z / n
    centre = (share + Z * Z / (2 * n)) / scale
    half = Z * math.sqrt(share * (1 - share) / n + Z * Z / (4 * n * n)) / scale
    return centre - half, centre + half


def powered(labels, judged, everything):
    n, total = len(labels), len(everything)
    spread = judged.var()
    weight = 0.0
    if spread > 0:
        weight = float(np.clip(np.cov(labels, judged, bias=True)[0, 1] / spread / (1 + n / total), 0, 1))
    mean = labels.mean() - weight * (judged.mean() - everything.mean())
    variance = (labels - weight * judged).var() / n + weight**2 * everything.var() / total
    return mean, math.sqrt(variance * DESIGN_EFFECT)


def judge(rng, wrong):
    flagged = np.where(wrong, 1 - FALSE_SUPPORT, 1 - SENSITIVITY)
    return (rng.random(len(wrong)) < flagged).astype(float)


def run(rng, sheet, questions, released, length, dropped, repaired, wrong_drop, wrong_repair):
    drafted = 1 + rng.poisson(length - 1, questions)
    shown = rng.random(questions) < released
    rate = rng.beta(dropped * 2, (1 - dropped) * 2, questions)
    lost = np.minimum(rng.binomial(drafted, rate) * shown, drafted - 1)
    back = rng.binomial(lost, repaired)
    kept, fixed, total = int((drafted * shown - lost).sum()), int(back.sum()), int(drafted.sum())
    if fixed < 20:
        return fixed, fixed / total, False, False, False, False
    kept_wrong, fixed_wrong = rng.random(kept) < wrong_drop, rng.random(fixed) < wrong_repair
    kept_judged, fixed_judged = judge(rng, kept_wrong), judge(rng, fixed_wrong)
    a, b = min(sheet, kept), min(sheet, fixed)
    p0, s0 = powered(kept_wrong[:a].astype(float), kept_judged[:a], kept_judged)
    p1, s1 = powered(fixed_wrong[:b].astype(float), fixed_judged[:b], fixed_judged)
    share = fixed / total
    gain = share * (1 - p1)
    gain_error = math.hypot(math.sqrt(((back - share * drafted) ** 2).sum()) / total * (1 - p1), share * s1)
    h0, h1 = kept_wrong[:a].mean(), fixed_wrong[:b].mean()
    score = h1 - h0 + math.hypot(h0 - wilson(h0, a)[0], wilson(h1, b)[1] - h1)
    upper = max(p1 - p0 + Z * math.hypot(s0, s1), score)
    return (
        fixed,
        gain,
        fixed >= MINIMUM,
        gain >= 0.05 and gain - Z * gain_error > 0,
        fixed / (fixed + kept) * upper <= 0.01,
        p1 - p0 <= 0.02 and upper <= 0.05,
    )


def main():
    rng = np.random.default_rng(SEED)
    print("| Sheet per side | Questions | Released | Sentences | Dropped | Repair yield | Wrong, drop |", end="")
    print(" Wrong, repaired | Repaired | Gain | P(enough) | P(benefit) | P(rise) | P(gap) | P(all) |")
    print("| --- " * 15 + "|")
    for sheet, questions in ((SHEETS[0], QUESTIONS[0]), (SHEETS[0], QUESTIONS[1]), (SHEETS[1], QUESTIONS[1])):
        for draft in DRAFTS:
            for repaired in YIELDS:
                for wrong in ERRORS:
                    rows = np.array(
                        [run(rng, sheet, questions, *draft, repaired, *wrong) for _ in range(DRAWS)], float
                    )
                    every = rows[:, 2:].prod(axis=1).mean()
                    cells = [sheet, questions, *draft, repaired, *wrong, round(rows[:, 0].mean())]
                    cells += [f"{rows[:, 1].mean():.3f}"]
                    cells += [f"{v:.2f}" for v in (*rows[:, 2:].mean(axis=0), every)]
                    print("| " + " | ".join(map(str, cells)) + " |")


if __name__ == "__main__":
    main()
