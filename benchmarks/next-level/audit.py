"""Independent audit of the recorded dev scores of the shipped checker. Reads committed shards only.

No text is read, and neither the test nor the lock split.

Run from the repository root: python benchmarks/next-level/audit.py
"""

# ruff: noqa: E501

import math
import random
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))

from lumen_lab.learnsim.data import DEFAULT_SHARDS, load_pool  # noqa: E402

BINS = 15
PER_DATASET = 300
LOCAL = (20, 50, 200)
REPEATS = 5
NOISE_FLOOR = 0.055
CAP = 0.05


def logit(p):
    p = min(max(p, 1e-6), 1 - 1e-6)
    return math.log(p / (1 - p))


def sigmoid(x):
    return 1 / (1 + math.exp(-max(-500.0, min(500.0, x))))


def brier(ps, ys):
    return sum((p - y) ** 2 for p, y in zip(ps, ys, strict=True)) / len(ys)


def ece(ps, ys):
    """Expected calibration error over 15 equal-mass bins."""
    rows = sorted(zip(ps, ys, strict=True))
    size = math.ceil(len(rows) / BINS)
    parts = [rows[i : i + size] for i in range(0, len(rows), size)]
    return sum(abs(sum(p for p, _ in part) - sum(y for _, y in part)) for part in parts) / len(rows)


def auc(ps, ys):
    rows = sorted(zip(ps, ys, strict=True))
    ranks = 0.0
    i = 0
    while i < len(rows):
        j = i
        while j < len(rows) and rows[j][0] == rows[i][0]:
            j += 1
        ranks += sum(y for _, y in rows[i:j]) * (i + 1 + j) / 2
        i = j
    positive = sum(ys)
    return (ranks - positive * (positive + 1) / 2) / (positive * (len(ys) - positive))


def loss(scores, ys, a, b, mean, weight):
    penalty = weight * ((a - mean[0]) ** 2 + (b - mean[1]) ** 2) / 2
    return penalty + sum(
        max(a * s + b, 0) - (a * s + b) * y + math.log1p(math.exp(-abs(a * s + b)))
        for s, y in zip(scores, ys, strict=True)
    )


def platt(scores, ys, mean=(1.0, 0.0), weight=1.0):
    """Penalised logistic fit by Newton with step halving."""
    a, b = mean
    best = loss(scores, ys, a, b, mean, weight)
    for _ in range(50):
        g0, g1 = weight * (a - mean[0]), weight * (b - mean[1])
        h0, h1, h2 = weight, 0.0, weight
        for s, y in zip(scores, ys, strict=True):
            q = sigmoid(a * s + b)
            w = q * (1 - q)
            g0, g1 = g0 + (q - y) * s, g1 + q - y
            h0, h1, h2 = h0 + w * s * s, h1 + w * s, h2 + w
        det = h0 * h2 - h1 * h1
        da, db = (h2 * g0 - h1 * g1) / det, (h0 * g1 - h1 * g0) / det
        step = 1.0
        while step > 1e-6 and (new := loss(scores, ys, a - step * da, b - step * db, mean, weight)) > best:
            step /= 2
        if step <= 1e-6:
            break
        a, b, best = a - step * da, b - step * db, new
        if step * (abs(da) + abs(db)) < 1e-9:
            break
    return a, b


def mean_of(rows):
    return [sum(row[i] for row in rows) / len(rows) for i in range(len(rows[0]))]


def main():
    pool = load_pool(Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / DEFAULT_SHARDS)
    print("## Checker as shipped, per subset\n")
    print(
        "| Subset | n | truly supported | called supported | false-support risk | BAcc | AUC | Brier | ECE | Brier of the base rate |"
    )
    print("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    rows = []
    for name, claims in pool.items():
        ys, ss, pred = [c.label for c in claims], [c.score for c in claims], [c.pred for c in claims]
        base = sum(ys) / len(ys)
        called = [y for y, p in zip(ys, pred, strict=True) if p]
        tpr = sum(1 for y, p in zip(ys, pred, strict=True) if y and p) / sum(ys)
        tnr = sum(1 for y, p in zip(ys, pred, strict=True) if not y and not p) / (len(ys) - sum(ys))
        row = (
            base,
            len(called) / len(ys),
            1 - sum(called) / len(called),
            (tpr + tnr) / 2,
            auc(ss, ys),
            brier(ss, ys),
            ece(ss, ys),
            base * (1 - base),
        )
        rows.append(row)
        print(f"| {name} | {len(ys)} | " + " | ".join(f"{v:.3f}" for v in row) + " |")
    print(f"| **mean** | {sum(map(len, pool.values()))} | " + " | ".join(f"{v:.3f}" for v in mean_of(rows)) + " |")

    print("\n## Displayed probability after recalibration (Brier / ECE)\n")
    print(
        "`other data` fits on the ten other subsets. `local k` adds k labels of the subset, centred on that fit; its test rows are never among the first 200 drawn.\n"
    )
    print("| Subset | as shipped | slope | intercept | other data | " + " | ".join(f"local {k}" for k in LOCAL) + " |")
    print("| --- | --- | --- | --- | --- | " + " | ".join("---" for _ in LOCAL) + " |")
    rows = []
    for name, claims in pool.items():
        ys, ss = [c.label for c in claims], [logit(c.score) for c in claims]
        others = [
            c
            for other, d in pool.items()
            if other != name
            for c in random.Random(0).sample(d, min(len(d), PER_DATASET))
        ]
        fit = platt([logit(c.score) for c in others], [c.label for c in others])
        raw = [c.score for c in claims]
        moved = [sigmoid(fit[0] * s + fit[1]) for s in ss]
        row = [brier(raw, ys), ece(raw, ys), *fit, brier(moved, ys), ece(moved, ys)]
        for k in LOCAL:
            got = []
            for seed in range(REPEATS):
                order = list(range(len(claims)))
                random.Random(seed).shuffle(order)
                a, b = platt([ss[i] for i in order[:k]], [ys[i] for i in order[:k]], fit, 4.0)
                test = order[max(LOCAL) :]
                got.append(
                    (
                        brier([sigmoid(a * ss[i] + b) for i in test], [ys[i] for i in test]),
                        ece([sigmoid(a * ss[i] + b) for i in test], [ys[i] for i in test]),
                    )
                )
            row += mean_of(got)
        rows.append(row)
    for name, row in zip([*pool, "**mean**"], [*rows, mean_of(rows)], strict=True):
        pairs = " | ".join(f"{row[i]:.3f} / {row[i + 1]:.3f}" for i in range(6, len(row), 2))
        print(
            f"| {name} | {row[0]:.3f} / {row[1]:.3f} | {row[2]:.2f} | {row[3]:.2f} | {row[4]:.3f} / {row[5]:.3f} | {pairs} |"
        )

    print("\n## Error-free audit labels needed before a looser cut can be certified at the 5% cap\n")
    print("| Label-noise charge | Labels needed |")
    print("| --- | --- |")
    for charge in (0.0, 0.01, 0.02, 0.03, 0.04, NOISE_FLOOR):
        room = CAP - charge
        need = next(n for n in range(1, 10_000) if 1 - 0.05 ** (1 / n) <= room) if room > 0 else "never"
        print(f"| {charge} | {need} |")


main()
