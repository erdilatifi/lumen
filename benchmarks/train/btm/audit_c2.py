import argparse
import json
import random
from collections import Counter
from pathlib import Path

CUT = 0.633825
TOTAL = 100
SEED = 0
NEEDED = 40
FAMILIES = (
    "swap_negation",
    "temporal_unit",
    "extrinsic",
    "partial",
    "opinion",
    "world_knowledge",
    "long_context",
    "joint_support",
    "multi_sentence",
    "paraphrase",
    "other",
)
DOUBTS = ("fine", "ambiguous", "label_wrong")


def direction(row: dict) -> str:
    return "false_rejection" if row["label"] == 1 else "false_acceptance"


def frame(items: Path) -> list[dict]:
    rows = [
        json.loads(line)
        for line in items.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    wrong = [r for r in rows if r["dev_b"] and (r["score"] >= CUT) != (r["label"] == 1)]
    return sorted(wrong, key=lambda r: (r["subset"], r["i"]))


def draw(items: Path, out: Path) -> None:
    wrong = frame(items)
    chosen = random.Random(SEED).sample(wrong, TOTAL)
    sample = [{k: r[k] for k in ("subset", "i", "label", "score")} for r in chosen]
    result = {
        "cut": CUT,
        "seed": SEED,
        "frame": len(wrong),
        "frame_directions": dict(Counter(direction(r) for r in wrong)),
        "sample": sample,
    }
    out.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8")


def tally(sample: Path, labels: Path, out: Path) -> None:
    drawn = {
        (r["subset"], r["i"]): r
        for r in json.loads(sample.read_text(encoding="utf-8"))["sample"]
    }
    rows = [
        json.loads(line)
        for line in labels.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    if {(r["subset"], r["i"]) for r in rows} != set(drawn) or len(rows) != TOTAL:
        raise SystemExit("the labels do not match the sample")
    if any(r["family"] not in FAMILIES or r["doubt"] not in DOUBTS for r in rows):
        raise SystemExit("unknown family or doubt")
    joined = [{**drawn[r["subset"], r["i"]], **r} for r in rows]
    counted = [r for r in joined if r["doubt"] != "label_wrong"]
    families = {f: sum(r["family"] == f for r in counted) for f in FAMILIES}
    largest = max((f for f in FAMILIES if f != "other"), key=lambda f: families[f])
    groups = {
        name: [r for r in joined if direction(r) == name]
        for name in ("false_rejection", "false_acceptance")
    }
    result = {
        "sampled": len(joined),
        "families": families,
        "largest": largest,
        "largest_count": families[largest],
        "needed": NEEDED,
        "second_round_allowed": families[largest] >= NEEDED,
        "doubt": {d: sum(r["doubt"] == d for r in joined) for d in DOUBTS},
        "by_direction": {
            name: {
                "sampled": len(group),
                "families": dict(
                    Counter(r["family"] for r in group if r["doubt"] != "label_wrong")
                ),
                "doubt": dict(Counter(r["doubt"] for r in group)),
            }
            for name, group in groups.items()
        },
        "by_subset": dict(sorted(Counter(r["subset"] for r in joined).items())),
        "score_zero": sum(r["score"] == 0.0 for r in joined),
    }
    out.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(result, indent=1))


def main() -> None:
    parser = argparse.ArgumentParser(description="Draw and tally the C2 miss audit")
    commands = parser.add_subparsers(dest="command", required=True)
    one = commands.add_parser("draw")
    one.add_argument("--items", type=Path, required=True)
    one.add_argument("--out", type=Path, required=True)
    two = commands.add_parser("tally")
    two.add_argument("--sample", type=Path, required=True)
    two.add_argument("--labels", type=Path, required=True)
    two.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.command == "draw":
        draw(args.items, args.out)
    else:
        tally(args.sample, args.labels, args.out)


if __name__ == "__main__":
    main()
