import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "train" / "btm"))

import fetch_checkpoint
import push
import train_b2

SEEDS = [f"btm-g-base{flip}-s{seed}" for flip in ("", "-f3", "-f6") for seed in (2, 3)]
HELD = {
    "btm-b4-teacher-s0": "lumen-btm-b4-teacher-r4",
    "btm-g-base-s2": "lumen-btm-b4-teacher",
    "btm-g-base-s3": "lumen-btm-b4-teacher",
    "btm-g-base-f3-s2": "lumen-btm-b4-teacher-r2",
    "btm-g-base-f3-s3": "lumen-btm-b4-teacher-r3",
    "btm-g-base-f6-s2": "lumen-btm-b4-teacher-r3",
    "btm-g-base-f6-s3": "lumen-btm-b4-teacher-r3",
    "btm-g-base-s0": "lumen-btm-b2-first",
    "btm-g-base-f3-s0": "lumen-btm-b2-main",
    "btm-t-base-s1": "lumen-btm-b2-arm-t",
}


def test_resume_group_holds_only_the_teacher_at_its_saved_step() -> None:
    jobs = train_b2.jobs("resume")
    assert [(job["name"], job["start"]) for job in jobs] == [("btm-b4-teacher-s0", 23191)]
    assert jobs[0]["arm"] == "b4" and jobs[0]["size"] == "large"
    assert jobs[0]["check"] == {16000: 0.035, 17000: 0.010, 18000: 0.401}


def test_resume_jobs_keep_the_settings_of_their_first_runs() -> None:
    first = {job["name"]: job for job in train_b2.jobs("week")}
    for job in train_b2.jobs("resume"):
        assert {key: job[key] for key in first[job["name"]]} == first[job["name"]]


@pytest.mark.parametrize("group", ["teacher", "week", "leftover", "resume", "main", "students"])
def test_every_group_names_a_start_step_and_the_teacher_never_starts_fresh(group: str) -> None:
    jobs = train_b2.planned(group, 0.0)
    assert jobs and all("start" in job for job in jobs)
    for job in jobs:
        assert job["start"] == train_b2.RESUME.get(job["name"], 0)
    assert all(job["start"] == 23191 for job in jobs if job["name"] == "btm-b4-teacher-s0")


def test_the_finished_seeds_are_marked_and_the_teacher_is_not() -> None:
    marked = {job["name"]: job["finished"] for job in train_b2.planned("week", 0.0)}
    assert marked == {"btm-b4-teacher-s0": False, **dict.fromkeys(SEEDS, True)}


def test_push_pins_the_image(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    argv = [
        "push.py",
        "train_b2.py",
        "--user",
        "someone",
        "--slug",
        "lumen-btm-b4-teacher-r3",
        "--module",
        "student.py",
        "--set",
        'GROUP="resume"',
        "--out",
        str(tmp_path),
    ]
    monkeypatch.setattr(sys, "argv", argv)
    push.main()
    metadata = json.loads((tmp_path / "kernel-metadata.json").read_text(encoding="utf-8"))
    assert metadata["docker_image"] == push.IMAGE
    assert push.IMAGE.startswith("gcr.io/kaggle-private-byod/python@sha256:")
    assert metadata["is_private"] is True
    assert 'GROUP = "resume"' in (tmp_path / "kernel.py").read_text(encoding="utf-8")


@pytest.mark.parametrize(("name", "kernel"), HELD.items())
def test_fetch_asks_only_the_kernel_that_holds_the_run(name: str, kernel: str) -> None:
    assert fetch_checkpoint.kernel_of(name) == kernel


@pytest.mark.parametrize("name", ["btm-b4-teacher-s1", "btm-g-large-s0"])
def test_fetch_refuses_a_run_that_no_kernel_holds(name: str) -> None:
    with pytest.raises(SystemExit, match="no kernel holds"):
        fetch_checkpoint.kernel_of(name)


def checkpoint(folder: Path) -> None:
    (folder / "fp32").mkdir(parents=True)
    for file in ("model.onnx", "tokenizer.json", "config.json", "fp32/model.safetensors", "fp32/model.onnx"):
        (folder / file).write_text(file, encoding="utf-8")
    digest = fetch_checkpoint.sha256
    (folder / "backend.json").write_text(json.dumps({"onnx_sha256": digest(folder / "model.onnx")}), encoding="utf-8")
    record = {
        "weights_sha256": {"model.safetensors": digest(folder / "fp32" / "model.safetensors")},
        "fp32_onnx_sha256": digest(folder / "fp32" / "model.onnx"),
    }
    (folder / "train.json").write_text(json.dumps(record), encoding="utf-8")


@pytest.mark.parametrize("file", ["model.onnx", "fp32/model.safetensors", "fp32/model.onnx"])
def test_fetch_refuses_a_file_that_differs_from_its_hash(tmp_path: Path, file: str) -> None:
    checkpoint(tmp_path / "run")
    assert fetch_checkpoint.problems(tmp_path / "run", True) == []
    (tmp_path / "run" / file).write_text("cut off", encoding="utf-8")
    assert fetch_checkpoint.problems(tmp_path / "run", True) == [f"{file} is missing or differs from its recorded hash"]


def test_fetch_names_the_missing_files(tmp_path: Path) -> None:
    checkpoint(tmp_path / "run")
    (tmp_path / "run" / "backend.json").unlink()
    assert fetch_checkpoint.problems(tmp_path / "run", False) == ["backend.json is missing"]
