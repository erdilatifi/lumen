from __future__ import annotations

import argparse
import bisect
import hashlib
import json
import re
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path
from types import ModuleType
from typing import Any

from lumen_lab.pii import corpus, generator, operate, run, score
from lumen_lab.pii.score import Found
from lumen_lab.pii.tagger import THRESHOLD
from lumen_lab.pii.worker import fingerprint

PROTOTYPE = {
    "engine": "aaf706cb87f4bbc4ed244414a304e5b2da81979d68f59e7e2638779364dfadb2",
    "engine2": "5668f14e3e1d09caf5607f9108be3543da5a61557ba18297e1b4c2d8014d9ce1",
}
NAMES = frozenset({"first_name", "last_name"})
ANCHORS = frozenset({"street_address", "postcode", "coordinate"})
PLACES = frozenset({"city", "state", "county", "country"})
NEAR = 25
TARGET = "ettin-68m-blocks"
TARGET_SHA256 = "4d37d061c91fd7584187dea30a023dbeb1f28d00d9460a7a10dfe16a38be629e"
SPANS_SHA256 = "07a4aeae16ae23df1d56a0c4d20dd136f468fad1a6ebec7952d310d7d02ef4c3"
RULES = "rules-only"
PRIMARY_BAR = 0.96
PRECISION_BAR = 0.80
SCORED_PRECISION = 0.85
SCORED_TRAPS = 10.0
BEST_RIVAL = "gliner2-fastino"
CONTROLS: dict[str, dict[str, float]] = {
    RULES: {
        "primary": 0.924,
        "g": 0.947,
        "g_precision": 0.996,
        "tab_direct": 0.900,
        "tab_precision": 0.955,
        "trap_fp_per_1000": 0.0,
    },
    "openmed-pii-small": {
        "primary": 0.981,
        "g": 0.977,
        "g_precision": 0.996,
        "tab_direct": 0.986,
        "tab_precision": 0.899,
        "trap_fp_per_1000": 0.0,
        "name": 0.965,
        "address": 0.934,
        "foreign": 0.893,
    },
    "openmed-small-cells-blocks": {"primary": 0.981},
    "openmed-small-rows-blocks": {"primary": 0.981},
    "openmed-small-rows-wide": {"primary": 0.981},
}


def sources(design: Path) -> dict[str, str]:
    text = design.read_text(encoding="utf-8").replace("\r\n", "\n")
    blocks = re.findall(r"^### `(engine2?)\.py`\n\n```python\n(.*?)^```$", text, re.S | re.M)
    if [name for name, _ in blocks] != ["engine", "engine2"]:
        raise ValueError("the design does not hold the two prototype files")
    return dict(blocks)


def prototype(design: Path) -> tuple[ModuleType, ModuleType]:
    modules = {}
    for name, source in sources(design).items():
        found = hashlib.sha256(source.encode("utf-8")).hexdigest()
        if found != PROTOTYPE[name]:
            raise ValueError(f"{name}.py in the design is {found}, not the pinned prototype")
        module = ModuleType(name)
        sys.modules[name] = module
        exec(compile(source, f"{name}.py", "exec"), module.__dict__)
        modules[name] = module
    return modules["engine"], modules["engine2"]


def select(tags: Sequence[Found], at: Any, threshold: float) -> list[Found]:
    kept = [t for t in tags if t[2] >= threshold]
    anchors = [t for t in kept if t[3] in ANCHORS]
    out: list[Found] = []
    for start, end, value, label in kept:
        near = any(abs(a[0] - end) < NEAR or abs(start - a[1]) < NEAR for a in anchors)
        if label in NAMES:
            out.append((at(start), at(end), value, "n"))
        elif label in ANCHORS or (label in PLACES and near):
            out.append((at(start), at(end), value, "a"))
    return out


class Prototype:
    def __init__(self, design: Path) -> None:
        self.engine, self.names = prototype(design)

    def rules(self, text: str) -> list[Found]:
        return list(self.engine.rules(text))

    def spans(self, text: str, rules: Sequence[Found], tags: Sequence[Found]) -> list[Found]:
        view, original = self.engine.view(text)

        def at(index: int) -> int:
            return bisect.bisect_left(original, index)

        found = [(at(a), at(b), s, k) for a, b, s, k in rules]
        found += self.names.names(view, select(tags, at, THRESHOLD))
        found += self.names.cues(view, 1)
        found += self.names.spread(view, found)
        return [(original[a], original[b - 1] + 1, s, k) for a, b, s, k in found if b > a]


