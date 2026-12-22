from __future__ import annotations

import argparse
import hashlib
import json
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab.pii import corpus, generator, operate, score
from lumen_lab.pii.operate import BOOTSTRAP_SEED, DRAWS
from lumen_lab.pii.score import DocScore, Found, Prepared
from lumen_lab.pii.tagger_quality import (
    BEST_RIVAL,
    RULES,
    SCORED_TRAPS,
    SPANS_SHA256,
    TARGET,
    Prototype,
    figures,
    read,
)

LARGE = "openmed-pii-small"
SMALL = TARGET
SHARDS = {
    "openmed32-0/openmed-pii-small.json": "29677432131c290004dab64caa70da940930678b6df53354e8155666471c0fbf",
    "openmed32-1/openmed-pii-small.json": "ae8715bc801b14692ee217ecdda94bcf22e417df68643a6505602b1bf38ded16",
    "openmed32-2/openmed-pii-small.json": "57126048ad4d39910c5c991ca3273fba48759a33c0e1f00611cf0b7f87be5b29",
    "openmed32-3/openmed-pii-small.json": "91d0d304f96ed8eb69b8a3daf5c35c300a92462c42e4fd5414775726e211efa8",
}
SPANS = f"spans-{SMALL}.json"
PRECISION_BAR = 0.85
GAIN = 0.05
NO_LOSS = ("address", "primary")
GAINS = ("name", "foreign")
BATCH = 500
TOLERANCE = 1e-12


def join(one: Sequence[Found], other: Sequence[Found]) -> list[Found]:
    return [*one, *other]


def decide(found: Mapping[str, float], small: Mapping[str, float], floors: Sequence[str]) -> dict[str, Any]:
    checks = {
        f"{key}_at_least_{PRECISION_BAR}": found[key] >= PRECISION_BAR for key in ("g_precision", "tab_precision")
    }
    checks |= {f"{key}_not_below_{SMALL}": found[key] >= small[key] for key in NO_LOSS}
    checks |= {f"{key}_at_least_{GAIN}_above_{SMALL}": found[key] - small[key] >= GAIN for key in GAINS}
    checks["at_most_10_trap_false_positives_per_1000"] = found["trap_fp_per_1000"] <= SCORED_TRAPS
    checks["every_floor"] = not floors
    return {"checks": checks, "floors_failed": list(floors), "passes": all(checks.values())}


class Table:
    def __init__(self, scores: Sequence[DocScore], docs: Sequence[Prepared]) -> None:
        self.kinds = sorted({e.kind for s in scores if s.half == "g" and s.stratum == "en" for e in s.entities})
        self.halves = [np.array([i for i, s in enumerate(scores) if s.half == half]) for half in ("g", "tab")]
        self.columns: dict[str, np.ndarray] = {}
        for row, (found, doc) in enumerate(zip(scores, docs, strict=True)):
            part = "foreign" if found.half == "g" and found.stratum != "en" else found.half
            cells = {
                f"{part}_right": found.right,
                f"{part}_redacted": found.redacted,
                f"{part}_harmless": found.redacted - found.right,
                f"{part}_characters": doc.alnum.bit_count(),
            }
            for entity in found.entities:
                if part == "tab" and not entity.direct:
                    continue
                key = {"g": entity.kind, "tab": "direct", "foreign": "foreign"}[part]
                cells[f"{key}_caught"] = cells.get(f"{key}_caught", 0) + entity.caught
                cells[f"{key}_total"] = cells.get(f"{key}_total", 0) + 1
            for key, value in cells.items():
                self.columns.setdefault(key, np.zeros(len(scores)))[row] = value

    def measure(self, weights: Sequence[np.ndarray]) -> dict[str, np.ndarray]:
        names = list(self.columns)
        matrix = np.stack([self.columns[name] for name in names], axis=1)
        total = sum(w @ matrix[rows] for w, rows in zip(weights, self.halves, strict=True))
        sums = dict(zip(names, np.asarray(total).T, strict=True))

        def share(top: str, bottom: str) -> np.ndarray:
            with np.errstate(invalid="ignore", divide="ignore"):
                return np.asarray(sums[top] / sums[bottom])

        g = np.nanmean([share(f"{kind}_caught", f"{kind}_total") for kind in self.kinds], axis=0)
        direct = share("direct_caught", "direct_total")
        out = {"primary": (g + direct) / 2, "g": g, "tab_direct": direct}
        out |= {f"{half}_precision": share(f"{half}_right", f"{half}_redacted") for half in ("g", "tab")}
        out |= {key: share(f"{key}_caught", f"{key}_total") for key in ("name", "address", "foreign")}
        for part in ("g", "tab", "foreign"):
            out[f"{part}_harmless_per_1000"] = 1000 * share(f"{part}_harmless", f"{part}_characters")
        return out

    def observed(self) -> dict[str, float]:
        values = self.measure([np.ones((1, len(rows))) for rows in self.halves])
        return {key: float(value[0]) for key, value in values.items()}


