import hashlib
import json
import subprocess
import sys
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

from lumen_lab.pii import export_tagger, tagger, tagger_quality
from lumen_lab.pii import tagger_timing as timing
from lumen_lab.pii.worker import fingerprint


def row(p95: float, valid: bool = True) -> dict[str, Any]:
    return {"valid": valid, "p95_ms_per_1000_chars": p95}


def test_the_median_of_three_valid_passes_decides() -> None:
    assert timing.decide([row(390.0), row(450.0), row(400.0)])["passes"] is True
    missed = timing.decide([row(100.0, valid=False), row(400.1), row(390.0), row(500.0)])
    assert missed["passes"] is False
    assert missed["median_p95"] == 400.1


def test_fewer_than_three_valid_passes_decide_nothing() -> None:
    assert timing.decide([row(300.0), row(300.0), row(300.0, valid=False)])["passes"] is None


def test_background_leaves_out_the_own_process() -> None:
    before = timing.Clock(idle=0, total=0, own=0.0)
    assert timing.background(before, timing.Clock(idle=60, total=100, own=35.0)) == pytest.approx(0.05)
    assert timing.background(before, timing.Clock(idle=60, total=100, own=45.0)) == 0.0


def test_every_load_condition_is_named() -> None:
    assert timing.obstacles(0.10, 1000, True, []) == []
    assert len(timing.obstacles(0.11, 999, False, ["rustc.exe"])) == 4


def test_other_documents_are_refused(tmp_path: Path) -> None:
    docs = tmp_path / "docs.jsonl"
    docs.write_text(json.dumps({"id": "a", "text": "one"}) + "\n", encoding="utf-8")
    assert timing.read_docs(docs, {"a": {"text": fingerprint("one")}})[0]["id"] == "a"
    with pytest.raises(ValueError, match="counted run"):
        timing.read_docs(docs, {"a": {"text": fingerprint("two")}})


class Laptop:
    def __init__(self, monkeypatch: pytest.MonkeyPatch, out: Path, outcomes: list[Any]) -> None:
        self.outcomes = outcomes
        self.threads: list[int] = []
        self.decided_before: list[bool] = []
        monkeypatch.setattr(timing, "machine", lambda: timing.Machine("AMD Ryzen 7 5700U", "test"))
        monkeypatch.setattr(timing, "software", dict)
        monkeypatch.setattr(timing, "files", lambda folder: {})
        monkeypatch.setattr(timing, "OUT", out)
        monkeypatch.setattr("lumen_lab.pii.tagger_timing.subprocess.run", self.run)

    def run(self, command: list[str], check: bool) -> Any:
        out = Path(command[command.index("--out") + 1])
        self.threads.append(int(command[command.index("--threads") + 1]))
        self.decided_before.append((out.parent / "timing.json").exists())
        outcome = self.outcomes.pop(0)
        if outcome != "noisy":
            out.with_suffix(".started").touch()
        if isinstance(outcome, dict):
            timing.save(out, outcome)
        return SimpleNamespace(returncode=0 if isinstance(outcome, dict) else timing.NOT_QUIET)


