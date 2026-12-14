from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from conftest import ROOT, need, needs_binary

PAGES = sorted((ROOT / "docs/book/src").glob("integrations*.md"))
SECTIONS = {
    "LangChain": ("langchain", "langchain_core"),
    "LlamaIndex": ("llamaindex", "llama_index.core"),
    "Haystack": ("haystack", "haystack"),
    "Ragas": ("ragas", "ragas"),
    "DeepEval": ("deepeval", "deepeval"),
}


def blocks(page: Path) -> list[tuple[str, str]]:
    found: list[tuple[str, str]] = []
    heading = ""
    in_block = False
    body: list[str] = []
    for line in page.read_text(encoding="utf-8").splitlines():
        if not in_block and line.startswith("## "):
            heading = line[3:].strip()
        elif not in_block and line.strip() == "```python":
            in_block, body = True, []
        elif in_block and line.strip() == "```":
            in_block = False
            found.append((heading, "\n".join(body)))
        elif in_block:
            body.append(line)
    return found


EXAMPLES = [(h, c) for page in PAGES for h, c in blocks(page)]


def test_every_framework_section_has_an_example() -> None:
    headings = {h for h, _ in EXAMPLES}
    assert set(SECTIONS) | {"pytest"} <= headings


@needs_binary
@pytest.mark.parametrize("heading,code", EXAMPLES, ids=[h for h, _ in EXAMPLES])
def test_example_runs(
    heading: str, code: str, lexical: None, pytester: pytest.Pytester, capsys: Any
) -> None:
    if heading == "pytest":
        pytester.makepyfile(code)
        pytester.runpytest("-p", "no:cacheprovider").assert_outcomes(passed=2)
        return
    if heading in SECTIONS:
        extra, module = SECTIONS[heading]
        need(extra, module)
        exec(compile(code, f"<{heading}>", "exec"), {"__name__": "example"})
        return
    if heading == "Sending the file to Phoenix":
        pytest.importorskip("opentelemetry.proto")
        import subprocess
        import sys

        from opentelemetry.proto.collector.trace.v1.trace_service_pb2 import (
            ExportTraceServiceRequest,
        )

        sample = ROOT / "schemas/examples/otel-0.1.json"
        done = subprocess.run(
            [sys.executable, "-", str(sample)], input=code.encode(), capture_output=True, check=True
        )
        parsed = ExportTraceServiceRequest()
        parsed.ParseFromString(done.stdout)
        assert len(parsed.resource_spans[0].scope_spans[0].spans) == 5
        return
    pytest.fail(f"no runner for the example under '{heading}'")
