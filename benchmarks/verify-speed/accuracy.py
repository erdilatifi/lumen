import argparse
import json
from pathlib import Path
from typing import Any

from lumen_lab import bakeoff, cli, reference

XSMALL = "nli-deberta-v3-xsmall"
SMALL = "nli-deberta-v3-small"


def changed(before: list[dict[str, Any]], after: list[dict[str, Any]]) -> dict[str, Any]:
    pairs = [
        (a, b)
        for old, new in zip(before, after, strict=True)
        for a, b in zip(old["sentences"], new["sentences"], strict=True)
    ]
    transitions: dict[str, int] = {}
    for a, b in pairs:
        if a["verdict"] != b["verdict"]:
            key = f"{a['verdict']} to {b['verdict']}"
            transitions[key] = transitions.get(key, 0) + 1
    return {
        "sentences": len(pairs),
        "verdicts_changed": sum(transitions.values()),
        "transitions": transitions,
        "scores_moved_over_0.02": sum(abs(a["score"] - b["score"]) > 0.02 for a, b in pairs),
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--records", required=True)
    parser.add_argument("--before", required=True)
    parser.add_argument("--after", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    out = Path(args.out)
    sides = {"before": Path(args.before), "after": Path(args.after)}
    sample = cli.BAKEOFF / "sample.json"
    records, _ = cli.bakeoff_records(argparse.Namespace(records=args.records, sample=sample))
    ids = [r["id"] for r in reference.read_jsonl(Path(args.records))]
    chosen = {r["id"] for r in records}
    body: dict[str, Any] = {"bakeoff": {}, "changed": {}}
    full = reference.read_jsonl(sides["after"] / f"fit.{XSMALL}.reports.jsonl")
    found = {
        side: {
            label: reference.read_jsonl(folder / f"sample.{label}.reports.jsonl")
            for label in (XSMALL, SMALL, "lexical")
            if (folder / f"sample.{label}.reports.jsonl").exists()
        }
        for side, folder in sides.items()
    }
    found["after"][XSMALL] = [report for i, report in zip(ids, full, strict=True) if i in chosen]
    found["before"]["lexical"] = found["after"]["lexical"]
    for side, runs in found.items():
        clusters = bakeoff.table(records, runs)
        features = [
            bakeoff.Feature("s", 1.0, bakeoff.plain(XSMALL)),
            bakeoff.Feature("l", 1.0, bakeoff.plain("lexical")),
        ]
        body["bakeoff"][side] = {
            "backends": {label: bakeoff.metrics(clusters, label, XSMALL) for label in runs},
            "combiner": bakeoff.combiner(clusters, features, XSMALL),
        }
    for label in (XSMALL, SMALL):
        body["changed"][label] = changed(found["before"][label], found["after"][label])
    cli.write_json(out, body)
    print(json.dumps(reference.jsonable(body), indent=2))


if __name__ == "__main__":
    main()
