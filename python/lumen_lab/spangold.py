import json
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab import anchor
from lumen_lab.paths import ROOT

SCHEMA = ROOT / "schemas" / "span-gold-0.1.json"


@dataclass(frozen=True)
class Problem:
    line: int
    item: str
    message: str


def validator() -> Any:
    from jsonschema import Draft202012Validator

    return Draft202012Validator(json.loads(SCHEMA.read_text(encoding="utf-8")))


def read_items(path: Path) -> list[tuple[int, Any]]:
    lines = path.read_text(encoding="utf-8").splitlines()
    return [(n, json.loads(line)) for n, line in enumerate(lines, 1) if line.strip()]


def file_reader(root: Path) -> Callable[[str], str | None]:
    cache: dict[str, str | None] = {}

    def read(source: str) -> str | None:
        if source not in cache:
            path = Path(source) if Path(source).is_absolute() else root / source
            cache[source] = anchor.normalize(path.read_text(encoding="utf-8")) if path.is_file() else None
        return cache[source]

    return read


def span_problems(span: dict[str, Any], read: Callable[[str], str | None] | None) -> list[str]:
    quote, position = span["selector"]
    start, end, exact = position["start"], position["end"], quote["exact"]
    if end - start != len(exact):
        return [f"{span['source']}: position {start}..{end} spans {end - start} code points, exact has {len(exact)}"]
    if read is None:
        return []
    text = read(span["source"])
    if text is None:
        return [f"{span['source']}: file not found"]
    if text[start:end] != exact:
        return [f"{span['source']}: exact is not at {start}..{end}"]
    return []


def problems(items: list[tuple[int, Any]], root: Path | None) -> list[Problem]:
    check = validator()
    read = file_reader(root) if root is not None else None
    found: list[Problem] = []
    for line, item in items:
        name = str(item.get("id", "?")) if isinstance(item, dict) else "?"
        errors = sorted(check.iter_errors(item), key=lambda e: list(e.absolute_path))
        if errors:
            found += [Problem(line, name, f"{'/'.join(map(str, e.absolute_path)) or '.'}: {e.message}") for e in errors]
            continue
        for span in item["spans"]:
            found += [Problem(line, name, message) for message in span_problems(span, read)]
    return found
