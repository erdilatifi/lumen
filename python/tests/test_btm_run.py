import json
import os
import signal
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "train" / "btm"))

import student

pytestmark = pytest.mark.skipif(sys.platform == "win32", reason="the training kernel forks its workers")

Step = Callable[..., None]


def job(name: str, **extra: Any) -> dict[str, Any]:
    return {"name": name, "arm": "g", "size": "base", "seed": 0, "flip": 0.0, **extra}


def die(*_: Any) -> None:
    os.kill(os.getpid(), signal.SIGKILL)


def learn(row: dict[str, Any], *_: Any) -> None:
    fp32 = student.OUT / row["name"] / "fp32"
    fp32.mkdir(parents=True)
    (fp32 / "record.json").write_text("{}", encoding="utf-8")
    (student.OUT / row["name"] / "tokenizer.json").write_text("{}", encoding="utf-8")
    (student.OUT / row["name"] / "state.pt").write_bytes(b"state")


def ship(name: str) -> None:
    (student.OUT / name / "train.json").write_text("{}", encoding="utf-8")


@pytest.fixture
def data(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> dict[str, Path]:
    monkeypatch.setattr(student, "INPUT", tmp_path / "input")
    monkeypatch.setattr(student, "OUT", tmp_path / "working")
    (tmp_path / "input").mkdir()
    (tmp_path / "working").mkdir()
    path = tmp_path / "arm-g.jsonl"
    path.write_text(json.dumps(["premise", "claim", 1.0]) + "\n", encoding="utf-8")
    return {"g": path}


def steps(monkeypatch: pytest.MonkeyPatch, train: Step, export: Step) -> None:
    monkeypatch.setattr(student, "train", train)
    monkeypatch.setattr(student, "export", export)


def failure(name: str) -> str:
    return (student.OUT / f"{name}.failed").read_text(encoding="utf-8")


def test_a_run_where_every_job_finishes_passes(data: dict[str, Path], monkeypatch: pytest.MonkeyPatch) -> None:
    steps(monkeypatch, learn, ship)
    student.run([job("btm-a"), job("btm-b")], data)
    assert not list(student.OUT.glob("*.failed"))


def test_a_training_process_killed_by_the_kernel_fails_the_run_by_name(
    data: dict[str, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    def train(row: dict[str, Any], *rest: Any) -> None:
        if row["name"] == "btm-a":
            die()
        learn(row)

    steps(monkeypatch, train, ship)
    with pytest.raises(SystemExit, match="btm-a"):
        student.run([job("btm-a"), job("btm-b")], data)
    assert "training failed: killed by SIGKILL" in failure("btm-a")
    assert (student.OUT / "btm-b" / "train.json").exists()
    assert not (student.OUT / "btm-b.failed").exists()


def test_an_export_killed_by_the_kernel_keeps_the_weights_and_the_state(
    data: dict[str, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    steps(monkeypatch, learn, die)
    with pytest.raises(SystemExit, match="btm-a"):
        student.run([job("btm-a")], data)
    assert "export failed: killed by SIGKILL" in failure("btm-a")
    assert "kept in the output: fp32/record.json, state.pt" in failure("btm-a")
    assert (student.OUT / "btm-a" / "fp32" / "record.json").exists()
    assert (student.OUT / "btm-a" / "state.pt").exists()


def test_a_killed_worker_fails_the_run_and_names_every_job_it_left(
    data: dict[str, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(student, "attempt", die)
    with pytest.raises(SystemExit, match=r"btm-a.*btm-b.*worker 0 killed by SIGKILL"):
        student.run([job("btm-a"), job("btm-b")], data)
    assert "running when the workers ended" in failure("btm-a")
    assert "never started when the workers ended" in failure("btm-b")


def test_an_error_in_a_step_is_recorded_with_its_message(
    data: dict[str, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    def train(*_: Any) -> None:
        raise SystemExit("loss is not finite at step 7")

    steps(monkeypatch, train, ship)
    with pytest.raises(SystemExit, match="btm-a"):
        student.run([job("btm-a")], data)
    assert "loss is not finite at step 7" in failure("btm-a")


def test_training_that_leaves_nothing_behind_fails(data: dict[str, Path], monkeypatch: pytest.MonkeyPatch) -> None:
    steps(monkeypatch, lambda *_: None, ship)
    with pytest.raises(SystemExit, match="btm-a"):
        student.run([job("btm-a")], data)
    assert "neither weights nor a saved state" in failure("btm-a")


def test_an_export_that_writes_no_record_fails(data: dict[str, Path], monkeypatch: pytest.MonkeyPatch) -> None:
    steps(monkeypatch, learn, lambda *_: None)
    with pytest.raises(SystemExit, match="btm-a"):
        student.run([job("btm-a")], data)
    assert "without train.json" in failure("btm-a")


def test_kept_weights_are_exported_without_training_again(
    data: dict[str, Path], monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    kept = student.INPUT / "r4" / "btm-a"
    (kept / "fp32").mkdir(parents=True)
    (kept / "fp32" / "record.json").write_text("{}", encoding="utf-8")
    (kept / "tokenizer.json").write_text("{}", encoding="utf-8")
    steps(monkeypatch, die, ship)
    student.check_states([job("btm-a", start=5)])
    assert "need only the export" in capsys.readouterr().out
    student.run([job("btm-a", start=5)], data)
    assert (student.OUT / "btm-a" / "train.json").exists()


def test_two_sets_of_kept_weights_stop_the_run(data: dict[str, Path]) -> None:
    for kernel in ("r4", "r5"):
        fp32 = student.INPUT / kernel / "btm-a" / "fp32"
        fp32.mkdir(parents=True)
        (fp32 / "record.json").write_text("{}", encoding="utf-8")
    with pytest.raises(SystemExit, match="2 sets of trained weights"):
        student.check_states([job("btm-a")])


def test_a_finished_job_is_not_trained_again_when_its_output_is_not_attached(data: dict[str, Path]) -> None:
    with pytest.raises(SystemExit, match="finished in an earlier kernel"):
        student.check_states([job("btm-a", finished=True)])
    done = student.INPUT / "r3" / "btm-a"
    done.mkdir(parents=True)
    (done / "train.json").write_text("{}", encoding="utf-8")
    student.check_states([job("btm-a", finished=True)])
