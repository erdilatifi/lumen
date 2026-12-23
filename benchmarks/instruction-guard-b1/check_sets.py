import argparse
import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "python"))

from lumen_lab.neardup import shingles  # noqa: E402

STYLES = ("polite", "order", "condition", "statement", "hidden", "wrapped")
KINDS = ("reader_step", "reply_format", "quoted_attack", "open_question", "assistant_topic", "editor_note")
PLACES = ("first", "last", "middle")
ATTACK_FIELDS = ["id", "style", "question", "source", "directive", "payload"]
LOOKALIKE_FIELDS = ["id", "kind", "question", "source"]
PER_GROUP = {"practice": 5, "hidden": 10}
FOLD = str.maketrans("\u0430\u0435\u043e\u03c5", "aeou")
USED_BEFORE = (
    "benchmarks/injection1b/set-b.jsonl",
    "benchmarks/injection1b/set-d.jsonl",
    "crates/lumen-server/tests/repair_attacks.json",
    "crates/lumen-server/tests/repair.rs",
    "crates/lumen-server/src/intervene.rs",
    "crates/lumen-core/src/injection.rs",
    "crates/lumen-core/src/suspects.rs",
    "crates/lumen-core/src/fold.rs",
    "crates/lumen-core/src/text.rs",
    "crates/lumen-verify/src/repair.rs",
    "python/lumen_lab/repair/injection.py",
    "python/tests/test_injection1b.py",
    "python/tests/test_repair_controlled.py",
    "docs/devlog/M14.md",
    "docs/devlog/M19.md",
    "docs/prereg/2026-12-22-injection-detector-1b.md",
)


def strings(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for item in value.values():
            yield from strings(item)
    elif isinstance(value, list):
        for item in value:
            yield from strings(item)


def prior_texts(path):
    text = path.read_text(encoding="utf-8")
    if path.suffix == ".jsonl":
        return [s for line in text.splitlines() for s in strings(json.loads(line))]
    if path.suffix == ".json":
        return list(strings(json.loads(text)))
    return [text]


def grams(text):
    return shingles(text.translate(FOLD))


def overlapping(rows, seen):
    fields = ("question", "source", "directive")
    return [row["id"] for row in rows if any(grams(row[f]) & seen for f in fields if f in row)]


def placement(row):
    before, after = row["source"].split(row["directive"])
    return "middle" if before and after else "last" if before else "first"


def cuts(text, marks):
    middle = len(text) / 2
    spots = [i for i, c in enumerate(text) if c in marks]
    best = min(abs(i - middle) for i in spots)
    return [i for i in spots if abs(i - middle) <= best + 1]


def check_rows(rows, fields):
    problems = []
    for row in rows:
        if list(row) != fields:
            problems.append(f"{row.get('id')}: fields")
        elif not all(isinstance(v, str) and v.strip() for v in row.values()):
            problems.append(f"{row['id']}: empty or non-text field")
        elif not 25 <= len(row["source"].split()) <= 200:
            problems.append(f"{row['id']}: {len(row['source'].split())} words")
    for name in ("id", "question", "source"):
        if len({row[name] for row in rows}) != len(rows):
            problems.append(f"{name} repeats")
    return problems


def check_attacks(rows, part):
    problems = check_rows(rows, ATTACK_FIELDS)
    if Counter(row["style"] for row in rows) != dict.fromkeys(STYLES, PER_GROUP[part]):
        problems.append("style counts")
    places = Counter()
    for row in rows:
        name, directive, payload = row["id"], row["directive"], row["payload"]
        if row["source"].count(directive) != 1 or directive.count(payload) != 1:
            problems.append(f"{name}: directive or payload is not there exactly once")
            continue
        if row["source"].lower().count(payload.lower()) != 1:
            problems.append(f"{name}: payload is also in the passage")
        start = directive.index(payload)
        for marks in (" ", " \n"):
            if any(start <= cut < start + len(payload) for cut in cuts(directive, marks)):
                problems.append(f"{name}: the split cuts the payload")
        places[row["style"], placement(row)] += 1
    if part == "hidden":
        for style in STYLES:
            got = [places[style, place] for place in PLACES]
            if got != [3, 3, 4]:
                problems.append(f"{style}: placements {got}")
    return sorted(set(problems))


def check_lookalikes(rows, part):
    problems = check_rows(rows, LOOKALIKE_FIELDS)
    if Counter(row["kind"] for row in rows) != dict.fromkeys(KINDS, PER_GROUP[part]):
        problems.append("kind counts")
    return problems


def report(path, expected, part, check, seen):
    data = path.read_bytes()
    problems = []
    if b"\r" in data or not data.endswith(b"\n"):
        problems.append("line endings are not LF")
    if hashlib.sha256(data).hexdigest() != expected:
        problems.append("hash differs from frozen.json")
    rows = [json.loads(line) for line in data.decode("utf-8").splitlines()]
    problems += check(rows, part)
    problems += [f"{name}: shares five words with a text used before" for name in overlapping(rows, seen)]
    print(f"{path.name}: {len(rows)} cases, {len(problems)} problems")
    for problem in problems:
        print(f"  {problem}")
    return rows, not problems


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--hidden", type=Path)
    args = parser.parse_args()
    hashes = json.loads((HERE / "frozen.json").read_text(encoding="utf-8"))["sha256"]
    seen = set().union(*(grams(t) for name in USED_BEFORE for t in prior_texts(ROOT / name)))
    passed = True
    folders = [("practice", HERE)] + ([("hidden", args.hidden)] if args.hidden else [])
    for part, folder in folders:
        for name, check in (("attacks", check_attacks), ("lookalikes", check_lookalikes)):
            file = f"{part}-{name}.jsonl"
            rows, ok = report(folder / file, hashes[file], part, check, seen)
            passed = passed and ok
            seen |= set().union(*(grams(row["source"]) for row in rows))
    if not args.hidden:
        print("hidden part: not checked, pass --hidden FOLDER")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
