from __future__ import annotations

import json
import subprocess
from collections.abc import Sequence
from dataclasses import asdict
from pathlib import Path
from typing import Any

from lumen_lab import citeaudit
from lumen_lab.paths import ROOT

EXAMPLE = ROOT / "schemas" / "examples" / "evidence-0.1.json"


def record(citation: citeaudit.Citation, skeleton: dict[str, Any]) -> dict[str, Any]:
    quote = citation.exact
    selector = [
        {"type": "TextQuoteSelector", "exact": quote, "prefix": citation.prefix, "suffix": citation.suffix},
        {"type": "TextPositionSelector", "start": citation.start, "end": citation.end},
    ]
    claim = {
        "index": 0,
        "start": 0,
        "end": len(quote),
        "text": quote,
        "verdict": "supported",
        "score": 1.0,
        "reasons": [],
        "evidence": [{"source": "S1", "score": 1.0, "selector": selector}],
    }
    built = {key: value for key, value in skeleton.items() if key not in ("question", "certificate")}
    return built | {
        "id": citation.id,
        "answer": quote,
        "verified_text": quote,
        "sources": [{"id": "S1", "text": quote, "source": citation.source, "offset": citation.start}],
        "claims": [claim],
    }


def write_records(citations: Sequence[citeaudit.Citation], path: Path) -> None:
    skeleton = json.loads(EXAMPLE.read_text(encoding="utf-8"))
    lines = [json.dumps(record(c, skeleton), ensure_ascii=False) for c in citations]
    path.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def check(lumen: Path, records: Path, root: Path) -> list[citeaudit.Finding]:
    command = [str(lumen), "evidence", "check", str(records), "--root", str(root), "--json"]
    done = subprocess.run(command, capture_output=True, encoding="utf-8", check=False)
    if done.returncode not in (0, 1):
        raise RuntimeError(f"lumen evidence check exited {done.returncode}: {done.stderr.strip()}")
    return [
        citeaudit.Finding(
            f["record"],
            f["path"],
            f["verdict"],
            f["start"],
            f["end"],
            f["new_start"],
            f["new_end"],
            f["repeated"],
            f["context_changed"],
            f["proposed"],
        )
        for f in json.loads(done.stdout)["findings"]
    ]


def parity(rust: Sequence[citeaudit.Finding], python: Sequence[citeaudit.Finding]) -> dict[str, Any]:
    by_id = {f.id: asdict(f) for f in python}
    differ = sorted(f.id for f in rust if asdict(f) != by_id.get(f.id))
    return {"items": len(python), "equal": len(python) - len(differ), "differ": differ}
