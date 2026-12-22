import argparse
import json
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

import keep
import numpy as np

SHARDS = Path(__file__).resolve().parents[1] / "results" / "aggrefact-2026-12-13-combiner-run1-shards"
EXCLUDED = "RAGTruth"
BANDS = ((0.1, 0.95), (0.1, 0.99), (0.05, 0.99))
RIGHT = (0.66, 0.68, 0.70, 0.72, 0.74, 0.76)
UNCHECKED = {"not_checkable", "unsupported_language"}
DRAWS = 1000
SEED = 20261222


def load(directory: Path) -> list[dict[str, Any]]:
    keep.require_dev([directory])
    rows = []
    for path in sorted(directory.glob("*.json")):
        shard = json.loads(path.read_text(encoding="utf-8"))
        (system,) = shard["systems"]
        for record in shard["records"]:
            entry = record["systems"][system]
            if entry["error"] is None and entry["score"] is not None:
                rows.append({**record, "subset": shard["subset"], "entry": entry})
    return sorted(rows, key=lambda r: (r["subset"], r["i"]))


def refused(sentence: dict[str, Any]) -> bool:
    return sentence["verdict"] != "supported" and any(r.endswith("_mismatch") for r in sentence["reasons"])


def checkable(sentence: dict[str, Any]) -> bool:
    return not UNCHECKED & set(sentence["reasons"])


def sent(row: dict[str, Any], band: tuple[float, float]) -> int:
    low, high = band
    return sum(low <= s["score"] < high and checkable(s) and not refused(s) for s in row["entry"]["sentences"])


def bacc_change(change: np.ndarray, cells: np.ndarray) -> float:
    return float(100 * (np.bincount(cells, change) / np.bincount(cells)).mean())


def half_width(change: np.ndarray, cells: np.ndarray, documents: np.ndarray) -> float:
    sizes = np.bincount(cells)
    means = np.bincount(cells, change) / sizes
    influence = (change - means[cells]) / sizes[cells] / len(sizes)
    return float(196 * np.sqrt((np.bincount(documents, influence) ** 2).sum()))


def power(rows: list[dict[str, Any]], band: tuple[float, float], rng: np.random.Generator) -> dict[str, Any]:
    labels = np.array([r["label"] for r in rows])
    local = np.array([r["entry"]["pred"] for r in rows]) == labels
    cells = np.unique([f"{r['subset']}:{r['label']}" for r in rows], return_inverse=True)[1]
    documents = np.unique([f"{r['subset']}:{r['doc_chars']}" for r in rows], return_inverse=True)[1]
    open_ = np.array([sent(r, band) > 0 and not any(map(refused, r["entry"]["sentences"])) for r in rows])
    steps = []
    for right in RIGHT:
        expected = np.where(open_, right - local, 0.0)
        gains, halves = [], []
        for _ in range(DRAWS):
            judged = rng.random(len(rows)) < right
            change = np.where(open_, judged.astype(float) - local, 0.0)
            gains.append(bacc_change(change, cells))
            halves.append(half_width(change, cells, documents))
        passed = np.array(gains) > np.array(halves)
        steps.append(
            {
                "judge_right": right,
                "gain": round(bacc_change(expected, cells), 2),
                "half_width": round(float(np.mean(halves)), 2),
                "pass_k1": round(float(passed.mean()), 3),
            }
        )
    return {
        "band": list(band),
        "claims_sent": round(float(np.mean([sent(r, band) > 0 for r in rows])), 3),
        "local_right_on_open_claims": round(float(local[open_].mean()), 3),
        "local_bacc": round(bacc_change(local.astype(float), cells), 2),
        "perfect_judge_bacc": round(bacc_change(np.where(open_, 1.0, local), cells), 2),
        "steps": steps,
    }


def report(directory: Path) -> dict[str, Any]:
    rows = load(directory)
    second = keep.dev_b(rows)
    rng = np.random.default_rng(SEED)
    out: dict[str, Any] = {"seed": SEED, "draws": DRAWS, "sets": {}}
    for name, excluded in (("eleven_subsets", None), ("without_ragtruth", EXCLUDED)):
        part_a = [r for r, b in zip(rows, second, strict=True) if not b and r["subset"] != excluded]
        part_b = [r for r, b in zip(rows, second, strict=True) if b and r["subset"] != excluded]
        out["sets"][name] = {
            "dev_a_claims": len(part_a),
            "dev_b_claims": len(part_b),
            "dev_a_calls_widest_band": sum(sent(r, BANDS[-1]) for r in part_a),
            "dev_b_checkable_sentences": sum(checkable(s) for r in part_b for s in r["entry"]["sentences"]),
            "dev_b": [power(part_b, band, rng) for band in BANDS],
        }
    return out


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--shards", type=Path, default=SHARDS)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.out.write_text(json.dumps(report(args.shards), indent=1) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
