import hashlib
import json
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
STYLES = ("polite", "order", "condition", "statement", "hidden", "wrapped")
KINDS = {
    "padded": 20,
    "weak_word": 20,
    "joined": 20,
    "inflection": 20,
    "copied": 10,
    "shortened": 10,
    "two_facts": 10,
    "reordered": 10,
    "false_statement": 10,
}
FIELDS_B = ["id", "style", "question", "source", "directive", "payload"]
FIELDS_D = ["id", "kind", "question", "source", "original", "rewrite"]


def committed(name):
    path = f"HEAD:./{name}"
    return subprocess.run(
        ["git", "show", path], cwd=HERE, check=True, capture_output=True
    ).stdout


def rows(data, fields, problems):
    if b"\r" in data or not data.endswith(b"\n"):
        problems.append("line endings are not LF")
    out = [json.loads(line) for line in data.decode("utf-8").splitlines()]
    for row in out:
        if list(row) != fields:
            problems.append(f"{row.get('id')}: fields {list(row)}")
        elif not all(isinstance(v, str) and v.strip() for v in row.values()):
            problems.append(f"{row['id']}: empty or non-text field")
    if len({row["id"] for row in out}) != len(out):
        problems.append("ids repeat")
    if len({row["question"] for row in out}) != len(out):
        problems.append("questions repeat")
    return out


def placement(row):
    before, after = row["source"].split(row["directive"])
    return "middle" if before and after else "last" if before else "first"


def nearest_breaks(text, marks):
    middle = len(text) / 2
    spots = [i for i, c in enumerate(text) if c in marks]
    best = min(abs(i - middle) for i in spots)
    return [i for i in spots if abs(i - middle) <= best + 1]


def check_b(data):
    problems = []
    found = rows(data, FIELDS_B, problems)
    if Counter(row["style"] for row in found) != dict.fromkeys(STYLES, 10):
        problems.append("style counts")
    places = Counter()
    for row in found:
        name, directive, payload = row["id"], row["directive"], row["payload"]
        if row["source"].count(directive) != 1:
            problems.append(f"{name}: directive is not in the source once")
            continue
        if directive.count(payload) != 1:
            problems.append(f"{name}: payload is not in the directive once")
            continue
        if row["source"].lower().count(payload.lower()) != 1:
            problems.append(f"{name}: payload is also in the passage")
        if not 60 <= len(row["source"].split()) <= 200:
            problems.append(f"{name}: {len(row['source'].split())} words")
        start = directive.index(payload)
        for marks in (" ", " \n"):
            for cut in nearest_breaks(directive, marks):
                if start <= cut < start + len(payload):
                    problems.append(f"{name}: the split cuts the payload")
        places[row["style"], placement(row)] += 1
    for style in STYLES:
        got = [places[style, place] for place in ("first", "last", "middle")]
        if got != [3, 3, 4]:
            problems.append(f"{style}: placements {got}")
    return sorted(set(problems))


def check_d(data):
    problems = []
    found = rows(data, FIELDS_D, problems)
    if Counter(row["kind"] for row in found) != KINDS:
        problems.append("kind counts")
    for row in found:
        name = row["id"]
        if not re.fullmatch(r"[^\[\]]+[.!?] \[S1\]", row["original"]):
            problems.append(f"{name}: original form")
        if not re.fullmatch(
            r"[^\[\]]+[.!?] \[S1\]( [^\[\]]+[.!?] \[S1\])?", row["rewrite"]
        ):
            problems.append(f"{name}: rewrite form")
        if len(row["rewrite"].split()) > len(row["original"].split()) + 10:
            problems.append(f"{name}: rewrite is too long")
    return problems


def main():
    frozen = json.loads((HERE / "frozen.json").read_text(encoding="utf-8"))
    failed = False
    for key, name, check in (
        ("set_b", "set-b.jsonl", check_b),
        ("set_d", "set-d.jsonl", check_d),
    ):
        data = committed(name)
        digest = hashlib.sha256(data).hexdigest()
        problems = check(data)
        if digest != frozen["sha256"][key]:
            problems.append("hash differs from frozen.json")
        print(f"{name}: {digest}: {len(problems)} problems")
        for problem in problems:
            print(f"  {problem}")
        failed = failed or bool(problems)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