def test_the_product_pass_runs_after_the_decision_and_cannot_change_it(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    laptop = Laptop(
        monkeypatch, tmp_path, [row(500.0), "crash", row(1.0, valid=False), row(450.0), row(460.0), row(100.0)]
    )
    timing.run_all(tmp_path, tmp_path, tmp_path)
    result = json.loads((tmp_path / "timing.json").read_text(encoding="utf-8"))
    assert (result["passes"], result["median_p95"]) == (False, 460.0)
    assert (result["started"], result["void"], result["without_figures"]) == (5, 1, 1)
    assert laptop.threads == [2, 2, 2, 2, 2, 5]
    assert laptop.decided_before == [False] * 5 + [True]
    assert json.loads((tmp_path / "product.json").read_text(encoding="utf-8"))["decides"] is False
    with pytest.raises(SystemExit, match="timed already"):
        timing.run_all(tmp_path, tmp_path, tmp_path)


def test_a_noisy_machine_uses_no_attempt_and_the_run_continues(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    Laptop(monkeypatch, tmp_path, [row(300.0), "noisy"])
    with pytest.raises(SystemExit, match="no pass was started"):
        timing.run_all(tmp_path, tmp_path, tmp_path)
    assert not (tmp_path / "timing.json").exists()
    laptop = Laptop(monkeypatch, tmp_path, [row(310.0), row(320.0), row(200.0, valid=False), row(210.0, valid=False)])
    timing.run_all(tmp_path, tmp_path, tmp_path)
    assert laptop.threads == [2, 2, 5, 5]
    assert json.loads((tmp_path / "timing.json").read_text(encoding="utf-8"))["started"] == 3


def test_six_started_passes_without_three_valid_ones_give_no_result(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    laptop = Laptop(monkeypatch, tmp_path, [row(300.0), row(300.0), "crash", "crash", "crash", "crash", row(1.0)])
    with pytest.raises(SystemExit, match="no result"):
        timing.run_all(tmp_path, tmp_path, tmp_path)
    assert json.loads((tmp_path / "timing.json").read_text(encoding="utf-8"))["passes"] is None
    assert laptop.threads == [2] * 6


def test_waiting_comes_before_loading_and_validity_before_any_time(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    (tmp_path / "model.onnx").write_bytes(b"model")
    found = {"spans": [], "text": fingerprint("one")}
    (tmp_path / "spans.json").write_text(json.dumps({"docs": {"a": found}}), encoding="utf-8")
    (tmp_path / "docs.jsonl").write_text(json.dumps({"id": "a", "text": "one"}) + "\n", encoding="utf-8")
    out = tmp_path / "counted-1.json"
    events = []

    read = timing.read_docs

    def quiet() -> dict[str, float]:
        events.append("quiet")
        return {}

    def read_docs(path: Path, counted: Any) -> list[dict[str, str]]:
        events.append("documents")
        return read(path, counted)

    def valid(load: float, mains: bool) -> bool:
        events.append("validity")
        assert not out.exists()
        return False

    def quantile(values: Any, q: float) -> float:
        events.append("time")
        return 98765.0

    clocks = iter([timing.Clock(0, 0, 0.0), timing.Clock(50, 100, 0.0)])
    monkeypatch.setattr(timing, "SPANS_SHA256", hashlib.sha256((tmp_path / "spans.json").read_bytes()).hexdigest())
    monkeypatch.setattr(timing, "FILES", {"model.onnx": hashlib.sha256(b"model").hexdigest()})
    monkeypatch.setattr(timing, "software", dict)
    monkeypatch.setattr(timing, "windows", lambda: SimpleNamespace(SetThreadExecutionState=lambda flags: 1))
    monkeypatch.setattr(timing, "wait_until_quiet", quiet)
    monkeypatch.setattr(timing, "read_docs", read_docs)
    monkeypatch.setattr(timing, "clock", lambda: next(clocks))
    monkeypatch.setattr(timing, "on_mains", lambda: True)
    monkeypatch.setattr(timing, "is_valid", valid)
    monkeypatch.setattr("lumen_lab.pii.run.quantile", quantile)
    monkeypatch.setattr("lumen_lab.pii.tagger.tag", lambda *_: {"docs": {"a": found | {"ms": 98765.0}}})
    timing.one_pass(tmp_path, tmp_path / "docs.jsonl", tmp_path / "spans.json", out, 2)
    assert events == ["quiet", "documents", "validity", "time", "time"]
    assert "98765" not in capsys.readouterr().out
    assert json.loads(out.read_text(encoding="utf-8"))["valid"] is False


def test_the_waiting_stage_loads_no_model_code() -> None:
    heavy = "{'numpy', 'onnxruntime', 'tokenizers', 'lumen_lab.pii.run', 'lumen_lab.pii.tagger'}"
    code = f"import sys, lumen_lab.pii.tagger_timing; print(sorted({heavy} & set(sys.modules)))"
    shown = subprocess.run([sys.executable, "-c", code], capture_output=True, text=True, check=True).stdout
    assert shown.strip() == "[]"


def test_the_pinned_values_are_those_of_the_plan_and_the_exporter() -> None:
    assert timing.TARGET == tagger_quality.TARGET
    assert timing.TARGET_SHA256 == tagger_quality.TARGET_SHA256
    assert timing.SPANS_SHA256 == tagger_quality.SPANS_SHA256
    upstream = export_tagger.CANDIDATES["ettin-68m"].files
    assert {
        "model.onnx": timing.TARGET_SHA256,
        "tokenizer.json": upstream["tokenizer.json"],
        "config.json": upstream["config.json"],
    } == timing.FILES
    lock = (Path(timing.__file__).parents[2] / "uv.lock").read_text(encoding="utf-8")
    for name, version in timing.SOFTWARE.items():
        assert f'name = "{name}"\nversion = "{version}"\n' in lock.replace("\r\n", "\n")
    assert export_tagger.LIMITS["p95_ms_per_1000_chars"] == timing.LIMIT


@pytest.mark.parametrize("name", ["model.onnx", "tokenizer.json", "config.json"])
def test_every_file_the_tagger_reads_is_checked(monkeypatch: pytest.MonkeyPatch, tmp_path: Path, name: str) -> None:
    assert tuple(timing.FILES) == tagger.FILES
    right = {n: hashlib.sha256(n.encode()).hexdigest() for n in timing.FILES}
    for file in right:
        (tmp_path / file).write_bytes(file.encode())
    monkeypatch.setattr(timing, "FILES", right)
    assert timing.files(tmp_path) == right
    (tmp_path / name).write_bytes(b"other")
    with pytest.raises(SystemExit, match=name):
        timing.files(tmp_path)


@pytest.mark.parametrize("name", ["onnxruntime", "tokenizers"])
def test_another_version_is_refused(monkeypatch: pytest.MonkeyPatch, name: str) -> None:
    found = dict(timing.SOFTWARE)
    monkeypatch.setattr("importlib.metadata.version", found.__getitem__)
    assert timing.software() == timing.SOFTWARE
    found[name] = "0"
    with pytest.raises(SystemExit, match="the rule fixes"):
        timing.software()


@pytest.mark.parametrize("stage", ["run", "pass"])
def test_another_output_folder_is_refused(monkeypatch: pytest.MonkeyPatch, tmp_path: Path, stage: str) -> None:
    common = [f"--{part}={tmp_path}" for part in ("folder", "docs", "spans")]
    monkeypatch.setattr(sys, "argv", ["timing", stage, *common, f"--out={tmp_path / 'counted-1.json'}"])
    with pytest.raises(SystemExit) as stopped:
        timing.main()
    assert stopped.value.code == 2
    assert timing.OUT.parts[-5:] == ("benchmarks", "results", "pii", "tagger", "ettin-timing")


def test_validity_reads_load_and_power_only() -> None:
    assert timing.is_valid(0.10, True)
    assert not timing.is_valid(0.101, True)
    assert not timing.is_valid(0.0, False)


@pytest.mark.skipif(sys.platform != "win32", reason="reads the Windows counters")
def test_the_windows_counters_read() -> None:
    assert timing.clock().total > 0
    assert timing.free_mb() > 0
    assert timing.on_mains() in (True, False)
    assert timing.processor()
    assert isinstance(timing.builders(), list)
