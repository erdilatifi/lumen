import json
from pathlib import Path
from typing import Any

import pytest

from lumen_lab.anchor import CONTEXT_CHARS, FUZZY_CONTEXT_CHARS, Landing, capture, normalize, reanchor

VECTORS: dict[str, Any] = json.loads(
    (Path(__file__).resolve().parents[2] / "conformance" / "vectors.json").read_text(encoding="utf-8")
)


def named(section: str) -> list[Any]:
    return [pytest.param(case, id=case["name"]) for case in VECTORS[section]]


def test_context_sizes_match() -> None:
    assert (VECTORS["context_chars"], VECTORS["fuzzy_context_chars"]) == (CONTEXT_CHARS, FUZZY_CONTEXT_CHARS)


@pytest.mark.parametrize("case", named("normalize"))
def test_normalize(case: dict[str, Any]) -> None:
    assert normalize(case["input"]) == case["output"]


@pytest.mark.parametrize("case", named("slice"))
def test_slice(case: dict[str, Any]) -> None:
    text, start, end = case["text"], case["start"], case["end"]
    assert text[start:end] == case["substring"]
    assert [len(text[:i].encode("utf-8")) for i in (start, end)] == case["utf8"]
    assert [len(text[:i].encode("utf-16-le")) // 2 for i in (start, end)] == case["utf16"]


@pytest.mark.parametrize("case", named("capture"))
def test_capture(case: dict[str, Any]) -> None:
    anchor = capture(case["text"], case["start"], case["end"])
    assert (anchor.text, anchor.prefix, anchor.suffix) == (case["quote"], case["prefix"], case["suffix"])


@pytest.mark.parametrize("case", named("reanchor"))
def test_reanchor(case: dict[str, Any]) -> None:
    found = reanchor(case["new"], capture(case["old"], case["start"], case["end"]))
    expected = Landing("stale") if case["kind"] == "stale" else Landing(case["kind"], *case["span"])
    assert found == expected
