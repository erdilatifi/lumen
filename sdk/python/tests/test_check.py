from __future__ import annotations

import os
import sys
from collections.abc import Iterator
from pathlib import Path

import pytest

import lumen_verify
from lumen_verify import __main__ as lumen_main
from lumen_verify import _sidecar

PASSAGE = "The cache is flushed when the server stops."
needs_binary = pytest.mark.skipif(not os.environ.get("LUMEN_BIN"), reason="LUMEN_BIN is not set")


@pytest.fixture(autouse=True)
def fresh(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Iterator[None]:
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
    monkeypatch.chdir(tmp_path)
    yield
    if _sidecar._sidecar is not None:
        _sidecar._sidecar.stop()
    _sidecar._sidecar = None
    _sidecar._restarted = False


def fake(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, body: str) -> None:
    script = tmp_path / "fake.py"
    script.write_text(body, encoding="utf-8")
    monkeypatch.setattr(_sidecar, "command", lambda: [sys.executable, str(script)])


@needs_binary
def test_two_calls_share_one_sidecar() -> None:
    first = lumen_verify.check(PASSAGE, [PASSAGE])
    process = _sidecar._sidecar
    second = lumen_verify.check("The moon is made of cheese.", [{"id": "doc", "text": PASSAGE}])
    assert first["status"] == "supported"
    assert second["status"] == "unsupported"
    assert _sidecar._sidecar is process


@needs_binary
def test_a_killed_sidecar_is_restarted_once() -> None:
    lumen_verify.check(PASSAGE, [PASSAGE])
    assert _sidecar._sidecar is not None
    _sidecar._sidecar.stop()
    assert lumen_verify.check(PASSAGE, [PASSAGE], question="When?")["status"] == "supported"


@needs_binary
def test_a_bad_request_raises_and_the_sidecar_keeps_running() -> None:
    with pytest.raises(lumen_verify.VerifyError) as raised:
        lumen_verify.check(PASSAGE, [PASSAGE], assurance="bogus")
    assert raised.value.kind.startswith("verify/")
    assert lumen_verify.check(PASSAGE, [PASSAGE])["status"] == "supported"


def test_a_second_death_raises_with_stderr(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    fake(tmp_path, monkeypatch, "import sys\nsys.stderr.write('weights are missing\n')\n")
    with pytest.raises(lumen_verify.SidecarFailed, match="weights are missing"):
        lumen_verify.check(PASSAGE, [PASSAGE])


def test_no_answer_in_time_raises(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    fake(tmp_path, monkeypatch, "import time\ntime.sleep(60)\n")
    with pytest.raises(lumen_verify.SidecarTimeout):
        lumen_verify.check(PASSAGE, [PASSAGE], timeout=0.5)
    assert _sidecar._sidecar is not None
    assert not _sidecar._sidecar.alive()


def test_missing_binary_names_three_places(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("LUMEN_BIN", raising=False)
    monkeypatch.setenv("PATH", "")
    with pytest.raises(lumen_verify.LumenNotFound) as raised:
        lumen_verify.check(PASSAGE, [PASSAGE])
    message = str(raised.value)
    assert "bin" in message and "LUMEN_BIN" in message and "PATH" in message


def test_module_runs_the_binary_with_its_arguments(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(lumen_main, "binary", lambda: sys.executable)
    monkeypatch.setattr(sys, "argv", ["lumen_verify", "-c", "raise SystemExit(3)"])
    assert lumen_main.main() == 3
