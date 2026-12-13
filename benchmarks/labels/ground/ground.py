import argparse
import hashlib
import json
import re
from collections import Counter
from pathlib import Path
from typing import Any

LABELS = ("supported", "contradicted", "partial", "absent", "not_checkable", "ambiguous")
SEED = 20261208
SENTENCE = re.compile(r"(?<=[.!?])\s+(?=[A-Z`])")
NUMBER = re.compile(r"\b\d+\b")
EDIT_SHARE = 0.2


def fraction(key: str) -> float:
    return int.from_bytes(hashlib.sha256(f"{SEED}:{key}".encode()).digest()[:8], "big") / 2**64


def split_of(answer_id: str) -> str:
    draw = fraction(answer_id)
    return "dev" if draw < 0.6 else "calibration" if draw < 0.8 else "test"


def edit(sentence: str) -> str | None:
    number = NUMBER.search(sentence)
    if number:
        return sentence[: number.start()] + str(int(number.group()) + 3) + sentence[number.end() :]
    for word, other in ((" is ", " is not "), (" are ", " are not "), (" can ", " cannot ")):
        if word in sentence:
            return sentence.replace(word, other, 1)
    return None


def items(rows: list[dict[str, Any]], corpus: str, source: str) -> list[dict[str, Any]]:
    out = []
    for row in rows:
        if not row.get("answer") or not row.get("gold_spans"):
            continue
        answer_id = hashlib.sha256(f"{corpus}:{row['question']}".encode()).hexdigest()[:12]
        passages = [{k: span[k] for k in ("uri", "start", "end", "text")} for span in row["gold_spans"]]
        for index, sentence in enumerate(SENTENCE.split(row["answer"].strip())):
            base = {
                "id": f"{answer_id}-{index}",
                "corpus": corpus,
                "question": row["question"],
                "answer_sentence": sentence,
                "passages": passages,
                "source": source,
                "split": split_of(answer_id),
            }
            out.append(base)
            changed = edit(sentence)
            if changed and fraction(base["id"]) < EDIT_SHARE:
                out.append({**base, "id": f"{base['id']}-e", "answer_sentence": changed, "source": f"{source}+edit"})
    return out


def read(path: Path) -> list[dict[str, Any]]:
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def write(path: Path, rows: list[dict[str, Any]]) -> None:
    text = "".join(json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n" for r in rows)
    path.write_text(text, encoding="utf-8", newline="\n")


def kappa(first: dict[str, str], second: dict[str, str]) -> dict[str, Any]:
    shared = sorted(first.keys() & second.keys())
    out: dict[str, Any] = {"items": len(shared), "per_class": {}}
    if not shared:
        return out

    def cohen(a: list[Any], b: list[Any]) -> float | None:
        observed = sum(x == y for x, y in zip(a, b, strict=True)) / len(a)
        left, right = Counter(a), Counter(b)
        chance = sum(left[k] * right[k] for k in left) / len(a) ** 2
        return None if chance == 1 else (observed - chance) / (1 - chance)

    a, b = [first[i] for i in shared], [second[i] for i in shared]
    out["kappa"] = cohen(a, b)
    out["per_class"] = {label: cohen([x == label for x in a], [y == label for y in b]) for label in LABELS}
    out["disagreements"] = [i for i in shared if first[i] != second[i]]
    return out


def main() -> None:
    parser = argparse.ArgumentParser(description="Build and check the Lumen-Ground label set")
    commands = parser.add_subparsers(dest="command", required=True)
    add = commands.add_parser("add", help="append items from answers with their passages")
    add.add_argument("answers", type=Path, help="JSONL of {question, answer, gold_spans}")
    add.add_argument("--corpus", required=True)
    commands.add_parser("report", help="agreement between the two annotators")
    args = parser.parse_args()
    here = Path(__file__).resolve().parent
    if args.command == "add":
        known = read(here / "items.jsonl")
        seen = {r["id"] for r in known}
        new = [r for r in items(read(args.answers), args.corpus, args.answers.stem) if r["id"] not in seen]
        write(here / "items.jsonl", known + new)
        print(json.dumps({"added": len(new), "items": len(known) + len(new)}))
        return
    first, second = ({r["id"]: r["label"] for r in read(here / f"labels-{x}.jsonl")} for x in "ab")
    print(json.dumps(kappa(first, second), indent=2))


if __name__ == "__main__":
    main()
