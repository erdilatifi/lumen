import argparse
import json
import statistics
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))

from lumen_lab.aggrefact import auroc, balanced_accuracy, bootstrap, percentile

SUPPORTED_AT = 0.5
MARGINS = (0.45, 0.35, 0.25, 0.15, 0.1, 0.05, 0.0)
SHARES = (1.0, 0.75, 0.5)


def read(directories: list[Path]) -> dict[str, dict[int, dict[str, Any]]]:
    subsets: dict[str, dict[int, dict[str, Any]]] = {}
    for directory in directories:
        for path in sorted(directory.glob("*.json")):
            shard = json.loads(path.read_text(encoding="utf-8"))
            rows = subsets.setdefault(shard["subset"], {})
            for record in shard["records"]:
                merged = rows.setdefault(record["i"], {**record, "systems": {}})
                merged["systems"].update(record["systems"])
    return {name: rows for name, rows in subsets.items() if rows}


def sentence_ok(sentence: dict[str, Any], margin: float) -> bool:
    if sentence["verdict"] == "supported":
        return True
    low = sentence["verdict"] == "uncertain" and "low_margin" in sentence.get("reasons", [])
    return low and sentence["score"] >= SUPPORTED_AT + margin


def predict(entry: dict[str, Any], margin: float | None, share: float) -> int:
    sentences = entry.get("sentences")
    if margin is None or sentences is None:
        return int(entry["pred"])
    if not sentences:
        return 0
    held = sum(sentence_ok(s, margin) for s in sentences)
    return int(held >= share * len(sentences) - 1e-9)


def stats(rows: list[dict[str, Any]], system: str, margin: float | None, share: float) -> dict[str, Any]:
    labels = [r["label"] for r in rows]
    preds = [predict(r["systems"][system], margin, share) for r in rows]
    scores = [r["systems"][system]["score"] for r in rows]
    ms = [r["systems"][system]["ms"] for r in rows]
    positives = [p for label, p in zip(labels, preds, strict=True) if label == 1]
    negatives = [p for label, p in zip(labels, preds, strict=True) if label == 0]
    return {
        "n": len(rows),
        "bacc": balanced_accuracy(labels, preds),
        "auroc": None if None in scores else auroc(labels, scores),
        "recall_supported": sum(positives) / len(positives) if positives else None,
        "recall_unsupported": sum(1 - p for p in negatives) / len(negatives) if negatives else None,
        "p50_ms": percentile(ms, 0.5),
        "p95_ms": percentile(ms, 0.95),
        "errors": sum(1 for r in rows if r["systems"][system].get("error")),
        "preds": preds,
    }


def mean(values: list[float | None]) -> float | None:
    present = [v for v in values if v is not None]
    return statistics.fmean(present) if present and len(present) == len(values) else None


def summarise(subsets: dict[str, dict[int, dict[str, Any]]], base: str | None) -> dict[str, Any]:
    systems = sorted({s for rows in subsets.values() for r in rows.values() for s in r["systems"]})
    out: dict[str, Any] = {"systems": systems, "subsets": {}, "macro": {}, "rules": {}}
    for subset, by_index in sorted(subsets.items()):
        rows = [r for _, r in sorted(by_index.items()) if r["systems"].keys() >= set(systems)]
        entry: dict[str, Any] = {}
        for system in systems:
            entry[system] = stats(rows, system, None, 1.0)
        if base in systems:
            labels = [r["label"] for r in rows]
            for system in systems:
                if system != base:
                    gap = bootstrap(labels, entry[system]["preds"], entry[base]["preds"])
                    entry[system]["gain_ci"] = None if gap is None else (-gap[1], -gap[0])
        for system in systems:
            del entry[system]["preds"]
        out["subsets"][subset] = entry
    for system in systems:
        per = [out["subsets"][s][system] for s in out["subsets"]]
        out["macro"][system] = {
            key: mean([p[key] for p in per])
            for key in ("bacc", "auroc", "recall_supported", "recall_unsupported", "p50_ms", "p95_ms")
        }
        lumen_like = all("sentences" in r["systems"][system] for rows in subsets.values() for r in rows.values())
        if lumen_like:
            grid = {}
            for margin in MARGINS:
                for share in SHARES:
                    values = [
                        stats([r for _, r in sorted(rows.items())], system, margin, share)["bacc"]
                        for rows in subsets.values()
                    ]
                    grid[f"margin={margin} share={share}"] = mean(values)
            out["rules"][system] = grid
    return out


def pct(value: float | None) -> str:
    return "n/a" if value is None else f"{100 * value:.1f}"


def ms(value: float | None) -> str:
    return "n/a" if value is None else str(round(value))


def markdown(summary: dict[str, Any]) -> str:
    systems = summary["systems"]
    lines = ["# LLM-AggreFact ablation", "", "## Balanced accuracy by subset", ""]
    lines.append("| Subset | n | " + " | ".join(systems) + " |")
    lines.append("|---|---:|" + "---:|" * len(systems))
    for subset, entry in summary["subsets"].items():
        cells = []
        for system in systems:
            cell = pct(entry[system]["bacc"])
            ci = entry[system].get("gain_ci")
            if ci:
                cell += f" ({100 * ci[0]:+.1f} to {100 * ci[1]:+.1f})"
            cells.append(cell)
        lines.append(f"| {subset} | {entry[systems[0]]['n']} | " + " | ".join(cells) + " |")
    lines += [
        "",
        "## Averages over subsets",
        "",
        "| System | BAcc | AUROC | Supported kept | Unsupported caught | p50 ms | p95 ms |",
    ]
    lines.append("|---|---:|---:|---:|---:|---:|---:|")
    for system in systems:
        m = summary["macro"][system]
        auroc_text = "n/a" if m["auroc"] is None else format(m["auroc"], ".3f")
        lines.append(
            f"| {system} | {pct(m['bacc'])} | {auroc_text} | "
            f"{pct(m['recall_supported'])} | {pct(m['recall_unsupported'])} | "
            f"{ms(m['p50_ms'])} | {ms(m['p95_ms'])} |"
        )
    for system, grid in summary["rules"].items():
        lines += [
            "",
            f"## Decision rules for {system} (average balanced accuracy)",
            "",
            "| Margin | all sentences | 75% | 50% |",
        ]
        lines.append("|---:|---:|---:|---:|")
        for margin in MARGINS:
            row = [pct(grid[f"margin={margin} share={share}"]) for share in SHARES]
            lines.append(f"| {margin} | " + " | ".join(row) + " |")
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Compare checkers and Lumen variants on scored AggreFact shards")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--base")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    summary = summarise(read([Path(d) for d in args.shards]), args.base)
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.with_suffix(".json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(markdown(summary), encoding="utf-8", newline="\n")
    print(markdown(summary))


if __name__ == "__main__":
    main()
