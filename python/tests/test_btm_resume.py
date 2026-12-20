import importlib
import json
import os
import shutil
import signal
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
    pad_token = "[PAD]"

    def save_pretrained(self, folder: str) -> None:
        (Path(folder) / "tokenizer.json").write_text(json.dumps({"model": {"vocab": {}}}), encoding="utf-8")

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
    exported: list[dict[str, Any]] = []

    def keep(job: dict[str, Any], model: Any, *rest: Any) -> None:
        weights = {key: value.detach().clone() for key, value in model.state_dict().items()}
        exported.append({"job": job, "weights": weights})

    settings(tmp_path, monkeypatch)
    monkeypatch.setattr(student, "keep_weights", keep)
    return exported


def settings(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    torch.set_num_threads(1)
    monkeypatch.setattr(student, "INPUT", tmp_path / "input")
    monkeypatch.setattr(student, "OUT", tmp_path / "working")
    monkeypatch.setitem(student.MODELS, "tiny", ("tiny-deberta", "0", "MIT", 4, 10**6, 1e-3))
    monkeypatch.setattr(student, "tokenizer_of", lambda repo, revision: Words())
    monkeypatch.setattr(student, "model_of", tiny)
    (tmp_path / "input").mkdir()


@pytest.fixture
def data(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> dict[str, Path]:
    settings(tmp_path, monkeypatch)
    monkeypatch.setattr(student, "VALIDATION", len(CHECK))
    monkeypatch.setattr(student, "SAVE_SECONDS", 0)
    path = tmp_path / "arm-g.jsonl"
    path.write_text("".join(json.dumps(row) + "\n" for row in CHECK + TRAIN), encoding="utf-8")
    return {"g": path}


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


forks = pytest.mark.skipif(sys.platform == "win32", reason="the training kernel forks its workers")


def load_weights() -> Any:
    folder = student.OUT / NAME / "fp32"
    return transformers.DebertaV2ForSequenceClassification.from_pretrained(folder).state_dict()


@forks
def test_a_finished_run_holds_every_file_with_matching_hashes(
    data: dict[str, Path], capfd: pytest.CaptureFixture[str]
) -> None:
    student.run([JOB], data)
    dest = student.OUT / NAME
    assert {path.name for path in dest.iterdir()} == {
        "backend.json",
        "config.json",
        "fp32",
        "model.onnx",
        "tokenizer.json",
        "train.json",
    }
    record = json.loads((dest / "train.json").read_text(encoding="utf-8"))
    backend = json.loads((dest / "backend.json").read_text(encoding="utf-8"))
    assert backend["onnx_sha256"] == student.sha256(dest / "model.onnx")
    assert record["fp32_onnx_sha256"] == student.sha256(dest / "fp32" / "model.onnx")
    assert record["weights_sha256"]["model.safetensors"] == student.sha256(dest / "fp32" / "model.safetensors")
    assert record["parity"]["pairs"] == len(CHECK)
    assert json.loads((dest / "tokenizer.json").read_text(encoding="utf-8"))["padding"]["pad_id"] == 0
    out = capfd.readouterr().out
    for stage in ("export start", "weights loaded", "ONNX written", "INT8 written", "INT8 scored"):
        assert f"{NAME} memory {stage}: process" in out
    assert out.index(f"{NAME} weights on disk") < out.index(f"{NAME} memory export start")
    assert out.index(f"{NAME} parity") < out.index(f"{NAME} done accuracy")


@forks
@pytest.mark.parametrize("killed", [False, True])
def test_a_failed_onnx_export_leaves_the_weights_the_tokenizer_and_the_state(
    data: dict[str, Path], monkeypatch: pytest.MonkeyPatch, killed: bool
) -> None:
    def broken(*_: Any, **__: Any) -> None:
        if killed:
            os.kill(os.getpid(), signal.SIGKILL)
        raise MemoryError("no memory for the export")

    monkeypatch.setattr(torch.onnx, "export", broken)
    with pytest.raises(SystemExit, match=NAME):
        student.run([JOB], data)
    dest = student.OUT / NAME
    assert load_weights()
    assert (dest / "tokenizer.json").exists() and (dest / "state.pt").exists()
    assert not (dest / "train.json").exists()
    text = (student.OUT / f"{NAME}.failed").read_text(encoding="utf-8")
    assert ("SIGKILL" if killed else "no memory for the export") in text
    assert "fp32/record.json, state.pt" in text


@forks
def test_weights_kept_by_a_failed_export_finish_in_a_later_run(
    data: dict[str, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    with monkeypatch.context() as patch:
        patch.setattr(student, "export", lambda name: os.kill(os.getpid(), signal.SIGKILL))
        with pytest.raises(SystemExit, match=NAME):
            student.run([JOB], data)
    before = load_weights()
    shutil.move(student.OUT, student.INPUT / "r4")
    student.run([{**JOB, "start": 5}], data)
    after = load_weights()
    assert all(torch.equal(before[key], after[key]) for key in before)
    assert (student.OUT / NAME / "train.json").exists()


@forks
def test_the_state_outlives_an_export_whose_files_do_not_verify(
    data: dict[str, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    check = student.check_weights
    calls: list[str] = []

    def spoiled(name: str) -> dict[str, Any]:
        calls.append(name)
        if len(calls) == 2:
            (student.OUT / name / "tokenizer.json").write_text("{}", encoding="utf-8")
        return check(name)

    monkeypatch.setattr(student, "check_weights", spoiled)
    with pytest.raises(SystemExit, match=NAME):
        student.run([JOB], data)
    assert (student.OUT / NAME / "state.pt").exists()
    assert not (student.OUT / NAME / "train.json").exists()
    assert "differs from its recorded hash" in (student.OUT / f"{NAME}.failed").read_text(encoding="utf-8")
