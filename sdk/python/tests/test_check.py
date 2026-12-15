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
unbundled = pytest.mark.skipif(
    (Path(lumen_verify.__file__).parent / "bin").is_dir(), reason="the package carries a binary"
)
MISSING = "verifier 'small' cannot load (absent); run `lumen pull small`"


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
    monkeypatch.delenv("LUMEN_OFFLINE", raising=False)
    monkeypatch.chdir(tmp_path)
    yield
    if _sidecar._sidecar is not None:
        _sidecar._sidecar.stop()
    _sidecar._sidecar = None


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


@unbundled
def test_missing_binary_names_three_places(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("LUMEN_BIN", raising=False)
    monkeypatch.setenv("PATH", "")
    with pytest.raises(lumen_verify.LumenNotFound) as raised:
        lumen_verify.check(PASSAGE, [PASSAGE])
    message = str(raised.value)
    assert "bin" in message and "LUMEN_BIN" in message and "PATH" in message


def fake_download(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, exit_code: int = 0) -> Path:
    marker = tmp_path / "pulled"
    fake(
        tmp_path,
        monkeypatch,
        f"""
import json, pathlib, sys
for line in sys.stdin:
    if pathlib.Path({str(marker)!r}).exists():
        reply = {{"format": "lumen-verify/0.1", "status": "supported", "sentences": []}}
    else:
        reply = {{"error": {{"kind": "verify/backend-unavailable", "message": {MISSING!r}}}}}
    print(json.dumps(reply), flush=True)
""",
    )
    script = tmp_path / "pull.py"
    script.write_text(
        f"""
import pathlib, sys
sys.stderr.write("downloading " + sys.argv[1] + "\\n")
with pathlib.Path({str(tmp_path / "calls")!r}).open("a") as calls:
    calls.write(sys.argv[1] + "\\n")
if {exit_code} == 0:
    pathlib.Path({str(marker)!r}).touch()
else:
    sys.stderr.write("cannot reach the model host\\n")
sys.exit({exit_code})
""",
        encoding="utf-8",
    )
    monkeypatch.setattr(
        _sidecar, "pull_command", lambda model: [sys.executable, str(script), model]
    )
    return tmp_path / "calls"


def test_a_missing_model_is_downloaded_once_with_progress_on_stderr(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    calls = fake_download(tmp_path, monkeypatch)
    assert lumen_verify.check(PASSAGE, [PASSAGE])["status"] == "supported"
    assert lumen_verify.check(PASSAGE, [PASSAGE])["status"] == "supported"
    assert calls.read_text().split() == ["small"]
    printed = capsys.readouterr()
    assert printed.out == ""
    assert "downloading small once" in printed.err
    assert "downloading small\n" in printed.err


def test_offline_argument_forbids_the_download(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    calls = fake_download(tmp_path, monkeypatch)
    with pytest.raises(lumen_verify.VerifyError, match="lumen pull small"):
        lumen_verify.check(PASSAGE, [PASSAGE], offline=True)
    assert not calls.exists()


def test_offline_environment_forbids_the_download_unless_overridden(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    calls = fake_download(tmp_path, monkeypatch)
    monkeypatch.setenv("LUMEN_OFFLINE", "1")
    with pytest.raises(lumen_verify.VerifyError, match="lumen pull small"):
        lumen_verify.check(PASSAGE, [PASSAGE])
    assert not calls.exists()
    assert lumen_verify.check(PASSAGE, [PASSAGE], offline=False)["status"] == "supported"


def test_a_failed_download_says_why(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    fake_download(tmp_path, monkeypatch, exit_code=1)
    with pytest.raises(lumen_verify.VerifyError, match="cannot reach the model host"):
        lumen_verify.check(PASSAGE, [PASSAGE])


@needs_binary
def test_offline_with_no_model_names_the_pull_command(tmp_path: Path) -> None:
    (tmp_path / "configs" / "pipelines" / "default.yaml").write_text(
        "name: default\nembedder: hash-256\nrerank:\n  model: lexical\n"
        "verify:\n  model: nli-deberta-v3-xsmall\n",
        encoding="utf-8",
    )
    with pytest.raises(lumen_verify.VerifyError, match="lumen pull nli-deberta-v3-xsmall"):
        lumen_verify.check(PASSAGE, [PASSAGE], offline=True)


def test_module_runs_the_binary_with_its_arguments(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(lumen_main, "binary", lambda: sys.executable)
    monkeypatch.setattr(sys, "argv", ["lumen_verify", "-c", "raise SystemExit(3)"])
    assert lumen_main.main() == 3


ECHO = """
import json, os, sys
for line in sys.stdin:
    request = json.loads(line)
    reply = {"status": "supported", "sentences": [], "answer": request["answer"], "pid": os.getpid()}
    print(json.dumps(reply), flush=True)
"""


def test_a_sidecar_that_gave_up_is_replaced_on_the_next_call(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fake(tmp_path, monkeypatch, "raise SystemExit(1)\n")
    with pytest.raises(lumen_verify.SidecarFailed):
        lumen_verify.check(PASSAGE, [PASSAGE])
    fake(tmp_path, monkeypatch, ECHO)
    assert lumen_verify.check("second", [PASSAGE])["answer"] == "second"


def test_an_interrupted_call_never_leaves_its_reply_for_the_next_one(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fake(tmp_path, monkeypatch, ECHO)
    lumen_verify.check("first", [PASSAGE])
    assert _sidecar._sidecar is not None
    waiting = _sidecar._sidecar.lines.get

    def interrupted(timeout: float) -> str:
        raise KeyboardInterrupt

    monkeypatch.setattr(_sidecar._sidecar.lines, "get", interrupted)
    with pytest.raises(KeyboardInterrupt):
        lumen_verify.check("interrupted", [PASSAGE])
    monkeypatch.setattr(_sidecar._sidecar.lines, "get", waiting)
    assert lumen_verify.check("after", [PASSAGE])["answer"] == "after"


def test_a_line_that_is_not_a_report_says_what_arrived(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fake(
        tmp_path,
        monkeypatch,
        "import sys\nsys.stdin.readline()\nprint('usage: lumen', flush=True)\n",
    )
    with pytest.raises(lumen_verify.SidecarFailed, match="usage: lumen"):
        lumen_verify.check(PASSAGE, [PASSAGE])


@unbundled
def test_a_wrong_lumen_bin_is_named(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setenv("LUMEN_BIN", str(tmp_path / "nowhere"))
    with pytest.raises(lumen_verify.LumenNotFound, match="LUMEN_BIN is .*nowhere"):
        lumen_verify.check(PASSAGE, [PASSAGE])


@unbundled
def test_module_without_a_binary_explains_instead_of_crashing(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.delenv("LUMEN_BIN", raising=False)
    monkeypatch.setenv("PATH", "")
    assert lumen_main.main() == 127
    assert "no lumen binary" in capsys.readouterr().err


@pytest.mark.skipif(sys.platform == "win32", reason="no fork on Windows")
def test_a_forked_child_starts_its_own_sidecar(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    if sys.platform != "win32":
        fake(tmp_path, monkeypatch, ECHO)
        parent = lumen_verify.check("parent", [PASSAGE])["pid"]
        read, write = os.pipe()
        child = os.fork()
        if child == 0:
            try:
                os.write(write, str(lumen_verify.check("child", [PASSAGE])["pid"]).encode())
                _sidecar._discard()
            finally:
                os._exit(0)
        os.close(write)
        os.waitpid(child, 0)
        assert int(os.read(read, 32)) != parent
        os.close(read)
        assert lumen_verify.check("parent again", [PASSAGE])["pid"] == parent
