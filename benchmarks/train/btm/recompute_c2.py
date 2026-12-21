import argparse
import bisect
import json
from pathlib import Path

import numpy as np

FIT_SHARE = 0.6
SEED = 0


def items(directory: Path, name: str) -> list[dict]:
    found: dict[tuple[str, int], dict] = {}
    for path in sorted(directory.glob("*.json")):
        shard = json.loads(path.read_text(encoding="utf-8"))
        for record in shard["records"]:
            for system, entry in record["systems"].items():
                if system.partition("+")[2] != name:
                    continue
                key = (shard["subset"], int(record["i"]))
                if key in found:
                    raise SystemExit(f"{key} appears twice")
                found[key] = {
                    "subset": key[0],
                    "i": key[1],
                    "label": int(record["label"]),
                    "score": entry.get("score"),
                    "error": entry.get("error"),
                }
    return [found[key] for key in sorted(found)]


def dev_b(rows: list[dict]) -> list[bool]:
    rng = np.random.default_rng(SEED)
    held = [True] * len(rows)
    for subset in sorted({r["subset"] for r in rows}):
        members = np.array([n for n, r in enumerate(rows) if r["subset"] == subset])
        for n in rng.permutation(members)[: round(FIT_SHARE * len(members))]:
            held[int(n)] = False
    return held


def balanced(rows: list[dict], cut: float) -> float:
    values = []
    for subset in sorted({r["subset"] for r in rows}):
        pos = [r["score"] >= cut for r in rows if r["subset"] == subset and r["label"] == 1]
        neg = [r["score"] < cut for r in rows if r["subset"] == subset and r["label"] == 0]
        if pos and neg:
            values.append((sum(pos) / len(pos) + sum(neg) / len(neg)) / 2)
    return 100 * sum(values) / len(values)


def auroc(rows: list[dict]) -> float:
    values = []
    for subset in sorted({r["subset"] for r in rows}):
        pos = [r["score"] for r in rows if r["subset"] == subset and r["label"] == 1]
        neg = sorted(r["score"] for r in rows if r["subset"] == subset and r["label"] == 0)
        if not pos or not neg:
            continue
        wins = sum(
            bisect.bisect_left(neg, s) + (bisect.bisect_right(neg, s) - bisect.bisect_left(neg, s)) / 2 for s in pos
        )
        values.append(wins / (len(pos) * len(neg)))
    return sum(values) / len(values)


def main() -> None:
    parser = argparse.ArgumentParser(description="Recompute one checkpoint's dev-B numbers from its raw shards")
    parser.add_argument("--shards", type=Path, required=True)
    parser.add_argument("--name", required=True)
    parser.add_argument("--cut", type=float, required=True)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    rows = items(args.shards, args.name)
    broken = [r for r in rows if r["error"] or r["score"] is None]
    if broken:
        raise SystemExit(f"{len(broken)} claims have no score, so the dev-B partition would move")
    held = [r for r, keep in zip(rows, dev_b(rows), strict=True) if keep]
    result = {
        "name": args.name,
        "claims": len(rows),
        "dev_b_claims": len(held),
        "cut": args.cut,
        "bacc": round(balanced(held, args.cut), 4),
        "auroc": round(auroc(held), 6),
    }
    if args.out:
        args.out.write_text(
            "".join(json.dumps({**r, "dev_b": keep}) + "\n" for r, keep in zip(rows, dev_b(rows), strict=True)),
            encoding="utf-8",
        )
    print(json.dumps(result))


if __name__ == "__main__":
    main()
