import json
import subprocess
import tempfile
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab import stats
from lumen_lab.pii import operate
from lumen_lab.pii.lumen import peak_child_mb
from lumen_lab.pii.score import Doc, Found
from lumen_lab.pii.worker import fingerprint

NAME = "lumen-engine"
SETTING = operate.Setting("all", 0.0)


def checked(text: str, spans: Sequence[Sequence[Any]]) -> list[Found]:
    out: list[Found] = []
    last = 0
    for start, end, score, kind in spans:
        if not last <= start < end <= len(text):
            raise ValueError(f"span {start} to {end} is empty, out of order or outside the text")
        if score != 1.0:
            raise ValueError("the engine prints final spans, so every score is 1")
        out.append((start, end, score, kind))
        last = end
    return out


def read(docs: Sequence[Doc], replies: Sequence[Mapping[str, Any]]) -> dict[str, Any]:
    if [r["id"] for r in replies] != [d.id for d in docs]:
        raise ValueError("the engine did not answer every document once and in order")
    return {
        d.id: {"ms": r["ms"], "spans": checked(d.text, r["spans"]), "text": fingerprint(d.text)}
        for d, r in zip(docs, replies, strict=True)
    }


def predict(binary: Path, docs: Sequence[Doc]) -> dict[str, Any]:
    with tempfile.TemporaryDirectory() as directory:
        request = Path(directory) / "docs.jsonl"
        request.write_text("".join(json.dumps({"id": d.id, "text": d.text}) + "\n" for d in docs), encoding="utf-8")
        with request.open("rb") as stdin:
            done = subprocess.run([str(binary)], stdin=stdin, stdout=subprocess.PIPE, check=True)
    replies = [json.loads(line) for line in done.stdout.decode("utf-8").splitlines()]
    return {"system": NAME, "meta": {"model_mb": 0.0, "peak_mb": peak_child_mb()}, "docs": read(docs, replies)}


def type_intervals(types: Mapping[str, Mapping[str, Any]]) -> dict[str, dict[str, Any]]:
    out = {}
    for kind, row in types.items():
        caught = round(row["recall"] * row["entities"])
        low, high = stats.clopper_pearson(caught, row["entities"])
        out[kind] = {"caught": caught, "entities": row["entities"], "recall": row["recall"], "low": low, "high": high}
    return out
