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


def test_the_teacher_and_the_seeds_are_marked_finished() -> None:
    marked = {job["name"]: job["finished"] for job in train_b2.planned("week", 0.0)}
    assert marked == dict.fromkeys(["btm-b4-teacher-s0", *SEEDS], True)


@pytest.mark.parametrize("group", ["resume", "teacher", "week", "leftover"])
def test_a_push_with_only_the_paused_teacher_state_stops(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, group: str
) -> None:
    paused = tmp_path / "lumen-btm-b4-teacher-r3" / "btm-b4-teacher-s0"
    paused.mkdir(parents=True)
    (paused / "state.pt").write_bytes(b"step 23191")
    monkeypatch.setattr(train_b2.student, "INPUT", tmp_path)
    teacher = [job for job in train_b2.planned(group, 0.0) if job["name"] == "btm-b4-teacher-s0"]
    with pytest.raises(SystemExit, match="btm-b4-teacher-s0: finished in an earlier kernel"):
        train_b2.student.check_states(teacher)


def test_the_finished_teacher_is_skipped_when_its_output_is_attached(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    done = tmp_path / "lumen-btm-b4-teacher-r4" / "btm-b4-teacher-s0"
    done.mkdir(parents=True)
    (done / "train.json").write_text("{}", encoding="utf-8")
    monkeypatch.setattr(train_b2.student, "INPUT", tmp_path)
    train_b2.student.check_states(train_b2.planned("resume", 0.0))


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
        "parity": {"pairs": 136},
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


@pytest.mark.parametrize("fp32", [False, True])
def test_fetch_names_a_missing_train_json(tmp_path: Path, fp32: bool) -> None:
    checkpoint(tmp_path / "run")
    (tmp_path / "run" / "train.json").unlink()
    assert fetch_checkpoint.problems(tmp_path / "run", fp32) == ["train.json is missing"]


@pytest.mark.parametrize("fp32", [False, True])
def test_fetch_refuses_an_export_that_did_not_finish(tmp_path: Path, fp32: bool) -> None:
    checkpoint(tmp_path / "run")
    (tmp_path / "run" / "train.json").write_text(json.dumps({"name": "run"}), encoding="utf-8")
    assert fetch_checkpoint.problems(tmp_path / "run", fp32) == [
        "train.json records no parity, so the export did not finish"
    ]


@pytest.mark.parametrize("fp32", [False, True])
def test_fetch_refuses_a_run_that_holds_a_state(tmp_path: Path, fp32: bool) -> None:
    checkpoint(tmp_path / "run")
    (tmp_path / "run" / "state.pt").write_bytes(b"paused")
    assert fetch_checkpoint.problems(tmp_path / "run", fp32) == [
        "state.pt is present, so the run paused and did not finish"
    ]


def test_the_teacher_is_pinned_to_its_documented_hashes() -> None:
    assert fetch_checkpoint.PINNED == {
        "btm-b4-teacher-s0": {
            "model.onnx": "b5e590559c9b5b44d69085b110a2ce8a5774bfc93bea6609043cccd693acf80a",
            "fp32/model.onnx": "e88464ce814610f2b88ed59986b449fc5c72ea057e083de7e759ab40c72238ea",
            "fp32/model.safetensors": "f425395a533ebb20878ac96599364cfdf137f84d978c7b60d88c1fb5b180d3c5",
        },
    }


@pytest.mark.parametrize("fp32", [False, True])
def test_fetch_refuses_a_teacher_that_differs_from_the_pinned_hashes(tmp_path: Path, fp32: bool) -> None:
    teacher = tmp_path / "btm-b4-teacher-s0"
    checkpoint(teacher)
    expected = ["model.onnx differs from the hash pinned for btm-b4-teacher-s0 in fetch_checkpoint.py"]
    if fp32:
        expected += [
            f"{file} differs from the hash pinned for btm-b4-teacher-s0 in fetch_checkpoint.py"
            for file in ("fp32/model.onnx", "fp32/model.safetensors")
        ]
    assert fetch_checkpoint.problems(teacher, fp32) == expected


@pytest.mark.parametrize("fp32", [False, True])
def test_fetch_accepts_a_teacher_that_matches_the_pinned_hashes(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, fp32: bool
) -> None:
    teacher = tmp_path / "btm-b4-teacher-s0"
    checkpoint(teacher)
    files = ("model.onnx", "fp32/model.onnx", "fp32/model.safetensors")
    pinned = {file: fetch_checkpoint.sha256(teacher / file) for file in files}
    monkeypatch.setitem(fetch_checkpoint.PINNED, "btm-b4-teacher-s0", pinned)
    assert fetch_checkpoint.problems(teacher, fp32) == []
    (teacher / "fp32" / "model.onnx").unlink()
    (teacher / "train.json").write_text(json.dumps({"parity": {}}), encoding="utf-8")
    assert fetch_checkpoint.problems(teacher, fp32) == (["fp32/model.onnx is missing"] if fp32 else [])
