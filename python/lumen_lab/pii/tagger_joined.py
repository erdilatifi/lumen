from __future__ import annotations

import argparse
import hashlib
import json
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab.pii import corpus, generator, operate, score
from lumen_lab.pii.score import Found
from lumen_lab.pii.tagger_quality import (
    BEST_RIVAL,
    PRECISION_BAR,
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
GAIN = 0.05
NO_LOSS = ("address", "primary", "g_precision", "tab_precision")
GAINS = ("name", "foreign")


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


def check(path: Path, expected: str) -> None:
    if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
        raise ValueError(f"{path.name} is not the stored file named in the plan")


def main() -> None:
    parser = argparse.ArgumentParser(prog="python -m lumen_lab.pii.tagger_joined")
    for name in ("design", "cache", "large", "small", "scores", "quality", "controls", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    if args.out.exists():
        raise SystemExit("the joined taggers have a result already")
    for shard, expected in SHARDS.items():
        check(args.large / shard, expected)
    check(args.small / SPANS, SPANS_SHA256)
    known = {
        SMALL: json.loads(args.quality.read_text(encoding="utf-8"))["figures"],
        LARGE: json.loads(args.controls.read_text(encoding="utf-8"))["figures"][LARGE],
    }
    docs = corpus.validation(args.cache, generator.VALIDATION_DOCUMENTS)
    prepared = [score.prepare(d) for d in docs]
    engine = Prototype(args.design)
    tags = {LARGE: read(args.large, docs)[LARGE], SMALL: read(args.small, docs)[SMALL]}
    found: dict[str, dict[str, list[Found]]] = {}
    for name, tagged in tags.items():
        found[name] = {d.id: engine.spans(d.text, engine.rules(d.text), tagged[d.id]) for d in docs}
        if figures(score.report(score.score_all(prepared, found[name]))) != known[name]:
            raise SystemExit(f"{name} alone does not reproduce its committed figures")
        print(f"reproduced {name}", flush=True)
    joined = {d.id: join(found[LARGE][d.id], found[SMALL][d.id]) for d in docs}
    report = score.report(score.score_all(prepared, joined))
    systems = json.loads(args.scores.read_text(encoding="utf-8"))["systems"]
    floors = operate.floors(report, systems[BEST_RIVAL], systems["lumen-main"])
    result: dict[str, Any] = {"documents": len(docs), "figures": {"joined": figures(report)} | known}
    result |= decide(result["figures"]["joined"], known[SMALL], floors) | {"report": report}
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps({k: v for k, v in result.items() if k != "report"}, indent=2))


if __name__ == "__main__":
    main()