def compare(ours: Table, theirs: Table, draws: int = DRAWS, seed: int = BOOTSTRAP_SEED) -> dict[str, Any]:
    rng = np.random.default_rng(seed)
    parts: list[dict[str, np.ndarray]] = []
    for start in range(0, draws, BATCH):
        size = min(BATCH, draws - start)
        weights = [
            rng.multinomial(len(rows), np.full(len(rows), 1 / len(rows)), size=size).astype(float)
            for rows in ours.halves
        ]
        one, other = ours.measure(weights), theirs.measure(weights)
        parts.append({key: one[key] - other[key] for key in one})
    a, b = ours.observed(), theirs.observed()
    out = {}
    for key in a:
        low, high = np.nanquantile(np.concatenate([p[key] for p in parts]), (0.025, 0.975))
        out[key] = {"difference": a[key] - b[key], "low": float(low), "high": float(high)}
    return out


def agrees(table: Table, known: Mapping[str, float]) -> bool:
    found = table.observed()
    return all(abs(found[key] - value) <= TOLERANCE for key, value in known.items() if key in found)


def check(path: Path, expected: str) -> None:
    if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
        raise ValueError(f"{path.name} is not the stored file named in the plan")


def main() -> None:
    parser = argparse.ArgumentParser(prog="python -m lumen_lab.pii.tagger_joined")
    for name in ("design", "cache", "large", "small", "scores", "quality", "controls", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--rehearse", action="store_true", help="stop before the two taggers are joined")
    args = parser.parse_args()
    if args.out.exists():
        raise SystemExit("the joined taggers have a result already")
    for shard, expected in SHARDS.items():
        check(args.large / shard, expected)
    check(args.small / SPANS, SPANS_SHA256)
    controls = json.loads(args.controls.read_text(encoding="utf-8"))["figures"]
    known = {
        SMALL: json.loads(args.quality.read_text(encoding="utf-8"))["figures"],
        LARGE: controls[LARGE],
        RULES: controls[RULES],
    }
    systems = json.loads(args.scores.read_text(encoding="utf-8"))["systems"]
    docs = corpus.validation(args.cache, generator.VALIDATION_DOCUMENTS)
    prepared = [score.prepare(d) for d in docs]
    engine = Prototype(args.design)
    rules = {d.id: engine.rules(d.text) for d in docs}
    tags: dict[str, dict[str, list[Found]]] = {
        LARGE: read(args.large, docs)[LARGE],
        SMALL: read(args.small, docs)[SMALL],
        RULES: {},
    }
    found: dict[str, dict[str, list[Found]]] = {}
    tables: dict[str, Table] = {}
    for name, tagged in tags.items():
        found[name] = {d.id: engine.spans(d.text, rules[d.id], tagged.get(d.id, ())) for d in docs}
        scores = score.score_all(prepared, found[name])
        tables[name] = Table(scores, prepared)
        if figures(score.report(scores)) != known[name] or not agrees(tables[name], known[name]):
            raise SystemExit(f"{name} alone does not reproduce its committed figures")
        print(f"reproduced {name}", flush=True)
    if args.rehearse:
        print(json.dumps(compare(tables[SMALL], tables[RULES]), indent=2))
        return
    joined = {d.id: join(found[LARGE][d.id], found[SMALL][d.id]) for d in docs}
    scores = score.score_all(prepared, joined)
    report = score.report(scores)
    table = Table(scores, prepared)
    floors = operate.floors(report, systems[BEST_RIVAL], systems["lumen-main"])
    result: dict[str, Any] = {"documents": len(docs), "figures": {"joined": figures(report)} | known}
    result |= decide(result["figures"]["joined"], known[SMALL], floors)
    result["harmless_per_1000"] = {
        name: {key: value for key, value in one.observed().items() if key.endswith("_harmless_per_1000")}
        for name, one in ({"joined": table} | tables).items()
    }
    result["joined_minus"] = {name: compare(table, tables[name]) for name in (SMALL, RULES)}
    result["bootstrap"] = {"draws": DRAWS, "seed": BOOTSTRAP_SEED, "interval": 0.95}
    result["report"] = report
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps({k: v for k, v in result.items() if k != "report"}, indent=2))


if __name__ == "__main__":
    main()
