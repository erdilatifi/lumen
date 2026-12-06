import json
import re
from collections.abc import Callable
from pathlib import Path
from typing import Any

from lumen_lab.stats import clopper_pearson_upper, wilson

TOLERANCE = 1e-4
BLOCK = re.compile(r"<!-- table:(?P<name>[\w-]+) -->\n(?P<body>.*?)<!-- /table -->", re.S)


class Mismatch(ValueError):
    pass


def agree(what: str, stored: float, recomputed: float) -> float:
    if abs(stored - recomputed) > TOLERANCE:
        raise Mismatch(f"{what}: stored {stored} but recomputed {recomputed}")
    return recomputed


def load(root: Path, relative: str) -> Any:
    return json.loads((root / relative).read_text(encoding="utf-8"))


def table(header: list[str], rows: list[list[str]]) -> str:
    lines = [header, ["---"] * len(header), *rows]
    return "".join("| " + " | ".join(cells) + " |\n" for cells in lines)


def pct(value: float) -> str:
    return f"{100 * value:.1f}%"


def interval(estimate: dict[str, float]) -> str:
    return f"{estimate['value']:.3f} [{estimate['low']:.3f}, {estimate['high']:.3f}]"


def exact_context(root: Path) -> str:
    data = load(root, "benchmarks/results/exact-context.json")
    rows = []
    for split in ("constructed", "natural"):
        part = data[split]
        k, n = part["released_errors"], part["released_errors"] + part["released_clean"]
        stored = part["t10"]
        agree(f"{split} released errors", stored["k"], k)
        agree(f"{split} released", stored["n"], n)
        upper = agree(f"{split} T10 bound", stored["u"], clopper_pearson_upper(k, n, 0.05))
        rows.append(
            [
                split,
                data["label_types"][split],
                str(part["items"]),
                f"{k} of {n}",
                pct(k / n),
                pct(upper),
                part["t10_decision"],
            ]
        )
    header = ["Set", "Label type", "Items", "Context errors released", "Rate", "One-sided 95% upper", "T10"]
    return table(header, rows)


def certification(root: Path) -> str:
    data = load(root, "benchmarks/reference/t9.json")
    k, n = data["errors"], data["released"]
    rows = []
    for name in ("primary", "descriptive"):
        level = data[name]
        upper = agree(f"T9 {name} bound", level["upper"], clopper_pearson_upper(k, n, level["delta"]))
        rows.append(
            [
                level["preset"],
                pct(level["alpha"]),
                pct(level["delta"]),
                f"{n} of {data['answers']}",
                str(k),
                f"{upper:.4f}",
                "yes" if upper <= level["alpha"] else "no",
            ]
        )
    header = ["Preset", "alpha", "delta", "Released", "Errors", "Clopper-Pearson upper", "Upper within alpha"]
    return table(header, rows) + f"\nLabel type: {data['label_type']}. Recomputed from the committed counts only.\n"


def citation_audit(root: Path) -> str:
    data = load(root, "benchmarks/results/m25-citation-audit.json")
    rows = []
    for stratum, (agreed, items) in data["agreement"].items():
        low, high = wilson(agreed, items)
        rows.append([stratum, f"{agreed:,} / {items:,}", pct(agreed / items), f"[{pct(low)}, {pct(high)}]"])
    header = ["Stratum", "Agree", "Rate", "Wilson 95%"]
    return table(header, rows) + f"\nLabel type: {data['provenance']['Labels']}.\n"


def backends(root: Path) -> str:
    data = load(root, "benchmarks/bakeoff-v2/report.json")
    fires = {row["backend"]: row for row in data["fires"]}
    rows = []
    for name, result in data["backends"].items():
        fire = fires.get(name)
        if fire:
            k, n = fire["false_fires"], fire["human_supported"]
            share = agree(f"{name} false-fire share", fire["share"], k / n)
            low, high = wilson(k, n)
            agree(f"{name} false-fire low", fire["low"], low)
            agree(f"{name} false-fire high", fire["high"], high)
            guard = f"{k} of {n:,}, {pct(share)} [{pct(low)}, {pct(high)}]"
        else:
            guard = "not run"
        rows.append([name, interval(result["auroc"]), interval(result["aurc"]), guard])
    header = [
        "Backend",
        "Sentence AUROC [95% cluster bootstrap]",
        "AURC [95%]",
        "Guard false fires on supported, Wilson 95%",
    ]
    note = (
        f"\nLabel type: {data['label_type']}; {data['sentences']:,} sentences, {data['unsupported']} unsupported, "
        f"{data['sample']['groups']} clusters. AUROC and AURC intervals are stored, not recomputed: they need "
        "per-sentence scores.\n"
    )
    return table(header, rows) + note


TABLES: dict[str, Callable[[Path], str]] = {
    "exact-context": exact_context,
    "certification": certification,
    "citation-audit": citation_audit,
    "backends": backends,
}


def render(root: Path) -> dict[str, str]:
    return {name: build(root) for name, build in TABLES.items()}


def blocks(markdown: str) -> dict[str, str]:
    return {match["name"]: match["body"] for match in BLOCK.finditer(markdown)}


def check(paper: str, root: Path) -> list[str]:
    found = blocks(paper)
    findings = []
    for name, expected in render(root).items():
        if name not in found:
            findings.append(f"table {name}: no marked block")
        elif found[name].strip() != expected.strip():
            findings.append(f"table {name}: differs from the committed data")
    findings.extend(f"table {name}: unknown block" for name in sorted(found.keys() - TABLES.keys()))
    return findings
