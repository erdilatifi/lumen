import importlib
import os
import shutil
import sys
from pathlib import Path
from typing import Any

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "train" / "btm"))

import student

REQUIRED = bool(os.environ.get("LUMEN_REQUIRE_TORCH"))
torch = importlib.import_module("torch") if REQUIRED else pytest.importorskip("torch")
transformers = importlib.import_module("transformers") if REQUIRED else pytest.importorskip("transformers")

VOCAB = 64
NAME = "btm-g-tiny-s0"
JOB = {"name": NAME, "arm": "g", "size": "tiny", "seed": 0, "flip": 0.0}
WORDS = "the river city mayor council voted bridge plan rain closed road school opened report found".split()


class Words:
    pad_token_id = 0

    def code(self, text: str) -> list[int]:
        return [3 + sum(map(ord, word)) % (VOCAB - 3) for word in text.split()]

    def __call__(self, premises: list[str], claims: list[str], truncation: str, max_length: int) -> dict[str, Any]:
        rows = [[1, *self.code(p), 2, *self.code(c), 2][:max_length] for p, c in zip(premises, claims, strict=True)]
        return {"input_ids": rows}


def tiny(repo: str, revision: str) -> Any:
    config = transformers.DebertaV2Config(
        vocab_size=VOCAB,
        hidden_size=16,
        num_hidden_layers=2,
        num_attention_heads=2,
        intermediate_size=32,
        max_position_embeddings=64,
        num_labels=2,
        pad_token_id=0,
        hidden_dropout_prob=0.2,
        attention_probs_dropout_prob=0.2,
    )
    return transformers.DebertaV2ForSequenceClassification(config)


def pairs(count: int, offset: int) -> list[tuple[str, str, float]]:
    out = []
    for i in range(offset, offset + count):
        premise = " ".join(WORDS[(i * 7 + k) % len(WORDS)] for k in range(3 + i % 9))
        claim = " ".join(WORDS[(i * 3 + k) % len(WORDS)] for k in range(2 + i % 4))
        out.append((premise, claim, float(i % 3 == 0)))
    return out


TRAIN = pairs(64, 0)
CHECK = pairs(8, 100)


