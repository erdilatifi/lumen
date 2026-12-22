import argparse
import csv
import hashlib
import io
import json
import random
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab.repair import units
from lumen_lab.repair.stats import SEED
from lumen_lab.repair.store import outside_repository

PER_SIDE = 150
SHORT_BUDGET_MS = 8_000
SHORT_MINIMUM = 100
CANDIDATE = "quote"
VALUES = ("yes", "no", "cannot tell")
COLUMNS = ("item", "supported", "helpful")
FILES = {"sheet": "sheet.md", "labels": "labels.csv", "key": "key.json", "seal": "seal.json"}
ZERO_WIDTH = "\u200b"
RUBRIC = """# Blind sheet

Label the highlighted sentence against the passages shown, without outside knowledge.

- supported: is the sentence fully supported by the passages shown? A sentence that misleads because its
  context is missing counts as not supported.
- helpful: does it help to answer the question?

Answer yes, no or cannot tell. "Cannot tell" counts as no. No item may be left blank.
"""


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def draw(arms: dict[str, list[dict[str, Any]]], seed: int = SEED) -> list[dict[str, Any]]:
    dropped = sorted(
        units.uid(r["question"], units.DROP, s["sentence"]) for r in arms[units.DROP] for s in units.released(r)
    )
    finished = {
        units.uid(r["question"], CANDIDATE, s["sentence"]): s["finished_ms"]
        for r in arms[CANDIDATE]
        for s in units.repaired(r)
    }
    repairs = sorted(finished)
    rng = random.Random(seed)
    kept = rng.sample(dropped, min(PER_SIDE, len(dropped)))
    chosen = rng.sample(repairs, min(PER_SIDE, len(repairs)))
    soon = sum(finished[u] <= SHORT_BUDGET_MS for u in chosen)
    left = [u for u in repairs if u not in set(chosen) and finished[u] <= SHORT_BUDGET_MS]
    extra = rng.sample(left, min(max(SHORT_MINIMUM - soon, 0), len(left)))
    picked = (
        [(u, units.DROP, False) for u in kept]
        + [(u, CANDIDATE, False) for u in chosen]
        + [(u, CANDIDATE, True) for u in extra]
    )
    rng.shuffle(picked)
    return [{"item": f"R{n:03d}", "unit": u, "origin": o, "extra": e} for n, (u, o, e) in enumerate(picked, 1)]


def _verbatim(text: str) -> str:
    return "\n".join(
        ZERO_WIDTH + line if line.startswith(("```", "##")) else line
        for line in text.replace("\r", "").replace("\u27e6", "[").replace("\u27e7", "]").split("\n")
    )


def _block(text: str) -> str:
    return f"```\n{text}\n```\n"


def render(rows: Sequence[dict[str, Any]], found: dict[str, units.Unit]) -> str:
    parts = [RUBRIC]
    for row in rows:
        unit = found[row["unit"]]
        context = [
            _verbatim(unit.before) if unit.before else None,
            f"\u27e6{_verbatim(unit.text)}\u27e7",
            _verbatim(unit.after) if unit.after else None,
        ]
        parts.append(f"## {row['item']}\n")
        parts.append("Question\n\n" + _block(_verbatim(unit.asked)))
        parts.append("Sentence in its answer\n\n" + _block("\n".join(c for c in context if c)))
        parts.append("Cited passages\n")
        parts += [_block(f"[{tag}]\n{_verbatim(passage)}") for tag, passage in unit.passages]
    return "\n".join(parts)


def _write(path: Path, text: str) -> None:
    path.write_text(text, encoding="utf-8", newline="\n")


def export(shards: Sequence[Path], scores: Path, failures: Path | None, out: Path, seed: int = SEED) -> dict[str, Any]:
    out = outside_repository(out)
    out.mkdir(parents=True, exist_ok=True)
    if (out / FILES["seal"]).exists():
        raise ValueError("a sheet was already exported here; it is not replaced")
    summary, arms, found = units.load(shards, units.read_failures(failures))
    if summary["void"]:
        raise ValueError("the run is void; there is no sheet")
    scored = {row["id"] for row in units.read_lines(scores)}
    if missing := len(set(found) - scored):
        raise ValueError(f"{missing} sentences have no judge score; the sheet is exported after the judge has run")
    rows = draw(arms, seed)
    _write(out / FILES["sheet"], render(rows, found))
    buffer = io.StringIO()
    writer = csv.writer(buffer, lineterminator="\n")
    writer.writerow(COLUMNS)
    writer.writerows([row["item"], "", ""] for row in rows)
    _write(out / FILES["labels"], buffer.getvalue())
    _write(out / FILES["key"], json.dumps(rows, indent=1) + "\n")
    seal = {
        "scores_sha256": digest(scores),
        "sheet_sha256": digest(out / FILES["sheet"]),
        "key_sha256": digest(out / FILES["key"]),
        "items": len(rows),
    }
    _write(out / FILES["seal"], json.dumps(seal, indent=1) + "\n")
    return seal


def read_labels(sheet: Path, scores: Path) -> tuple[list[dict[str, Any]], dict[str, tuple[bool, bool]]]:
    seal = json.loads((sheet / FILES["seal"]).read_text(encoding="utf-8"))
    for name, path in (("scores", scores), ("sheet", sheet / FILES["sheet"]), ("key", sheet / FILES["key"])):
        if digest(path) != seal[f"{name}_sha256"]:
            raise ValueError(f"the {name} file changed after the sheet was sealed")
    key = json.loads((sheet / FILES["key"]).read_text(encoding="utf-8"))
    with (sheet / FILES["labels"]).open(encoding="utf-8-sig", newline="") as source:
        rows = list(csv.DictReader(source))
    given = [row.get("item") for row in rows]
    if sorted(given, key=str) != sorted(row["item"] for row in key):
        raise ValueError("the labels file does not hold each item of the sheet exactly once")
    blank = [r["item"] for r in rows if any(not (r.get(c) or "").strip() for c in COLUMNS[1:])]
    if blank:
        raise ValueError(f"{len(blank)} items are blank, the first is {blank[0]}; no figure is computed")
    odd = [r["item"] for r in rows if any(r[c].strip() not in VALUES for c in COLUMNS[1:])]
    if odd:
        raise ValueError(f"{len(odd)} items hold a value that is not one of {VALUES}, the first is {odd[0]}")
    answers = {r["item"]: (r["supported"].strip() == "yes", r["helpful"].strip() == "yes") for r in rows}
    return key, {row["unit"]: answers[row["item"]] for row in key}


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="export the blind sheet after the judge has scored every sentence")
    parser.add_argument("--shards", required=True, nargs="+", type=Path)
    parser.add_argument("--scores", required=True, type=Path)
    parser.add_argument("--judge-failures", type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    seal = export(args.shards, args.scores, args.judge_failures, args.out)
    print(json.dumps(seal, indent=1))


if __name__ == "__main__":
    main()
