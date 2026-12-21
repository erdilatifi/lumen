import argparse
import json
import re
import sys
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "benchmarks" / "aggrefact"))
sys.path.insert(0, str(ROOT / "python"))

from ablation import read
from absence_eval import bacc, fit_rule, split

ROUNDS = 2000
SEED = 0
ITEMS = ROOT / "benchmarks" / "results" / "btm-c2-teacher-items.jsonl"
OLD_DEV_B = "old-dev-b"


def keyset(sets: dict, side: str) -> set[tuple[str, int]]:
    if side == OLD_DEV_B:
        items = [json.loads(line) for line in ITEMS.read_text(encoding="utf-8").splitlines()]
        return {(r["subset"], int(r["i"])) for r in items if r["dev_b"]}
    return {(subset, int(i)) for subset, pairs in sets[side].items() for i, _ in pairs}


def masks(keys: list[tuple[str, int]], sets: dict, hold: str) -> tuple[np.ndarray, np.ndarray]:
    fit, held = keyset(sets, "fit"), keyset(sets, hold)
    missing = len(held - set(keys)) + len(fit - set(keys))
    if missing:
        raise SystemExit(f"{missing} claims of the sets have no score: the read is inconclusive")
    return np.array([k in fit for k in keys]), np.array([k in held for k in keys])


def auroc(labels: np.ndarray, score: np.ndarray, subsets: np.ndarray) -> float:
    values = []
    for name in np.unique(subsets):
        here = subsets == name
        y, s = labels[here], score[here]
        if len(set(y.tolist())) < 2:
            continue
        order = np.argsort(s, kind="stable")
        ranks = np.empty(len(s))
        ranks[order] = np.arange(1, len(s) + 1)
        for value in np.unique(s):
            tied = s == value
            ranks[tied] = ranks[tied].mean()
        pos = y == 1
        values.append((ranks[pos].sum() - pos.sum() * (pos.sum() + 1) / 2) / (pos.sum() * (~pos).sum()))
    return float(np.mean(values))


def rates(labels: np.ndarray, preds: np.ndarray, subsets: np.ndarray) -> dict[str, list[float]]:
    out = {}
    for name in np.unique(subsets):
        here = subsets == name
        kept = preds[here & (labels == 1)]
        caught = 1 - preds[here & (labels == 0)]
        out[str(name)] = [round(100 * float(kept.mean()), 1), round(100 * float(caught.mean()), 1)]
    return out


def short(system: str) -> str:
    return system.partition("+")[2] or system


def rows_of(subsets: dict, system: str) -> tuple[dict[str, np.ndarray], list[tuple[str, int]]]:
    out: dict[str, list] = {"subset": [], "label": [], "score": [], "mass": []}
    keys = []
    for subset, by_index in sorted(subsets.items()):
        for index, record in sorted(by_index.items()):
            entry = record["systems"].get(system)
            if not entry or entry.get("error") or entry.get("score") is None:
                continue
            keys.append((subset, index))
            out["subset"].append(subset)
            out["label"].append(int(record["label"]))
            out["score"].append(float(entry["score"]))
            out["mass"].append(0.0)
    return {k: np.array(v) for k, v in out.items()}, keys


def measure(subsets: dict, system: str, sets: dict | None = None, side: str = "measure") -> dict:
    rows, keys = rows_of(subsets, system)
    if sets is None:
        fit = split(rows["subset"])
        hold = ~fit
    else:
        fit, hold = masks(keys, sets, side)
    threshold = fit_rule(rows, fit, False)[0]
    preds = (rows["score"] >= threshold).astype(float)
    return {
        "threshold": threshold,
        "claims": int(hold.sum()),
        "bacc": 100 * bacc(rows["label"][hold], preds[hold], rows["subset"][hold]),
        "auroc": auroc(rows["label"][hold], rows["score"][hold], rows["subset"][hold]),
        "rates": rates(rows["label"][hold], preds[hold], rows["subset"][hold]),
        "keys": [k for k, h in zip(keys, hold, strict=True) if h],
        "label": rows["label"][hold],
        "subset": rows["subset"][hold],
        "pred": preds[hold],
    }


def paired(first: list[dict], second: list[dict]) -> list[float]:
    keys = first[0]["keys"]
    for run in first + second:
        if run["keys"] != keys:
            raise SystemExit("runs were scored on different claims")
    labels, subsets = first[0]["label"], first[0]["subset"]
    rng = np.random.default_rng(SEED)
    strata = [np.flatnonzero((subsets == s) & (labels == y)) for s in np.unique(subsets) for y in (0, 1)]
    strata = [s for s in strata if len(s)]
    values = []
    for _ in range(ROUNDS):
        pick = np.concatenate([rng.choice(s, len(s)) for s in strata])
        a = np.mean([bacc(labels[pick], r["pred"][pick], subsets[pick]) for r in first])
        b = np.mean([bacc(labels[pick], r["pred"][pick], subsets[pick]) for r in second])
        values.append(100 * (a - b))
    return [float(np.quantile(values, 0.025)), float(np.quantile(values, 0.975))]


def main() -> None:
    parser = argparse.ArgumentParser(description="Dev-B scores of the B2 runs from aggrefact shards")
    parser.add_argument("--shards", nargs="+", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--sets", type=Path, help="fit and measure lists; the cut is fitted on fit")
    parser.add_argument("--hold", default="measure", choices=("measure", OLD_DEV_B))
    args = parser.parse_args()
    subsets = read(args.shards)
    sets = json.loads(args.sets.read_text(encoding="utf-8")) if args.sets else None
    systems = {name for by_index in subsets.values() for r in by_index.values() for name in r["systems"]}
    runs = {short(s): measure(subsets, s, sets, args.hold) for s in sorted(systems) if short(s).startswith("btm-")}
    groups: dict[str, list[str]] = {}
    for name in runs:
        groups.setdefault(re.sub(r"-s\d+$", "", name), []).append(name)
    mean = {g: {"bacc": float(np.mean([runs[n]["bacc"] for n in names])),
                "auroc": float(np.mean([runs[n]["auroc"] for n in names])),
                "seeds": {n: round(runs[n]["bacc"], 2) for n in names}} for g, names in groups.items()}
    comparisons = {}
    for size in ("small", "base", "modernbert", "large"):
        t, g = groups.get(f"btm-t-{size}"), groups.get(f"btm-g-{size}")
        if t and g:
            comparisons[size] = {"t_minus_g": mean[f"btm-t-{size}"]["bacc"] - mean[f"btm-g-{size}"]["bacc"],
                                 "interval": paired([runs[n] for n in t], [runs[n] for n in g])}
    noise = {f: mean[f"btm-g-base"]["bacc"] - mean[f"btm-g-base-{f}"]["bacc"]
             for f in ("f3", "f6") if f"btm-g-base-{f}" in mean and "btm-g-base" in mean}
    result = {
        "mean": mean,
        "arm_comparisons": comparisons,
        "flip_loss": noise,
        "runs": {n: {k: v for k, v in r.items() if k in ("threshold", "claims", "bacc", "auroc", "rates")}
                 for n, r in runs.items()},
    }
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: result[k] for k in ("mean", "arm_comparisons", "flip_loss")}, indent=2))


if __name__ == "__main__":
    main()
