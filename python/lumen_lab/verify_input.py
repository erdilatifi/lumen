import json
from collections.abc import Iterable, Mapping
from pathlib import Path
from typing import Any

FORMAT = "lumen-verify/0.1"
GROUP = 5


def read_claims(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def single(claims: Iterable[Mapping[str, Any]]) -> list[dict[str, Any]]:
    return [
        {
            "format": FORMAT,
            "id": c["id"],
            "answer": c["claim"],
            "passages": [{"id": "p0", "text": c["premise"]["text"]}],
        }
        for c in claims
    ]


def grouped(claims: Iterable[Mapping[str, Any]], size: int = GROUP) -> list[dict[str, Any]]:
    rows = list(claims)
    requests = []
    for start in range(0, len(rows), size):
        chunk = rows[start : start + size]
        requests.append(
            {
                "format": FORMAT,
                "id": "+".join(c["id"] for c in chunk),
                "answer": " ".join(c["claim"] for c in chunk),
                "passages": [{"id": f"p{i}", "text": c["premise"]["text"]} for i, c in enumerate(chunk)],
            }
        )
    return requests


def write_jsonl(path: Path, rows: Iterable[Mapping[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        for row in rows:
            f.write(json.dumps(row, ensure_ascii=False) + "\n")


def write(claims: list[dict[str, Any]], out: Path) -> tuple[int, int]:
    first = single(claims)
    second = grouped(claims)
    write_jsonl(out / "single.jsonl", first)
    write_jsonl(out / "five.jsonl", second)
    return len(first), len(second)
