"""Which splits a trainer may read, the data manifest, and the research-only mark."""

from __future__ import annotations

import json
from collections.abc import Iterable
from pathlib import Path
from typing import Any

# Exact names. A test or lock split, or AggreFact under any name, is not here and so is refused.
SPLITS = {
    "stanfordnlp/snli": ("train",),
    "nyu-mll/multi_nli": ("train", "validation_matched"),
    "tals/vitaminc": ("train",),
    "ZefanCai/Open-Jev": ("train",),
    "ZefanCai/Open-Jev-v1.1": ("train",),
}


def check_split(source: str, split: str) -> str:
    if split not in SPLITS.get(source, ()):
        raise ValueError(f"split {split!r} of {source!r} may not be read by a trainer")
    return split


def read_manifest(path: Path) -> dict[str, dict[str, Any]]:
    """`manifest.json` of the data repository: a list of sources under "sources", keyed here by name."""
    sources = json.loads(path.read_text(encoding="utf-8"))["sources"]
    out = {}
    for entry in sources:
        missing = {"name", "revision", "licence", "split", "rows", "research_only"} - set(entry)
        if missing:
            raise ValueError(f"manifest entry {entry.get('name')!r} lacks {sorted(missing)}")
        out[entry["name"]] = entry
    return out


def research_only(manifest: dict[str, dict[str, Any]], used: Iterable[str]) -> bool:
    """True if any source read is marked. A source that is not in the manifest stops the run."""
    return any([bool(manifest[name]["research_only"]) for name in used])


def refuse_research_only(train_json: Path) -> None:
    """Every packaging step calls this before an export leaves the private repositories."""
    if json.loads(train_json.read_text(encoding="utf-8")).get("research_only"):
        raise SystemExit(f"{train_json}: trained on research-only rows; this export may not be packaged")
