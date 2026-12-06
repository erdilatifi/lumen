import json
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

GRID = tuple(round(0.05 * i, 2) for i in range(10))
MIN_GAIN = 3
SUPPORTED_THRESHOLD = {"lexical": 0.6}
NLI_SUPPORTED_THRESHOLD = 0.5
LABEL_TYPE = "human-labelled (owner, single labeller, raw); exploratory choice of margin on a dev set"


@dataclass(frozen=True)
class Band:
    margin: float
    bad: int
    good: int

    @property
    def gain(self) -> int:
        return self.bad - self.good


@dataclass(frozen=True)
class Fit:
    verifier: str
    threshold: float
    margin: float
    bands: tuple[Band, ...]

    @property
    def at_edge(self) -> bool:
        return self.margin == GRID[-1]


def threshold(verifier: str) -> float:
    return SUPPORTED_THRESHOLD.get(verifier, NLI_SUPPORTED_THRESHOLD)


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    with path.open(encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def bands(scores: Iterable[float], labels: Iterable[str], t: float) -> tuple[Band, ...]:
    pairs = list(zip(scores, labels, strict=True))
    out = []
    for m in GRID:
        inside = [label for score, label in pairs if t <= score < t + m]
        good = sum(label == "supported" for label in inside)
        out.append(Band(m, len(inside) - good, good))
    return tuple(out)


def choose(found: tuple[Band, ...]) -> float:
    best = max(found, key=lambda b: (b.gain, -b.margin))
    return best.margin if best.gain >= MIN_GAIN else 0.0


def labels(claims: Iterable[Mapping[str, Any]]) -> dict[str, str]:
    return {row["id"]: row["label"] for row in claims}


def fit(scored: Iterable[Mapping[str, Any]], labels: Mapping[str, str]) -> list[Fit]:
    by_verifier: dict[str, list[tuple[float, str]]] = {}
    for row in scored:
        name = row["verifier"]
        guarded = row["verdict"] == "supported" and row.get("status") != "quoted" and not row.get("contradicted")
        kept = guarded and row["id"] in labels
        if name.endswith(" unguarded") or not kept:
            continue
        by_verifier.setdefault(name, []).append((float(row["score"]), labels[row["id"]]))
    fits = []
    for name, rows in sorted(by_verifier.items()):
        t = threshold(name)
        found = bands((s for s, _ in rows), (label for _, label in rows), t)
        fits.append(Fit(name, t, choose(found), found))
    return fits


def table(fits: Iterable[Fit]) -> str:
    lines = [
        "| Verifier | t | m | Band rows | Bad | Good | At grid edge |",
        "| --- | ---: | ---: | ---: | ---: | ---: | --- |",
    ]
    for f in fits:
        chosen = next(b for b in f.bands if b.margin == f.margin)
        cells = (f.verifier, f"{f.threshold:.2f}", f"{f.margin:.2f}", chosen.bad + chosen.good, chosen.bad)
        lines.append("| " + " | ".join(str(c) for c in (*cells, chosen.good, f.at_edge)) + " |")
    return "\n".join(lines)
