import argparse
import json
import math
import random
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read

TARGET = 0.95
Z = 1.645
ROUNDS = 2000


def wilson_low(right: int, total: int) -> float:
    if total == 0:
        return 0.0
    p = right / total
    centre = p + Z * Z / (2 * total)
    spread = Z * math.sqrt(p * (1 - p) / total + Z * Z / (4 * total * total))
    return (centre - spread) / (1 + Z * Z / total)


def points(subsets: dict[str, dict[int, dict[str, Any]]], system: str) -> list[tuple[str, float, int]]:
    out = []
    for subset, rows in sorted(subsets.items()):
        for row in rows.values():
            entry = row["systems"].get(system)
            if entry and entry.get("score") is not None and not entry.get("error"):
                out.append((subset, float(entry["score"]), int(row["label"])))
    return out


def fit(rows: list[tuple[str, float, int]]) -> dict[str, Any]:
    ranked = sorted((s, label) for _, s, label in rows)
    n = len(ranked)
    positives_from = [0] * (n + 1)
    for i in range(n - 1, -1, -1):
        positives_from[i] = positives_from[i + 1] + ranked[i][1]
    starts = [i for i in range(n) if i == 0 or ranked[i][0] != ranked[i - 1][0]]
    high = None
    for i in starts:
        if wilson_low(positives_from[i], n - i) >= TARGET:
            high = ranked[i][0]
            break
    ends = [i for i in range(n) if i == n - 1 or ranked[i][0] != ranked[i + 1][0]]
    low = None
    for i in reversed(ends):
        total = i + 1
        negatives = total - (positives_from[0] - positives_from[i + 1])
        if wilson_low(negatives, total) >= TARGET:
            low = ranked[i][0]
            break
    if high is not None and low is not None and low >= high:
        low = None
    return {"supported_at": high, "unsupported_at": low, "claims": len(rows)}


def decide(score: float, cut: dict[str, Any]) -> int | None:
    if cut["supported_at"] is not None and score >= cut["supported_at"]:
        return 1
    if cut["unsupported_at"] is not None and score <= cut["unsupported_at"]:
        return 0
    return None


def measure(rows: list[tuple[str, float, int]], cut: dict[str, Any]) -> tuple[float, float | None, int]:
    decided = [(decide(s, cut), label) for _, s, label in rows]
    decided = [(p, label) for p, label in decided if p is not None]
    coverage = len(decided) / len(rows) if rows else 0.0
    accuracy = sum(p == label for p, label in decided) / len(decided) if decided else None
    return coverage, accuracy, len(decided)


def interval(rows: list[tuple[str, float, int]], cut: dict[str, Any]) -> dict[str, list[float] | None]:
    rng = random.Random(0)
    coverages, accuracies = [], []
    for _ in range(ROUNDS):
        sample = [rows[rng.randrange(len(rows))] for _ in rows]
        coverage, accuracy, _ = measure(sample, cut)
        coverages.append(coverage)
        if accuracy is not None:
            accuracies.append(accuracy)

    def bounds(values: list[float]) -> list[float] | None:
        if len(values) < ROUNDS // 2:
            return None
        values = sorted(values)
        return [values[int(0.025 * len(values))], values[int(0.975 * len(values)) - 1]]

    return {"coverage": bounds(coverages), "accuracy": bounds(accuracies)}


def report(rows: list[tuple[str, float, int]], cut: dict[str, Any]) -> dict[str, Any]:
    coverage, accuracy, decided = measure(rows, cut)
    subsets = {}
    for name in sorted({s for s, _, _ in rows}):
        part = [r for r in rows if r[0] == name]
        c, a, d = measure(part, cut)
        subsets[name] = {"claims": len(part), "decided": d, "coverage": c, "accuracy": a}
    return {
        "claims": len(rows),
        "decided": decided,
        "coverage": coverage,
        "accuracy": accuracy,
        "ci95": interval(rows, cut),
        "subsets": subsets,
    }


def pct(value: float | None) -> str:
    return "" if value is None else f"{100 * value:.1f}"


def span(values: list[float] | None) -> str:
    return "" if values is None else f"{100 * values[0]:.1f} to {100 * values[1]:.1f}"


def markdown(result: dict[str, Any]) -> str:
    lines = [
        f"# Selective prediction on LLM-AggreFact {result['split']}",
        "",
        f"Cut-offs fitted on dev: a side decides only if the one-sided 95% Wilson lower bound of its accuracy on dev is at least {TARGET:.2f}. Everything between the cut-offs is left undecided.",
        "",
        "| system | supported at score | unsupported at score | claims | coverage % | 95% CI | accuracy on decided % | 95% CI |",
        "| --- | ---: | ---: | ---: | ---: | --- | ---: | --- |",
    ]
    for name, entry in result["systems"].items():
        cut = entry["cutoffs"]
        low = "never" if cut["unsupported_at"] is None else f"{cut['unsupported_at']:.4f}"
        high = "never" if cut["supported_at"] is None else f"{cut['supported_at']:.4f}"
        lines.append(
            f"| {name} | {high} | {low} | {entry['claims']} | {pct(entry['coverage'])} | {span(entry['ci95']['coverage'])} "
            f"| {pct(entry['accuracy'])} | {span(entry['ci95']['accuracy'])} |"
        )
    for name, entry in result["systems"].items():
        lines += ["", f"## {name} by subset", "", "| subset | claims | decided | coverage % | accuracy on decided % |", "| --- | ---: | ---: | ---: | ---: |"]
        for subset, part in entry["subsets"].items():
            lines.append(f"| {subset} | {part['claims']} | {part['decided']} | {pct(part['coverage'])} | {pct(part['accuracy'])} |")
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Fit abstention cut-offs on AggreFact dev shards and apply them to another split")
    parser.add_argument("--dev", nargs="+", required=True, help="dev shard directories the cut-offs are fitted on")
    parser.add_argument("--shards", nargs="+", help="shard directories to apply the dev cut-offs to; dev itself when omitted")
    parser.add_argument("--system", action="append", required=True, help="dev system, or <system in --shards>=<dev system>")
    parser.add_argument("--split", default="dev")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    dev = read([Path(d) for d in args.dev])
    target = read([Path(d) for d in args.shards]) if args.shards else dev
    result: dict[str, Any] = {"split": args.split, "target": TARGET, "z": Z, "rounds": ROUNDS, "systems": {}}
    for spec in args.system:
        name, _, source = spec.partition("=")
        cut = fit(points(dev, source or name))
        result["systems"][name] = {"cutoffs": cut, **report(points(target, name), cut)}
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(markdown(result), encoding="utf-8", newline="\n")
    print(markdown(result))


if __name__ == "__main__":
    main()