def figures(report: Mapping[str, Any]) -> dict[str, float]:
    types = report["g"]["types"]
    return {
        "primary": report["primary"],
        "g": report["halves"]["g"],
        "g_precision": report["g"]["precision"],
        "tab_direct": report["halves"]["tab"],
        "tab_precision": report["tab"]["precision"],
        "trap_fp_per_1000": report["g"]["trap_fp_per_1000"],
        "name": types["name"]["recall"],
        "address": types["address"]["recall"],
        "foreign": report["foreign"]["caught_recall"],
    }


def misses(name: str, found: Mapping[str, float]) -> list[str]:
    return [
        f"{name}: {key} is {found[key]:.3f}, not {value:.3f}"
        for key, value in CONTROLS[name].items()
        if round(found[key], 3) != value
    ]


def decide(report: Mapping[str, Any], systems: Mapping[str, Any]) -> dict[str, Any]:
    found = figures(report)
    gate = {
        "primary_at_least_0.96": found["primary"] >= PRIMARY_BAR,
        "g_precision_at_least_0.80": found["g_precision"] >= PRECISION_BAR,
        "tab_precision_at_least_0.80": found["tab_precision"] >= PRECISION_BAR,
    }
    later = {
        "precision_at_least_0.85_on_both_halves": min(found["g_precision"], found["tab_precision"]) >= SCORED_PRECISION,
        "at_most_10_trap_false_positives_per_1000": found["trap_fp_per_1000"] <= SCORED_TRAPS,
        "floors_failed": operate.floors(report, systems[BEST_RIVAL], systems["lumen-main"]),
    }
    return {"gate": gate, "passes": all(gate.values()), "section_10": later}


def read(directory: Path, docs: Sequence[score.Doc]) -> dict[str, dict[str, list[Found]]]:
    out = {}
    for prediction in run.load(directory):
        replies = prediction["docs"]
        wrong = [d.id for d in docs if d.id not in replies or replies[d.id]["text"] != fingerprint(d.text)]
        if wrong:
            raise ValueError(f"{prediction['system']} did not read the scored text in {len(wrong)} documents")
        out[prediction["system"]] = {d.id: [(s[0], s[1], s[2], s[3]) for s in replies[d.id]["spans"]] for d in docs}
    return out


def check_build(measured: Path, spans: Path) -> dict[str, Any]:
    record = json.loads(measured.read_text(encoding="utf-8"))
    if record["name"] != TARGET or record["sha256"] != TARGET_SHA256:
        raise ValueError("the measurement is not of the build under test")
    if hashlib.sha256((spans / f"spans-{TARGET}.json").read_bytes()).hexdigest() != SPANS_SHA256:
        raise ValueError("the spans are not the ones of the counted run")
    return {"name": TARGET, "sha256": TARGET_SHA256, "spans_sha256": SPANS_SHA256, "threshold": THRESHOLD}


def main() -> None:
    parser = argparse.ArgumentParser(prog="python -m lumen_lab.pii.tagger_quality")
    parser.add_argument("stage", choices=("controls", "target"))
    parser.add_argument("--design", type=Path, required=True)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--spans", type=Path, required=True)
    parser.add_argument("--scores", type=Path, required=True)
    parser.add_argument("--measured", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    controls = args.out / "controls.json"
    if args.stage == "target":
        if not controls.exists() or json.loads(controls.read_text(encoding="utf-8"))["misses"]:
            raise SystemExit("the controls have not reproduced the known figures")
        if (args.out / "quality.json").exists():
            raise SystemExit("the build has a result already")
    docs = corpus.validation(args.cache, generator.VALIDATION_DOCUMENTS)
    prepared = [score.prepare(d) for d in docs]
    engine = Prototype(args.design)
    rules = {d.id: engine.rules(d.text) for d in docs}
    tagged = read(args.spans, docs)

    def scored(name: str) -> dict[str, Any]:
        tags = {} if name == RULES else tagged[name]
        found = {d.id: engine.spans(d.text, rules[d.id], tags.get(d.id, ())) for d in docs}
        print(f"scored {name}", flush=True)
        return score.report(score.score_all(prepared, found))

    args.out.mkdir(parents=True, exist_ok=True)
    if args.stage == "controls":
        results = {name: figures(scored(name)) for name in CONTROLS}
        failed = [m for name, found in results.items() for m in misses(name, found)]
        result: dict[str, Any] = {"documents": len(docs), "figures": results, "misses": failed}
        target = controls
    else:
        build = check_build(args.measured, args.spans)
        report = scored(TARGET)
        systems = json.loads(args.scores.read_text(encoding="utf-8"))["systems"]
        result = {"build": build, "documents": len(docs), "figures": figures(report)}
        result |= decide(report, systems) | {"report": report}
        target = args.out / "quality.json"
    target.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps({k: v for k, v in result.items() if k != "report"}, indent=2))


if __name__ == "__main__":
    main()
