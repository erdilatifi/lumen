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

CLAIMS = 9585
PASS = 74.0
NO_ANSWER = -1.0


def evaluate(shards: Path, claims: int = CLAIMS) -> dict[str, Any]:
    keep.require_dev([shards])
    subsets = read([shards])
    records = [record for rows in subsets.values() for record in rows.values()]
    if len(records) != claims:
        raise SystemExit(f"{len(records)} of {claims} claims were scored")
    names = sorted(records[0]["systems"])
    unanswered = dict.fromkeys(names, 0)
    for record in records:
        for name in names:
            entry = record["systems"][name]
            if entry["score"] is None:
                unanswered[name] += 1
                record["systems"][name] = {**entry, "score": NO_ANSWER, "error": None}
    prompts = {}
    for name in names:
        rows, _ = score_b2.rows_of(subsets, name)
        fit = score_b2.split(rows["subset"])
        measured = score_b2.measure(subsets, name)
        times = [record["systems"][name]["ms"] for record in records]
        prompts[name] = {
            "dev_a_auroc": score_b2.auroc(rows["label"][fit], rows["score"][fit], rows["subset"][fit]),
            **{key: measured[key] for key in ("threshold", "claims", "bacc", "auroc", "rates")},
            "no_answer": unanswered[name],
            "ms_median": float(np.median(times)),
            "ms_p95": float(np.quantile(times, 0.95)),
        }
    used = max(names, key=lambda name: prompts[name]["dev_a_auroc"])
    return {
        "used": used,
        "passes": bool(prompts[used]["bacc"] >= PASS),
        "cut": sum(record["cut"] for record in records),
        "prompts": prompts,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="The prompted Gemma on dev-B, with the prompt chosen on dev-A")
    parser.add_argument("--shards", type=Path, required=True)
    parser.add_argument("--claims", type=int, default=CLAIMS)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    result = evaluate(args.shards, args.claims)
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