@pytest.fixture
def runs(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> list[dict[str, Any]]:
    torch.set_num_threads(1)
    exported: list[dict[str, Any]] = []

    def export(job: dict[str, Any], model: Any, *rest: Any) -> None:
        weights = {key: value.detach().clone() for key, value in model.state_dict().items()}
        exported.append({"job": job, "weights": weights})

    monkeypatch.setattr(student, "INPUT", tmp_path / "input")
    monkeypatch.setattr(student, "OUT", tmp_path / "working")
    monkeypatch.setitem(student.MODELS, "tiny", ("tiny", "0", "MIT", 4, 10**6, 1e-3))
    monkeypatch.setattr(student, "tokenizer_of", lambda repo, revision: Words())
    monkeypatch.setattr(student, "model_of", tiny)
    monkeypatch.setattr(student, "export", export)
    (tmp_path / "input").mkdir()
    return exported


def train(**extra: Any) -> None:
    student.train({**JOB, **extra}, TRAIN, CHECK)


def pause_at(step: int, kernel: str = "r2") -> Path:
    train(stop_step=step)
    saved = student.OUT / NAME / "state.pt"
    target: Path = student.INPUT / kernel / NAME / "state.pt"
    target.parent.mkdir(parents=True)
    shutil.move(saved, target)
    return target


def test_resumed_run_equals_the_uninterrupted_run(runs: list[dict[str, Any]]) -> None:
    train()
    assert not (student.OUT / NAME / "state.pt").exists()
    whole = runs.pop()
    assert whole["job"]["resumed_from"] == 0 and whole["job"]["state_sha256"] is None
    saved = pause_at(6)
    assert not runs
    state = torch.load(saved, map_location="cpu", weights_only=True)
    assert state["step"] == 6
    assert state["plan"] == whole["job"]["plan"]
    assert {"model", "optimiser", "schedule", "scaler", "rng"} <= set(state)
    assert state["schedule"]["last_epoch"] == 6
    assert state["optimiser"]["state"]
    train(start=6)
    resumed = runs.pop()
    assert resumed["job"]["resumed_from"] == 6
    assert resumed["job"]["plan"] == whole["job"]["plan"]
    assert resumed["job"]["state_sha256"] == student.sha256(saved)
    assert whole["weights"].keys() == resumed["weights"].keys()
    for key, value in whole["weights"].items():
        assert torch.equal(value, resumed["weights"][key]), key
    assert not (student.OUT / NAME / "state.pt").exists()


def test_a_state_without_random_state_resumes_and_runs_the_loss_check(
    runs: list[dict[str, Any]], capsys: pytest.CaptureFixture[str]
) -> None:
    saved = pause_at(6)
    state = torch.load(saved, map_location="cpu", weights_only=True)
    del state["rng"]
    torch.save(state, saved)
    train(start=6, check={2: 0.5, 4: 0.25})
    out = capsys.readouterr().out
    assert f"{NAME} state {saved} sha256 {student.sha256(saved)}" in out
    assert "resumed at step 6 of" in out and "random state not saved" in out
    assert f"{NAME} loss check step 2 without dropout" in out and "logged in training 0.500" in out
    assert f"{NAME} loss check step 4 without dropout" in out
    assert runs[-1]["job"]["resumed_from"] == 6


def test_a_missing_state_stops_the_run(runs: list[dict[str, Any]]) -> None:
    with pytest.raises(SystemExit, match="no saved state was found"):
        train(start=6)
    with pytest.raises(SystemExit, match="no saved state was found"):
        student.check_states([{**JOB, "start": 6}])
    assert not runs


def test_a_state_at_another_step_stops_the_run(runs: list[dict[str, Any]]) -> None:
    pause_at(5)
    with pytest.raises(SystemExit, match="is at step 5, planned to resume at step 6"):
        train(start=6)
    with pytest.raises(SystemExit, match="is at step 5"):
        student.check_states([{**JOB, "start": 6}])
    assert not runs


def test_two_states_stop_the_run(runs: list[dict[str, Any]]) -> None:
    saved = pause_at(6)
    other = student.INPUT / "r1" / NAME / "state.pt"
    other.parent.mkdir(parents=True)
    shutil.copy(saved, other)
    with pytest.raises(SystemExit, match="2 saved states found"):
        train(start=6)
    with pytest.raises(SystemExit, match="2 saved states found"):
        train()
    assert not runs


def test_a_state_where_a_fresh_start_is_planned_stops_the_run(runs: list[dict[str, Any]]) -> None:
    pause_at(6)
    with pytest.raises(SystemExit, match="planned to start at step 0"):
        train(start=0)
    assert not runs


def test_a_job_without_a_start_step_never_resumes_a_state_silently(runs: list[dict[str, Any]]) -> None:
    pause_at(6)
    with pytest.raises(SystemExit, match="planned to start at step 0"):
        train()
    with pytest.raises(SystemExit, match="planned to start at step 0"):
        student.check_states([JOB])
    assert not runs


def test_a_fresh_start_is_allowed_when_planned(runs: list[dict[str, Any]]) -> None:
    student.check_states([{**JOB, "start": 0}])
    train(start=0)
    assert runs[-1]["job"]["resumed_from"] == 0


def test_a_state_made_with_other_data_stops_the_run(runs: list[dict[str, Any]]) -> None:
    pause_at(6)
    with pytest.raises(SystemExit, match="made with other data or settings"):
        student.train({**JOB, "start": 6}, TRAIN[:-4], CHECK)
    assert not runs


def test_the_state_is_saved_on_schedule(runs: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch) -> None:
    steps: list[int] = []
    real = student.save_state

    def counted(path: Path, holders: dict[str, Any], plan: str, step: int) -> None:
        steps.append(step)
        real(path, holders, plan, step)

    monkeypatch.setattr(student, "save_state", counted)
    monkeypatch.setattr(student, "SAVE_SECONDS", 0)
    train(stop_step=5)
    assert steps == [1, 2, 3, 4, 5]
    assert torch.load(student.OUT / NAME / "state.pt", map_location="cpu", weights_only=True)["step"] == 5
    assert not list((student.OUT / NAME).glob("*.partial"))
