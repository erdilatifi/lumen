import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "train" / "btm"))

import keep
import score_b2
from ablation import read

OLD, NEW = "closest3-gated", "whole450"
GAIN = 0.02
ROUNDS = 2000
SEED = 0
CLAIMS = 9585


def compare(shards: Path, claims: int = CLAIMS) -> dict[str, Any]:
    keep.require_dev([shards])
    subsets = read([shards])
    names = sorted({name for rows in subsets.values() for record in rows.values() for name in record["systems"]})
    found = {}
    for name in names:
        rows, _ = score_b2.rows_of(subsets, name)
        if len(rows["score"]) != claims:
            raise SystemExit(f"{name}: {len(rows['score'])} of {claims} claims have a score")
        held = ~score_b2.split(rows["subset"])
        measured = score_b2.measure(subsets, name)
        found[name] = {
            **{k: measured[k] for k in ("threshold", "bacc", "auroc", "rates")},
            "raw": {k: rows[k][held] for k in ("label", "score", "subset")},
        }
    low, high = interval(found[NEW]["raw"], found[OLD]["raw"])
    for name in names:
        gain = found[name]["auroc"] - found[OLD]["auroc"]
        found[name] |= {"gain": gain, "passes": bool(name == NEW and gain >= GAIN)}
    found[NEW]["ci95"] = [low, high]
    held_claims = len(found[NEW]["raw"]["label"])
    return {name: {k: v for k, v in f.items() if k != "raw"} for name, f in found.items()} | {
        "dev_b_claims": held_claims
    }


def interval(new: dict[str, np.ndarray], old: dict[str, np.ndarray]) -> tuple[float, float]:
    labels, subsets = new["label"], new["subset"]
    rng = np.random.default_rng(SEED)
    strata = [np.flatnonzero((subsets == s) & (labels == y)) for s in np.unique(subsets) for y in (0, 1)]
    draws = []
    for _ in range(ROUNDS):
        d = np.concatenate([rng.choice(s, len(s)) for s in strata if len(s)])
        draws.append(
            score_b2.auroc(labels[d], new["score"][d], subsets[d])
            - score_b2.auroc(labels[d], old["score"][d], subsets[d])
        )
    low, high = np.quantile(draws, [0.025, 0.975])
    return float(low), float(high)


def main() -> None:
    parser = argparse.ArgumentParser(description="Whole chunks against three sentences for one checker, on dev-B")
    parser.add_argument("--shards", type=Path, required=True)
    parser.add_argument("--claims", type=int, default=CLAIMS)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    result = compare(args.shards, args.claims)
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
