import importlib
import json
import re
import subprocess
import tempfile
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab.pii.score import Doc, Found
from lumen_lab.pii.worker import fingerprint

MARKER = re.compile(r"\[(SECRET|URL|EMAIL|PATH|UUID|IBAN|CARD|NATIONAL_ID|IP|PHONE|NUMBER|NAME|HANDLE|REDACTED)\]")


def spans_from_markers(original: str, redacted: str) -> list[Found]:
    parts = MARKER.split(redacted)
    literals, kinds = parts[::2], parts[1::2]
    if not kinds:
        if original != redacted:
            raise ValueError("the text changed without a marker")
        return []
    if not original.startswith(literals[0]) or not original.endswith(literals[-1]):
        raise ValueError("the redacted text does not align with the original")
    out: list[Found] = []
    cursor = len(literals[0])
    for i, kind in enumerate(kinds):
        following = literals[i + 1]
        if i == len(kinds) - 1:
            end = len(original) - len(following)
        elif following:
            end = original.find(following, cursor + 1)
        else:
            end = cursor + 1
        if end <= cursor:
            raise ValueError("the redacted text does not align with the original")
        out.append((cursor, end, 1.0, kind.lower()))
        cursor = end + len(following)
    if covered(original, out) != covered(original, latest(original, literals, out)):
        raise ValueError("the redacted text aligns with the original in more than one way")
    return out


def latest(original: str, literals: Sequence[str], earliest: Sequence[Found]) -> list[Found]:
    out: list[Found] = []
    end = len(original) - len(literals[-1])
    for i in range(len(earliest) - 1, -1, -1):
        before = literals[i]
        start = len(before) if i == 0 else original.rfind(before, earliest[i][0] - len(before), end - 1) + len(before)
        out.append((start, end, 1.0, earliest[i][3]))
        end = start - len(before)
    return out[::-1]


def covered(text: str, spans: Sequence[Found]) -> set[int]:
    return {i for start, end, _, _ in spans for i in range(start, end) if text[i].isalnum()}


def predict(binary: Path, docs: Sequence[Doc]) -> dict[str, Any]:
    with tempfile.TemporaryDirectory() as directory:
        request = Path(directory) / "docs.jsonl"
        request.write_text("".join(json.dumps({"id": d.id, "text": d.text}) + "\n" for d in docs), encoding="utf-8")
        with request.open("rb") as stdin:
            done = subprocess.run([str(binary)], stdin=stdin, capture_output=True, check=True)
    texts = {d.id: d.text for d in docs}
    replies = [json.loads(line) for line in done.stdout.decode("utf-8").splitlines()]
    return {
        "system": "lumen-main",
        "meta": {"model_mb": 0.0, "peak_mb": peak_child_mb()},
        "docs": {
            r["id"]: {
                "ms": r["ms"],
                "spans": spans_from_markers(texts[r["id"]], r["redacted"]),
                "text": fingerprint(texts[r["id"]]),
            }
            for r in replies
        },
    }


def peak_child_mb() -> float | None:
    try:
        resource = importlib.import_module("resource")
    except ImportError:
        return None
    return float(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss) / 1024
