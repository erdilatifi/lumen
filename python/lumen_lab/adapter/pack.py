from __future__ import annotations

import gzip
import hashlib
import json
import random
from collections import defaultdict
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab.adapter.data import DataError, Example, parse

FORMAT = "lumen-rehearsal/1"
MAX_PAIRS = 20_000
MANIFEST = "rehearsal.json"
ROWS = "rehearsal.jsonl.gz"
SOURCES = {
    "rust-book": "MIT OR Apache-2.0",
    "rust-reference": "MIT OR Apache-2.0",
    "rmcp": "Apache-2.0, CC-BY-4.0",
    "wikinews": "CC BY 4.0, CC BY 2.5 or public domain",
}


def sample(rows: Sequence[Mapping[str, Any]], size: int, seed: int) -> list[Mapping[str, Any]]:
    strata: dict[tuple[str, int, str], list[Mapping[str, Any]]] = defaultdict(list)
    for row in rows:
        strata[(str(row["source"]), int(row["label"]), str(row.get("construction", "")))].append(row)
    if len(rows) <= size:
        return list(rows)
    keys = sorted(strata)
    exact = {k: size * len(strata[k]) / len(rows) for k in keys}
    take = {k: int(exact[k]) for k in keys}
    for k in sorted(keys, key=lambda k: take[k] - exact[k])[: size - sum(take.values())]:
        take[k] += 1
    rng = random.Random(seed)
    return [row for k in keys for row in rng.sample(strata[k], take[k])]


def encode(rows: Sequence[Mapping[str, Any]]) -> bytes:
    lines = "".join(
        json.dumps(
            {k: r.get(k, "") for k in ("premise", "claim", "label", "source", "construction")},
            sort_keys=True,
            ensure_ascii=False,
        )
        + "\n"
        for r in rows
    )
    return gzip.compress(lines.encode("utf-8"), mtime=0)


def build(source: Path, dest: Path, size: int = MAX_PAIRS, seed: int = 0) -> dict[str, Any]:
    if size > MAX_PAIRS:
        raise DataError(f"a rehearsal pack holds at most {MAX_PAIRS} pairs")
    with source.open(encoding="utf-8") as f:
        rows = [json.loads(line) for line in f if line.strip()]
    for i, row in enumerate(rows, 1):
        if row.get("source") not in SOURCES:
            raise DataError(f"line {i}: source {row.get('source')!r} is not licensed for the pack (ADR 0022)")
        if row.get("label") not in (0, 1):
            raise DataError(f"line {i}: a pack label is 0 or 1")
        parse(row, i)
    kept = sample(rows, size, seed)
    body = encode(kept)
    strata: dict[str, int] = defaultdict(int)
    for row in kept:
        strata[f"{row['source']}/{row['label']}/{row.get('construction', '')}"] += 1
    used = sorted({str(r["source"]) for r in kept})
    manifest = {
        "format": FORMAT,
        "rows": len(kept),
        "seed": seed,
        "sha256": hashlib.sha256(body).hexdigest(),
        "sources": [{"name": n, "licence": SOURCES[n]} for n in used],
        "strata": dict(sorted(strata.items())),
    }
    dest.mkdir(parents=True, exist_ok=True)
    (dest / ROWS).write_bytes(body)
    (dest / MANIFEST).write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8", newline="\n")
    return manifest


def load(folder: Path) -> tuple[list[Example], str]:
    manifest = json.loads((folder / MANIFEST).read_text(encoding="utf-8"))
    if manifest.get("format") != FORMAT:
        raise DataError(f"{folder}: not a {FORMAT} pack")
    body = (folder / ROWS).read_bytes()
    digest = hashlib.sha256(body).hexdigest()
    if digest != manifest.get("sha256"):
        raise DataError(f"{folder}: rows do not match the manifest hash")
    lines = gzip.decompress(body).decode("utf-8").split("\n")
    return [parse(json.loads(line), i) for i, line in enumerate(lines, 1) if line], digest
