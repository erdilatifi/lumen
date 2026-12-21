from __future__ import annotations

import json
import os
import signal
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

TRAIN_DIR = Path(__file__).resolve().parents[2] / "benchmarks" / "train"
sys.path[:0] = [str(TRAIN_DIR / "btm"), str(TRAIN_DIR / "portable"), str(Path(__file__).resolve().parent)]

import student  # noqa: E402
from test_btm_resume import CHECK, JOB, NAME, TRAIN, data, runs  # noqa: E402
from test_portable import Hub  # noqa: E402

__all__ = ["data", "runs"]

if os.environ.get("LUMEN_REQUIRE_TORCH"):
    import torch
    import transformers
else:
    torch = pytest.importorskip("torch")
    transformers = pytest.importorskip("transformers")

forks = pytest.mark.skipif(sys.platform == "win32", reason="the training kernel forks its workers")


@pytest.fixture(autouse=True)
def _signals() -> Iterator[None]:
    before = [(s, signal.getsignal(s)) for s in (signal.SIGTERM, signal.SIGINT)]
    yield
    for number, handler in before:
        signal.signal(number, handler)
    student.STOPPED.clear()


def signalled_at(step: int, monkeypatch: pytest.MonkeyPatch) -> None:
    real = student.checkpoint.Checkpointer.maybe

    def maybe(self: Any, at: int, stop_at: float = 0.0, pause: bool = False) -> bool:
        if at == step and not self.first:
            signal.raise_signal(signal.SIGTERM)
        return bool(real(self, at, stop_at, pause))

    monkeypatch.setattr(student.checkpoint.Checkpointer, "maybe", maybe)


def session(hub: Hub, holder: str) -> Any:
    lock = student.jobside.Lock(hub, "r", holder, "local")
    assert lock.acquire()
    return student.store.Session(lock, heartbeat=None)


def test_a_signal_saves_the_state_and_the_resume_is_exact(
    runs: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch
) -> None:
    student.train(JOB, TRAIN, CHECK)
    whole = runs.pop()
    signalled_at(9, monkeypatch)
    with pytest.raises(student.checkpoint.Interrupted, match="step 9"):
        student.train(JOB, TRAIN, CHECK)
    target = student.INPUT / "earlier" / NAME / "state.pt"
    target.parent.mkdir(parents=True)
    os.replace(student.OUT / NAME / "state.pt", target)
    torch.manual_seed(999)
    student.train({**JOB, "start": 9}, TRAIN, CHECK)
    resumed = runs.pop()
    assert resumed["job"]["resumed_from"] == 9 and resumed["job"]["rng_restored"]
    for key, value in whole["weights"].items():
        assert torch.equal(value, resumed["weights"][key]), key


def test_a_run_resumes_from_the_store_and_refuses_a_store_behind_its_plan(
    runs: list[dict[str, Any]], tmp_path: Path
) -> None:
    hub = Hub(tmp_path)
    first = session(hub, "a")
    student.train({**JOB, "stop_step": 6}, TRAIN, CHECK, first)
    first.close()
    (student.OUT / NAME / "state.pt").unlink()
    second = session(hub, "b")
    with pytest.raises(SystemExit, match="the store holds step 6"):
        student.train({**JOB, "start": 7}, TRAIN, CHECK, second)
    student.train({**JOB, "start": 6}, TRAIN, CHECK, second)
    assert runs.pop()["job"]["resumed_from"] == 6


@forks
def test_a_stored_run_uploads_its_finished_files_without_the_state(
    data: dict[str, Path], monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    hub = Hub(tmp_path)

    def open_run(run: str, service: str, heartbeat: float | None = None) -> Any:
        return session(hub, "worker")

    def learn(row: dict[str, Any], *_: Any) -> None:
        folder = student.OUT / row["name"]
        (folder / "fp32").mkdir(parents=True)
        (folder / "fp32" / "record.json").write_text("{}", encoding="utf-8")

    def ship(name: str) -> None:
        (student.OUT / name / "train.json").write_text(json.dumps({"name": name}), encoding="utf-8")

    monkeypatch.setenv(student.STATE_REPO, "o/s")
    monkeypatch.setattr(student.store, "open_run", open_run)
    monkeypatch.setattr(student, "train", learn)
    monkeypatch.setattr(student, "export", ship)
    notes = tmp_path / "notes"
    notes.mkdir()
    assert student.attempt({**JOB}, data, notes) == "finished"
    uploaded = set(hub.versions[-1])
    assert "runs/r/done/train.json" in uploaded
    assert not any(path.endswith("state.pt") for path in uploaded)
    assert student.attempt({**JOB}, data, notes) == "already finished in the store"
