import json
import random
import sys
from pathlib import Path
from typing import Any

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "train" / "btm"))

import draw_c2b
import fetch_checkpoint
import push
import score_b2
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


def test_c2b_groups_train_the_three_way_head_on_the_preregistered_arms() -> None:
    pilot, teacher = train_b2.jobs("c2b-pilot"), train_b2.jobs("c2b-teacher")
    assert [(j["name"], j["arm"], j["size"], j["heads"]) for j in pilot] == [
        ("btm-c2b-base-s0", "cg", "base", 3),
        ("btm-c2b-base-s1", "cg", "base", 3),
    ]
    assert [(j["name"], j["arm"], j["size"], j["seed"], j["heads"]) for j in teacher] == [
        ("btm-c2b-teacher-s0", "cb4", "large", 0, 3)
    ]
    assert all(j["flip"] == 0.0 for j in pilot + teacher)


def test_binary_arms_see_the_labels_they_saw_before() -> None:
    pairs = [("p", "c", y) for y in (*train_b2.NLI_CLASSES, *train_b2.VITAMINC_CLASSES.values(), 0.37)]
    assert [y for _, _, y in train_b2.binary(pairs)] == [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.37]


def test_the_trainer_reads_its_group_from_the_job_config(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    config = tmp_path / "config.json"
    config.write_text(json.dumps({"group": "c2b-pilot", "stop_hours": 11}), encoding="utf-8")
    monkeypatch.setenv("LUMEN_CONFIG", str(config))
    assert train_b2.settings() == {"group": "c2b-pilot", "stop_hours": 11}
    monkeypatch.delenv("LUMEN_CONFIG")
    assert train_b2.settings() == {}


@pytest.mark.parametrize(
    ("name", "kernel"), [("btm-c2b-base-s0", "lumen-btm-c2b-pilot"), ("btm-c2b-base-s1", "lumen-btm-c2b-pilot")]
)
def test_fetch_finds_the_c2b_pilot(name: str, kernel: str) -> None:
    assert fetch_checkpoint.kernel_of(name) == kernel


def test_fetch_refuses_the_c2b_teacher_until_a_kernel_is_named() -> None:
    with pytest.raises(SystemExit):
        fetch_checkpoint.kernel_of("btm-c2b-teacher-s0")


SIZES = {
    "AggreFact-CNN": 459,
    "AggreFact-XSum": 777,
    "ClaimVerify": 1093,
    "ExpertQA": 3773,
    "FactCheck-GPT": 1537,
    "Lfqa": 2029,
    "RAGTruth": 15340,
    "Reveal": 1656,
    "TofuEval-MediaS": 1800,
    "TofuEval-MeetB": 1607,
    "Wice": 349,
}


def drawn() -> tuple[dict[str, Any], dict[str, list[int]], list[dict[str, Any]]]:
    labels = {k: [int(i % 7 < 5) for i in range(n)] for k, n in SIZES.items()}
    items = [json.loads(line) for line in draw_c2b.ITEMS.read_text(encoding="utf-8").splitlines()]
    return draw_c2b.sets(labels, items), labels, items


def test_c2b_fresh_claims_were_never_in_a_read_draw_nor_in_the_decido_check() -> None:
    sets, labels, _ = drawn()
    skip = draw_c2b.decido(SIZES)
    assert sum(map(len, skip.values())) == 300
    for name in draw_c2b.FRESH:
        order = list(range(SIZES[name]))
        random.Random(0).shuffle(order)
        read = set(order[:1000])
        chosen = [i for i, _ in sets["measure"][name]]
        assert not read & set(chosen) and not skip[name] & set(chosen)
        assert all(labels[name][i] == y for i, y in sets["measure"][name])
        for value in (0, 1):
            count = sum(y == value for _, y in sets["measure"][name])
            pool = [i for i in order[1000:] if i not in skip[name] and labels[name][i] == value]
            assert count == min(400, len(pool))


def test_c2b_sets_split_the_c2_draw_as_preregistered() -> None:
    sets, _, items = drawn()
    fit = {(s, i) for s, pairs in sets["fit"].items() for i, _ in pairs}
    measure = {(s, i) for s, pairs in sets["measure"].items() for i, _ in pairs}
    old_a = {(r["subset"], r["i"]) for r in items if not r["dev_b"] and r["subset"] in draw_c2b.OLD_DEV_A}
    assert len(fit) == 8035 and len(old_a) == 1550
    assert old_a <= measure and not fit & measure
    assert fit | old_a == {(r["subset"], r["i"]) for r in items}
    assert {(r["subset"], r["i"]) for r in items if r["dev_b"]} <= fit


def test_score_b2_fits_on_the_fit_set_and_holds_the_measure_set() -> None:
    sets = {"fit": {"A": [[0, 1], [1, 0]]}, "measure": {"A": [[2, 1], [3, 0]]}}
    keys = [("A", 0), ("A", 1), ("A", 2), ("A", 3)]
    fit, hold = score_b2.masks(keys, sets, "measure")
    assert fit.tolist() == [True, True, False, False] and hold.tolist() == [False, False, True, True]
    with pytest.raises(SystemExit, match="inconclusive"):
        score_b2.masks(keys[:3], sets, "measure")


def test_the_scorer_takes_only_the_listed_claims_and_checks_their_labels(tmp_path: Path) -> None:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "aggrefact"))
    import run

    rows = [{"label": y} for y in (1, 0, 1, 0, 1)]
    path = tmp_path / "sets.json"
    path.write_text(json.dumps({"fit": {"A": [[4, 1], [0, 1]]}, "measure": {"A": [[1, 0]], "B": [[3, 0]]}}), "utf-8")
    assert run.listed(rows, "A", f"{path}:fit") == [0, 4]
    assert run.listed(rows, "A", f"{path}:fit,measure") == [0, 1, 4]
    assert run.listed(rows, "C", f"{path}:measure") == []
    path.write_text(json.dumps({"fit": {"A": [[2, 0]]}}), "utf-8")
    with pytest.raises(SystemExit, match="differ"):
        run.listed(rows, "A", f"{path}:fit")
