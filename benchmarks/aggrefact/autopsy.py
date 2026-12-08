import argparse
import json
import os
import random
import sys
from collections import Counter
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read

TOTAL = 300
OWNER = 50
SEED = 0
CONFIDENT = 0.4
DOUBTS = ("fine", "ambiguous", "label_wrong")
CATEGORIES = {
    "joint_support": "jointly supported claim (multi-hop, summary fusion)",
    "multi_sentence": "multi-sentence claim failed by one weak sentence",
    "paraphrase": "paraphrase or abstraction",
    "extrinsic": "extrinsic addition (new entity, number, date)",
    "swap_negation": "swapped value or negation",
    "temporal_unit": "temporal, unit or version mismatch",
    "world_knowledge": "world knowledge needed",
    "partial": "partial support",
    "opinion": "opinion or uncheckable statement",
    "long_context": "evidence far away in a long document",
}


def errors(subsets: dict[str, dict[int, dict[str, Any]]], system: str) -> dict[tuple[str, int], list[dict[str, Any]]]:
    cells: dict[tuple[str, int], list[dict[str, Any]]] = {}
    for subset, rows in sorted(subsets.items()):
        wrong = []
        for index, record in sorted(rows.items()):
            entry = record["systems"].get(system)
            if entry and not entry.get("error") and int(entry["pred"]) != int(record["label"]):
                wrong.append(
                    {
                        "subset": subset,
                        "index": index,
                        "score": float(entry["score"]),
                        "pred": int(entry["pred"]),
                        "label": int(record["label"]),
                    }
                )
        wrong.sort(key=lambda r: (r["score"], r["index"]))
        for position, row in enumerate(wrong):
            cells.setdefault((subset, 3 * position // len(wrong)), []).append(row)
    return cells


def allocate(sizes: dict[tuple[str, int], int], total: int) -> dict[tuple[str, int], int]:
    everything = sum(sizes.values())
    total = min(total, everything)
    exact = {cell: total * size / everything for cell, size in sizes.items()}
    out = {cell: int(value) for cell, value in exact.items()}
    left = total - sum(out.values())
    for cell in sorted(exact, key=lambda c: (out[c] - exact[c], c))[:left]:
        out[cell] += 1
    return out


def draw(subsets: dict[str, dict[int, dict[str, Any]]], system: str) -> list[dict[str, Any]]:
    cells = errors(subsets, system)
    counts = allocate({cell: len(rows) for cell, rows in cells.items()}, TOTAL)
    rng = random.Random(SEED)
    chosen = [
        {**row, "tercile": cell[1]} for cell, rows in sorted(cells.items()) for row in rng.sample(rows, counts[cell])
    ]
    owner = {(r["subset"], r["index"]) for r in random.Random(SEED).sample(chosen, min(OWNER, len(chosen)))}
    return [{**r, "owner": (r["subset"], r["index"]) in owner} for r in chosen]


def confident(row: dict[str, Any]) -> bool:
    return abs(row["score"] - 0.5) >= CONFIDENT


def binomial_tail(k: int, n: int, p: float) -> float:
    from math import exp, lgamma, log, log1p

    if p <= 0.0:
        return 1.0 if k >= 0 else 0.0
    if p >= 1.0:
        return 1.0 if k >= n else 0.0
    return sum(
        exp(lgamma(n + 1) - lgamma(i + 1) - lgamma(n - i + 1) + i * log(p) + (n - i) * log1p(-p)) for i in range(k + 1)
    )


def solve(k: int, n: int, level: float) -> float:
    low, high = 0.0, 1.0
    for _ in range(60):
        middle = (low + high) / 2
        if binomial_tail(k, n, middle) > level:
            low = middle
        else:
            high = middle
    return low


def clopper_pearson(k: int, n: int) -> tuple[float, float]:
    return (0.0 if k == 0 else solve(k - 1, n, 0.975), 1.0 if k == n else solve(k, n, 0.025))


def share(k: int, n: int) -> dict[str, Any]:
    low, high = clopper_pearson(k, n) if n else (0.0, 1.0)
    return {"count": k, "of": n, "share": k / n if n else None, "ci95": [low, high]}


def summarise(labels: list[dict[str, Any]], sampled: list[dict[str, Any]]) -> dict[str, Any]:
    by_id = {(r["subset"], r["index"]): r for r in sampled}
    if {(r["subset"], r["index"]) for r in labels} != set(by_id) or len(labels) != len(by_id):
        raise SystemExit("autopsy.jsonl does not match the sample")
    for row in labels:
        if row["category"] not in CATEGORIES or row["label_doubt"] not in DOUBTS:
            raise SystemExit(f"unknown class in {row}")
    groups = {
        "all errors": labels,
        "confident errors": [r for r in labels if confident(by_id[r["subset"], r["index"]])],
        "supported claims rejected": [r for r in labels if by_id[r["subset"], r["index"]]["label"] == 1],
        "unsupported claims accepted": [r for r in labels if by_id[r["subset"], r["index"]]["label"] == 0],
    }
    out = {}
    for name, rows in groups.items():
        n = len(rows)
        doubts = Counter(r["label_doubt"] for r in rows)
        categories = Counter(r["category"] for r in rows)
        out[name] = {
            "claims": n,
            "doubt": {d: share(doubts[d], n) for d in DOUBTS},
            "wrong_or_ambiguous": share(doubts["ambiguous"] + doubts["label_wrong"], n),
            "category": {c: share(categories[c], n) for c in CATEGORIES},
        }
    return out


def cell(entry: dict[str, Any]) -> str:
    if entry["share"] is None:
        return ""
    low, high = entry["ci95"]
    return f"{100 * entry['share']:.1f} ({100 * low:.1f} to {100 * high:.1f})"


def markdown(result: dict[str, Any]) -> str:
    groups = result["groups"]
    names = list(groups)
    lines = [
        "# Error autopsy of M57 on LLM-AggreFact dev",
        "",
        f"System `{result['system']}`, run {', '.join(result['runs'])}. {result['errors']} wrong claims; "
        f"{groups['all errors']['claims']} sampled in proportion to subset and score tercile (seed {SEED}). "
        "Labels were assigned by a model from the claim and the document, with long documents cut to the sentences "
        "closest to the claim; no owner check is included yet. A confident error has a score of at most "
        f"{0.5 - CONFIDENT:.1f} or at least {0.5 + CONFIDENT:.1f}. Shares are percentages with Clopper-Pearson "
        "95% intervals, which cover sampling only and not labeller error.",
        "",
        "| | " + " | ".join(f"{n} (n={groups[n]['claims']})" for n in names) + " |",
        "| --- |" + " ---: |" * len(names),
    ]
    for doubt in DOUBTS:
        lines.append(f"| label {doubt} | " + " | ".join(cell(groups[n]["doubt"][doubt]) for n in names) + " |")
    lines.append(
        "| label wrong or ambiguous | " + " | ".join(cell(groups[n]["wrong_or_ambiguous"]) for n in names) + " |"
    )
    for category, title in CATEGORIES.items():
        lines.append(f"| {title} | " + " | ".join(cell(groups[n]["category"][category]) for n in names) + " |")
    return "\n".join(lines) + "\n"


def relabel(rows: list[dict[str, Any]], out: Path) -> None:
    from run import load_subset

    done = set()
    if out.exists():
        done = {(r["subset"], r["index"]) for r in map(json.loads, out.read_text(encoding="utf-8").splitlines())}
    tables: dict[str, list[dict[str, Any]]] = {}
    names = list(CATEGORIES)
    for number, row in enumerate(rows, 1):
        key = (row["subset"], row["index"])
        if key in done:
            continue
        subset = row["subset"]
        tables.setdefault(subset, load_subset(subset, "dev", os.environ.get("HF_TOKEN")))
        record = tables[subset][row["index"]]
        print(f"\n=== {number} of {len(rows)}: {subset} {row['index']} ===")
        print(f"\nDOCUMENT\n{record['doc']}\n\nCLAIM\n{record['claim']}\n")
        print("  ".join(f"{i}={name}" for i, name in enumerate(names)))
        category = names[int(input("class number: "))]
        supported = input("does the document support the claim? y, n, or a for ambiguous: ").strip().lower()
        if supported == "a":
            doubt = "ambiguous"
        else:
            doubt = "fine" if (supported == "y") == bool(record["label"]) else "label_wrong"
        entry = {"subset": subset, "index": row["index"], "category": category, "label_doubt": doubt}
        with out.open("a", encoding="utf-8", newline="\n") as handle:
            handle.write(json.dumps({**entry, "labeller": "owner"}) + "\n")


def kappa(first: list[str], second: list[str]) -> float | None:
    n = len(first)
    observed = sum(a == b for a, b in zip(first, second, strict=True)) / n
    left, right = Counter(first), Counter(second)
    expected = sum(left[k] * right[k] for k in left) / (n * n)
    return None if expected == 1 else (observed - expected) / (1 - expected)


def export() -> None:
    from run import load_subset

    out = []
    for subset, indices in json.loads(os.environ["IDS"]).items():
        rows = load_subset(subset, "dev", os.environ["HF_TOKEN"]) if indices else []
        for index in indices:
            out.append({"subset": subset, "index": index, "doc": rows[index]["doc"], "claim": rows[index]["claim"]})
    sys.stdout.write(json.dumps(out))


def read_lines(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line]


def main() -> None:
    parser = argparse.ArgumentParser(description="Sample, summarise and re-label the AggreFact error autopsy")
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("sample", "report"):
        command = commands.add_parser(name)
        command.add_argument("--shards", nargs="+", required=True)
        command.add_argument("--system", required=True)
        command.add_argument("--out", required=True)
    commands.choices["report"].add_argument("--labels", required=True)
    commands.add_parser("export")
    for name in ("relabel", "agreement"):
        command = commands.add_parser(name)
        command.add_argument("--ids", required=True)
        command.add_argument("--owner", required=True)
    commands.choices["agreement"].add_argument("--labels", required=True)
    args = parser.parse_args()
    if args.command == "export":
        export()
        return
    if args.command == "relabel":
        relabel(json.loads(Path(args.ids).read_text(encoding="utf-8")), Path(args.owner))
        return
    if args.command == "agreement":
        model = {(r["subset"], r["index"]): r for r in read_lines(Path(args.labels))}
        pairs = [(model[r["subset"], r["index"]], r) for r in read_lines(Path(args.owner))]
        for field in ("category", "label_doubt"):
            print(field, len(pairs), kappa([a[field] for a, _ in pairs], [b[field] for _, b in pairs]))
        return
    directories = [Path(d) for d in args.shards]
    subsets = read(directories)
    sampled = draw(subsets, args.system)
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    if args.command == "sample":
        out.write_text(json.dumps(sampled) + "\n", encoding="utf-8", newline="\n")
        print(len(sampled), "sampled", sum(confident(r) for r in sampled), "confident")
        return
    heads = [json.loads(p.read_text(encoding="utf-8")) for d in directories for p in sorted(d.glob("*.json"))]
    result = {
        "system": args.system,
        "runs": sorted({h["run"]["id"] for h in heads}),
        "errors": sum(len(rows) for rows in errors(subsets, args.system).values()),
        "groups": summarise(read_lines(Path(args.labels)), sampled),
    }
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(markdown(result), encoding="utf-8", newline="\n")
    print(markdown(result))


if __name__ == "__main__":
    main()
