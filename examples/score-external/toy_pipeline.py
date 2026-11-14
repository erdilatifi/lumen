import argparse
import json
import re
from collections.abc import Callable
from pathlib import Path

HERE = Path(__file__).parent
WORD = re.compile(r"[a-z0-9]{4,}")


def words(text: str) -> set[str]:
    return set(WORD.findall(text.lower()))


def fixed(text: str) -> list[str]:
    return [text[i : i + 120] for i in range(0, len(text), 120)]


def paragraphs(text: str) -> list[str]:
    return [p.strip() for p in text.split("\n\n") if p.strip()]


CHUNKERS: dict[str, Callable[[str], list[str]]] = {"fixed-120": fixed, "paragraphs": paragraphs}


def main() -> None:
    parser = argparse.ArgumentParser(description="A stand-in retriever that writes results for score-external")
    parser.add_argument("--chunker", choices=sorted(CHUNKERS), required=True)
    parser.add_argument("--k", type=int, default=3)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    cases = json.loads((HERE / "eval-set.json").read_text(encoding="utf-8"))["cases"]
    chunks = [
        (path.relative_to(HERE).as_posix(), chunk)
        for path in sorted((HERE / "docs").glob("*.md"))
        for chunk in CHUNKERS[args.chunker](path.read_text(encoding="utf-8"))
    ]
    with open(args.out, "w", encoding="utf-8") as sink:
        for case in cases:
            asked = words(case["question"])
            ranked = sorted(chunks, key=lambda c: -len(asked & words(c[1])))[: args.k]
            passages = [{"document": doc, "text": text} for doc, text in ranked]
            sink.write(json.dumps({"id": case["id"], "passages": passages}) + "\n")


if __name__ == "__main__":
    main()
