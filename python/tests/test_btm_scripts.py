import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "train" / "btm"))

import fetch_checkpoint
import push
import train_b2


def test_resume_group_holds_the_four_open_jobs_teacher_first() -> None:
    jobs = train_b2.jobs("resume")
    assert [(job["name"], job["start"]) for job in jobs] == [
        ("btm-b4-teacher-s0", 18755),
        ("btm-g-base-f3-s3", 5093),
        ("btm-g-base-f6-s2", 0),
        ("btm-g-base-f6-s3", 0),
    ]
    assert jobs[0]["arm"] == "b4" and jobs[0]["size"] == "large"
    assert jobs[0]["check"] == {16000: 0.035, 17000: 0.010, 18000: 0.401}
    assert [job["flip"] for job in jobs[1:]] == [0.03, 0.06, 0.06]
    assert all(job["arm"] == "g" and job["size"] == "base" and not job["check"] for job in jobs[1:])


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
    assert all(job["start"] == 18755 for job in jobs if job["name"] == "btm-b4-teacher-s0")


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


@pytest.mark.parametrize("name", ["btm-b4-teacher-s0", "btm-g-base-f3-s3", "btm-g-base-f6-s2", "btm-g-base-f6-s3"])
def test_fetch_looks_in_the_resumed_kernel_first(name: str) -> None:
    assert fetch_checkpoint.kernels(name)[0] == "lumen-btm-b4-teacher-r3"
