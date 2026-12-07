from __future__ import annotations

import importlib
import json
import os
from collections.abc import Iterator
from pathlib import Path
from types import ModuleType
from typing import Any

import pytest

from lumen_verify import _sidecar

pytest_plugins = ["pytester"]

ROOT = Path(__file__).resolve().parents[3]
REPORT = json.loads((ROOT / "schemas/examples/verify-report.json").read_text(encoding="utf-8"))
needs_binary = pytest.mark.skipif(not os.environ.get("LUMEN_BIN"), reason="LUMEN_BIN is not set")


def need(extra: str, module: str) -> ModuleType:
    required = os.environ.get("LUMEN_REQUIRE_EXTRAS", "").split(",")
    if extra in required:
        return importlib.import_module(module)
    found: ModuleType = pytest.importorskip(module)
    return found


def fake_checker(report: dict[str, Any]) -> Any:
    def checker(answer: str, passages: Any, **options: Any) -> dict[str, Any]:
        return report

    return checker


def report_with(*verdicts: str) -> dict[str, Any]:
    sentences = []
    for index, verdict in enumerate(verdicts):
        sentences.append(
            {
                "index": index,
                "start": 0,
                "end": 1,
                "text": f"Sentence number {index + 1}.",
                "verdict": verdict,
                "score": 1.0 if verdict == "supported" else 0.25,
                "probability": None,
                "reasons": [] if verdict == "supported" else ["no_entailing_passage"],
                "evidence": [],
            }
        )
    worst = "supported" if set(verdicts) <= {"supported"} else "partial"
    return {"format": "lumen-verify/0.1", "status": worst, "sentences": sentences}


@pytest.fixture
def lexical(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Iterator[None]:
    pipelines = tmp_path / "configs" / "pipelines"
    pipelines.mkdir(parents=True)
    (pipelines / "default.yaml").write_text(
        "name: default\nembedder: hash-256\nrerank:\n  model: lexical\nverify:\n  model: lexical\n",
        encoding="utf-8",
    )
    (tmp_path / "models").mkdir()
    monkeypatch.setenv("LUMEN_CONFIGS_DIR", str(tmp_path / "configs"))
    monkeypatch.setenv("LUMEN_MODELS_DIR", str(tmp_path / "models"))
    monkeypatch.setenv("LUMEN_DATA_DIR", str(tmp_path / "data"))
    monkeypatch.setenv("LUMEN_PROFILE", "lite")
    monkeypatch.setenv("RAGAS_DO_NOT_TRACK", "true")
    monkeypatch.setenv("DEEPEVAL_TELEMETRY_OPT_OUT", "YES")
    yield
    if _sidecar._sidecar is not None:
        _sidecar._sidecar.stop()
    _sidecar._sidecar = None
    _sidecar._restarted = False
