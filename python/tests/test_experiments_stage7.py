import importlib
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[2]
LOG = ROOT / "benchmarks" / "experiments.jsonl"
WORKFLOWS = ROOT / ".github" / "workflows"


def pending(pr: str) -> pytest.MarkDecorator:
    return pytest.mark.xfail(
        strict=True,
        reason=f"Stage 7 PR {pr} is not built yet; that PR removes this marker",
    )


PR71 = pending("7.1")
PR72 = pending("7.2")
PR73 = pending("7.3")


def ex() -> Any:
    return importlib.import_module("lumen_lab.experiments")


FIELD_ORDER = (
    "id",
    "date",
    "subsystem",
    "failure",
    "root_cause",
    "hypothesis",
    "expected",
    "change",
    "config",
    "code",
    "data",
    "model",
    "seeds",
    "budget",
    "prereg",
    "holdout",
    "regression",
    "result_files",
    "outcome",
    "effect",
    "interval",
    "side_effects",
    "reason",
    "approver",
    "next",
)

SHA = "a" * 64
OTHER_SHA = "b" * 64


def row(**over: Any) -> dict[str, Any]:
    base: dict[str, Any] = {k: None for k in FIELD_ORDER}
    base.update(
        id="E0001",
        date="2026-12-08",
        subsystem="checker",
        prereg="docs/prereg/a.md",
        result_files=["benchmarks/results/a.md"],
        outcome="rejected",
        reason="bar missed",
    )
    base.update(over)
    return base


def promoted(**over: Any) -> dict[str, Any]:
    values: dict[str, Any] = {
        "outcome": "promoted",
        "holdout": "benchmarks/results/holdout.md",
        "regression": "benchmarks/results/regression.md",
        "approver": "Erdi Latifi",
    }
    values.update(over)
    return row(**values)


def line(r: dict[str, Any]) -> str:
    return json.dumps(r, ensure_ascii=False)


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    for p in (
        "docs/prereg/a.md",
        "docs/prereg/b.md",
        "benchmarks/results/a.md",
        "benchmarks/results/holdout.md",
        "benchmarks/results/regression.md",
    ):
        f = tmp_path / p
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text("x\n", encoding="utf-8")
    return tmp_path


def write_log(repo: Path, rows: list[dict[str, Any]]) -> Path:
    path = repo / "benchmarks" / "experiments.jsonl"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(line(r) + "\n" for r in rows), encoding="utf-8")
    return path


def write_config(repo: Path, name: str = "config.json", **over: Any) -> Path:
    obj: dict[str, Any] = {"data": "aggrefact-dev:dev-B", "model": "nli-deberta-v3-xsmall", "lr": 0.001}
    obj.update(over)
    path = repo / name
    path.write_text(json.dumps(obj), encoding="utf-8")
    return path


def git(repo: Path, *args: str) -> str:
    out = subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", *args],
        cwd=repo,
        check=True,
        capture_output=True,
        text=True,
    )
    return out.stdout.strip()


def commit_all(repo: Path, message: str) -> str:
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", message)
    return git(repo, "rev-parse", "HEAD")


def test_constants_match_the_design() -> None:
    m = ex()
    assert m.OUTCOMES == ("promoted", "rejected", "inconclusive", "not_run")
    assert m.SUBSYSTEMS == (
        "calibration",
        "retrieval",
        "alignment",
        "decomposition",
        "checker",
        "abstention",
        "recipe",
        "drift",
        "redaction",
        "repair",
        "labels",
    )
    assert m.SUBSYSTEMS[:5] == m.ROUTED
    assert m.FIELDS == FIELD_ORDER
    assert m.DEFAULT_FILE == LOG


def test_routed_subsystems_are_the_rust_routing_targets() -> None:
    source = (ROOT / "crates" / "lumen-stats" / "src" / "memory.rs").read_text(encoding="utf-8")
    body = re.search(r"pub enum Target \{([^}]*)\}", source)
    assert body is not None
    variants = re.findall(r"\b([A-Z][A-Za-z]*)\b", body.group(1))
    snake = {re.sub(r"(?<!^)([A-Z])", r"_\1", v).lower() for v in variants}
    assert snake == set(ex().ROUTED)


def test_a_valid_row_parses_to_the_same_values() -> None:
    r = row(
        config={"path": "c.json", "sha256": SHA},
        code="7fe9912",
        seeds=[0, 1, 2],
        effect={"metric": "BAcc difference", "value": -2.62},
        interval=[-3.0, -2.0],
    )
    assert ex().parse_row(line(r), 1) == r


BAD_ROWS: list[tuple[str, dict[str, Any]]] = [
    ("bad id", {"id": "E1"}),
    ("lower id", {"id": "e0001"}),
    ("bad date", {"date": "2026-02-30"}),
    ("date format", {"date": "08-12-2026"}),
    ("subsystem", {"subsystem": "combiner"}),
    ("outcome", {"outcome": "passed"}),
    ("code", {"code": "XYZ123"}),
    ("short code", {"code": "abc12"}),
    ("config hash", {"config": {"path": None, "sha256": "abc"}}),
    ("config keys", {"config": {"sha256": SHA}}),
    ("multi-line", {"failure": "one\ntwo"}),
    ("long string", {"hypothesis": "x" * 401}),
    ("empty reason", {"reason": ""}),
    ("null reason", {"reason": None}),
    ("interval without effect", {"interval": [0.0, 1.0]}),
    ("interval order", {"effect": {"metric": "m", "value": 1.0}, "interval": [2.0, 1.0]}),
    ("interval length", {"effect": {"metric": "m", "value": 1.0}, "interval": [1.0]}),
    ("effect keys", {"effect": {"value": 1.0}}),
    ("empty seeds", {"seeds": []}),
    ("seed type", {"seeds": ["0"]}),
    ("result_files null", {"result_files": None}),
    ("rejected with no result", {"result_files": []}),
    ("not_run with effect", {"outcome": "not_run", "result_files": [], "effect": {"metric": "m", "value": 0.0}}),
    ("no citation", {"outcome": "inconclusive", "prereg": None, "result_files": []}),
]


@pytest.mark.parametrize(("name", "over"), BAD_ROWS, ids=[n for n, _ in BAD_ROWS])
def test_bad_rows_are_refused(name: str, over: dict[str, Any]) -> None:
    with pytest.raises(ex().ExperimentError):
        ex().parse_row(line(row(**over)), 3)


def test_extra_missing_and_non_finite_values_are_refused() -> None:
    m = ex()
    extra = row()
    extra["source"] = "x"
    missing = row()
    del missing["next"]
    for r in (extra, missing):
        with pytest.raises(m.ExperimentError):
            m.parse_row(line(r))
    nan = line(row(effect={"metric": "m", "value": 0.0})).replace('"value": 0.0', '"value": NaN')
    with pytest.raises(m.ExperimentError):
        m.parse_row(nan)
    with pytest.raises(m.ExperimentError):
        m.parse_row("{not json")


def test_the_error_names_the_line() -> None:
    with pytest.raises(ex().ExperimentError) as error:
        ex().parse_row(line(row(outcome="passed")), 7)
    assert error.value.line == 7
    assert error.value.field == "outcome"


def test_load_refuses_duplicate_and_descending_ids(repo: Path) -> None:
    m = ex()
    for ids in (["E0001", "E0001"], ["E0002", "E0001"]):
        path = write_log(repo, [row(id=i) for i in ids])
        with pytest.raises(m.ExperimentError):
            m.load(path)
    path = write_log(repo, [row(id="E0001"), row(id="E0003")])
    assert [r["id"] for r in m.load(path)] == ["E0001", "E0003"]


def test_an_empty_log_is_valid_and_a_missing_one_is_not(repo: Path) -> None:
    m = ex()
    assert m.load(write_log(repo, [])) == []
    with pytest.raises(m.ExperimentError):
        m.load(repo / "nope.jsonl")


def test_validate_names_missing_and_unsafe_paths(repo: Path) -> None:
    m = ex()
    assert m.validate([row()], repo) == []
    for bad in ("benchmarks/results/missing.md", "../outside.md", "/abs.md", "benchmarks\\results\\a.md"):
        errors = m.validate([row(result_files=[bad])], repo)
        assert len(errors) == 1
        assert errors[0].startswith("E0001:")
    assert m.validate([row(prereg="docs/prereg/missing.md")], repo)


@pytest.mark.parametrize("field", ["prereg", "holdout", "regression"])
def test_a_promotion_needs_prereg_holdout_and_regression(repo: Path, field: str) -> None:
    m = ex()
    assert m.validate([promoted()], repo) == []
    assert m.validate([promoted(**{field: None})], repo)


@pytest.mark.parametrize("approver", [None, "", "Claude", "github-actions[bot]", "CI", "automated"])
def test_a_promotion_needs_a_named_human_approver(repo: Path, approver: str | None) -> None:
    assert ex().validate([promoted(approver=approver)], repo)


def test_inconclusive_is_a_valid_end_state(repo: Path) -> None:
    m = ex()
    r = row(outcome="inconclusive", result_files=[], reason="tie by construction")
    assert m.parse_row(line(r)) == r
    assert m.validate([r], repo) == []


def test_the_log_is_append_only() -> None:
    m = ex()
    a, b = line(row(id="E0001")), line(row(id="E0002"))
    m.check_append_only("", "")
    m.check_append_only("", a + "\n")
    m.check_append_only(a + "\n", a + "\n" + b + "\n")
    for old, new in (
        (a + "\n", line(row(id="E0001", reason="changed")) + "\n"),
        (a + "\n" + b + "\n", a + "\n"),
        (a + "\n", b + "\n" + a + "\n"),
        (a + "\n", a + "\n" + b),
    ):
        with pytest.raises(m.ExperimentError):
            m.check_append_only(old, new)


def test_the_fingerprint_ignores_key_order_and_whitespace(tmp_path: Path) -> None:
    m = ex()
    one = tmp_path / "one.json"
    two = tmp_path / "two.json"
    one.write_text('{"data": "d", "model": "m", "lr": 1}', encoding="utf-8")
    two.write_text('{\n  "lr": 1,\n  "model": "m",\n  "data": "d"\n}\n', encoding="utf-8")
    assert m.fingerprint(one) == m.fingerprint(two)
    fp = m.fingerprint(one)
    assert (fp.data, fp.model) == ("d", "m")
    assert re.fullmatch(r"[0-9a-f]{64}", fp.sha256)
    two.write_text('{"data": "d", "model": "m", "lr": 2}', encoding="utf-8")
    assert m.fingerprint(two).sha256 != fp.sha256


@pytest.mark.parametrize(
    "text", ["[1, 2]", "{not json", '{"model": "m"}', '{"data": "d"}', '{"data": 1, "model": "m"}']
)
def test_a_bad_config_is_refused(tmp_path: Path, text: str) -> None:
    path = tmp_path / "c.json"
    path.write_text(text, encoding="utf-8")
    with pytest.raises(ex().ExperimentError):
        ex().fingerprint(path)
    with pytest.raises(ex().ExperimentError):
        ex().fingerprint(tmp_path / "missing.json")


def test_a_repeat_needs_the_same_subsystem_config_data_and_model() -> None:
    m = ex()
    fp = m.Fingerprint(sha256=SHA, data="d", model="m")
    same = {"config": {"path": "c.json", "sha256": SHA}, "data": "d", "model": "m"}
    rows = [row(id="E0001", **same), row(id="E0002", **same)]
    assert m.find_repeat(rows, "checker", fp)["id"] == "E0002"
    assert m.find_repeat(rows, "calibration", fp) is None
    for other in (
        {"config": {"path": "c.json", "sha256": OTHER_SHA}},
        {"data": "d2"},
        {"model": "m2"},
        {"config": None},
        {"outcome": "inconclusive"},
        {"outcome": "not_run", "result_files": []},
    ):
        changed = {**same, **other}
        assert m.find_repeat([row(**changed)], "checker", fp) is None


def test_near_repeats_warn_on_unknown_config_and_other_outcomes() -> None:
    m = ex()
    fp = m.Fingerprint(sha256=SHA, data="d", model="m")
    unknown = row(id="E0001", data="d", model="m")
    tie = row(id="E0002", outcome="inconclusive", data="d", model="m", config={"path": None, "sha256": SHA})
    elsewhere = row(id="E0003", data="d", model="other")
    assert [r["id"] for r in m.near_repeats([unknown, tie, elsewhere], "checker", fp)] == ["E0001", "E0002"]


def test_a_draft_row_is_valid_and_takes_the_next_id() -> None:
    m = ex()
    fp = m.Fingerprint(sha256=SHA, data="d", model="m")
    draft = m.draft_row([row(id="E0004")], "drift", fp, "cfg/run.json", "3c6963d", "2026-12-21")
    assert m.parse_row(line(draft)) == draft
    assert draft["id"] == "E0005"
    assert draft["outcome"] == "not_run"
    assert draft["config"] == {"path": "cfg/run.json", "sha256": SHA}
    assert (draft["subsystem"], draft["data"], draft["model"], draft["code"]) == ("drift", "d", "m", "3c6963d")
    assert draft["result_files"] == []
    assert m.draft_row([], "drift", fp, "c.json", None, "2026-12-21")["id"] == "E0001"


def check_args(repo: Path, log: Path, config: Path, *more: str) -> list[str]:
    return [
        "check",
        "--subsystem",
        "checker",
        "--config",
        str(config),
        "--file",
        str(log),
        "--root",
        str(repo),
        "--code",
        "3c6963d",
        "--date",
        "2026-12-21",
        *more,
    ]


def test_check_passes_prints_the_draft_and_never_writes_the_log(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    m = ex()
    log = write_log(repo, [row()])
    before = log.read_bytes()
    out = repo / "draft.json"
    assert m.main(check_args(repo, log, write_config(repo), "--out", str(out))) == 0
    printed = capsys.readouterr().out.strip().splitlines()
    assert len(printed) == 1
    draft = json.loads(printed[0])
    assert draft["id"] == "E0002"
    assert json.loads(out.read_text(encoding="utf-8")) == draft
    assert out.read_text(encoding="utf-8").endswith("\n")
    assert log.read_bytes() == before


def test_check_blocks_a_rejected_repeat(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    m = ex()
    config = write_config(repo)
    fp = m.fingerprint(config)
    rejected = row(config={"path": "config.json", "sha256": fp.sha256}, data=fp.data, model=fp.model)
    log = write_log(repo, [rejected])
    assert m.main(check_args(repo, log, config)) == 1
    captured = capsys.readouterr()
    assert captured.out == ""
    assert "blocked: E0001" in captured.err
    assert json.loads(captured.err.strip().splitlines()[-1]) == rejected


def test_check_warns_but_passes_on_a_near_repeat(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    m = ex()
    config = write_config(repo)
    fp = m.fingerprint(config)
    log = write_log(repo, [row(data=fp.data, model=fp.model)])
    assert m.main(check_args(repo, log, config)) == 0
    assert "possible repeat: E0001 (rejected)" in capsys.readouterr().err


def test_check_input_errors_exit_2(repo: Path) -> None:
    m = ex()
    log = write_log(repo, [row()])
    config = write_config(repo)
    assert m.main(check_args(repo, log, repo / "missing.json")) == 2
    bad = check_args(repo, log, config)
    bad[bad.index("checker")] = "combiner"
    assert m.main(bad) == 2
    log.write_text("{broken\n", encoding="utf-8")
    assert m.main(check_args(repo, log, config)) == 2
    assert m.main(["check", "--config", str(config)]) == 2


def test_a_rerun_needs_a_tracked_addendum_that_names_the_row(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    m = ex()
    git(repo, "init", "-q")
    config = write_config(repo)
    fp = m.fingerprint(config)
    log = write_log(repo, [row(config={"path": "config.json", "sha256": fp.sha256}, data=fp.data, model=fp.model)])
    addendum = repo / "docs" / "prereg" / "rerun.md"
    addendum.write_text("Rerun of E0001 after the harness fix.\n", encoding="utf-8")
    untracked_args = check_args(repo, log, config, "--rerun-of", "E0001", "--prereg", "docs/prereg/rerun.md")
    assert m.main(untracked_args) == 1
    commit_all(repo, "addendum")
    capsys.readouterr()
    assert m.main(untracked_args) == 0
    draft = json.loads(capsys.readouterr().out.strip())
    assert draft["prereg"] == "docs/prereg/rerun.md"
    assert draft["change"] == "rerun of E0001"
    assert m.main(check_args(repo, log, config, "--rerun-of", "E0009", "--prereg", "docs/prereg/rerun.md")) == 1
    assert m.main(check_args(repo, log, config, "--rerun-of", "E0001", "--prereg", "docs/prereg/a.md")) == 1
    (repo / "docs" / "prereg" / "silent.md").write_text("no id here\n", encoding="utf-8")
    commit_all(repo, "silent")
    assert m.main(check_args(repo, log, config, "--rerun-of", "E0001", "--prereg", "docs/prereg/silent.md")) == 1


def test_validate_cli_exit_codes(repo: Path) -> None:
    m = ex()
    log = write_log(repo, [row()])
    assert m.main(["validate", "--file", str(log), "--root", str(repo)]) == 0
    write_log(repo, [row(result_files=["benchmarks/results/missing.md"])])
    assert m.main(["validate", "--file", str(log), "--root", str(repo)]) == 1
    assert m.main(["validate", "--file", str(repo / "none.jsonl"), "--root", str(repo)]) == 2


def test_lumen_lab_has_the_experiments_command(repo: Path) -> None:
    log = write_log(repo, [row()])
    done = subprocess.run(
        [sys.executable, "-m", "lumen_lab.cli", "experiments", "validate", "--file", str(log), "--root", str(repo)],
        cwd=ROOT / "python",
        capture_output=True,
        text=True,
    )
    assert done.returncode == 0, done.stderr


def test_lumen_lab_experiments_ignores_a_global_option_named_experiments(repo: Path) -> None:
    log = write_log(repo, [row()])
    command = ["--url", "experiments", "experiments", "validate", "--file", str(log), "--root", str(repo)]
    done = subprocess.run(
        [sys.executable, "-m", "lumen_lab.cli", *command],
        cwd=ROOT / "python",
        capture_output=True,
        text=True,
    )
    assert done.returncode == 0, done.stderr
    assert done.stdout.strip() == "valid: 1 rows"


def test_the_committed_log_is_valid() -> None:
    m = ex()
    assert m.validate(m.load(LOG), ROOT) == []


RESULTS = ("benchmarks/results/holdout.md", "benchmarks/results/regression.md", "benchmarks/results/a.md")


def history(repo: Path) -> str:
    git(repo, "init", "-q")
    write_log(repo, [])
    return commit_all(repo, "base")


def staged_history(repo: Path) -> str:
    git(repo, "init", "-q")
    for p in RESULTS:
        (repo / p).unlink()
    write_log(repo, [])
    base = commit_all(repo, "prereg")
    for p in RESULTS:
        (repo / p).write_text("result\n", encoding="utf-8")
    commit_all(repo, "results")
    return base


def test_a_promotion_commit_may_not_change_an_evaluation_file(repo: Path) -> None:
    m = ex()
    base = staged_history(repo)
    tool = repo / "benchmarks" / "score.py"
    tool.write_text("A = 1\n", encoding="utf-8")
    commit_all(repo, "tool")
    tool.write_text("A = 2\n", encoding="utf-8")
    write_log(repo, [promoted()])
    head = commit_all(repo, "promote")
    errors = m.verify_commits(repo, base)
    assert len(errors) == 1
    assert errors[0].startswith(head[:7])


def test_the_preregistration_must_precede_the_holdout(repo: Path) -> None:
    m = ex()
    git(repo, "init", "-q")
    for p in ("docs/prereg/a.md", "benchmarks/results/holdout.md", "benchmarks/results/regression.md"):
        (repo / p).unlink()
    write_log(repo, [])
    base = commit_all(repo, "base")
    for p in RESULTS:
        (repo / p).write_text("result\n", encoding="utf-8")
    commit_all(repo, "results")
    (repo / "docs" / "prereg" / "a.md").write_text("prereg\n", encoding="utf-8")
    commit_all(repo, "late prereg")
    write_log(repo, [promoted()])
    commit_all(repo, "promote")
    assert m.verify_commits(repo, base)


def test_a_prereg_in_the_same_commit_as_the_holdout_is_refused(repo: Path) -> None:
    m = ex()
    git(repo, "init", "-q")
    write_log(repo, [])
    base = commit_all(repo, "everything at once")
    write_log(repo, [promoted()])
    commit_all(repo, "promote")
    assert m.verify_commits(repo, base)


def test_a_clean_promotion_passes(repo: Path) -> None:
    m = ex()
    base = staged_history(repo)
    write_log(repo, [promoted()])
    commit_all(repo, "promote")
    assert m.verify_commits(repo, base) == []
    assert m.main(["verify-commits", "--base", base, "--root", str(repo)]) == 0


def test_a_merge_commit_is_not_read_as_the_promotion_commit(repo: Path) -> None:
    m = ex()
    git(repo, "init", "-q")
    for p in RESULTS:
        (repo / p).unlink()
    write_log(repo, [])
    base = commit_all(repo, "prereg")
    git(repo, "checkout", "-q", "-b", "branch")
    for p in RESULTS:
        (repo / p).write_text("result\n", encoding="utf-8")
    commit_all(repo, "results")
    write_log(repo, [promoted()])
    commit_all(repo, "promote")
    git(repo, "checkout", "-q", "-")
    git(repo, "merge", "-q", "--no-ff", "branch", "-m", "merge")
    assert m.verify_commits(repo, base) == []


def test_an_edited_row_is_refused_across_commits(repo: Path) -> None:
    m = ex()
    base = history(repo)
    write_log(repo, [row()])
    commit_all(repo, "add")
    write_log(repo, [row(reason="rewritten")])
    commit_all(repo, "edit")
    errors = m.verify_commits(repo, base)
    assert len(errors) == 1
    assert m.main(["verify-commits", "--base", base, "--root", str(repo)]) == 1
    assert m.main(["verify-commits", "--base", "no-such-rev", "--root", str(repo)]) == 2


def merge_with_log(repo: Path, branch_rows: list[dict[str, Any]], merged_rows: list[dict[str, Any]]) -> str:
    git(repo, "checkout", "-q", "-b", "branch")
    write_log(repo, branch_rows)
    (repo / "note.txt").write_text("branch\n", encoding="utf-8")
    commit_all(repo, "branch")
    git(repo, "checkout", "-q", "-")
    git(repo, "merge", "-q", "--no-ff", "--no-commit", "branch")
    write_log(repo, merged_rows)
    return commit_all(repo, "merge")


def test_a_promotion_added_by_a_merge_commit_is_refused(repo: Path) -> None:
    m = ex()
    base = staged_history(repo)
    merge = merge_with_log(repo, [], [promoted()])
    errors = m.verify_commits(repo, base)
    assert len(errors) == 1
    assert errors[0].startswith(f"{merge[:7]}: E0001 ")


def test_a_row_that_a_merge_turns_into_a_promotion_is_refused(repo: Path) -> None:
    m = ex()
    base = staged_history(repo)
    merge = merge_with_log(repo, [row()], [promoted()])
    errors = m.verify_commits(repo, base)
    assert len(errors) == 1
    assert errors[0].startswith(f"{merge[:7]}: E0001 ")


def test_an_edit_hidden_in_a_merge_commit_is_refused(repo: Path) -> None:
    m = ex()
    git(repo, "init", "-q")
    write_log(repo, [row()])
    base = commit_all(repo, "base")
    merge = merge_with_log(repo, [row()], [row(reason="rewritten")])
    errors = m.verify_commits(repo, base)
    assert len(errors) == 1
    assert errors[0].startswith(merge[:7])


BACKFILL: list[tuple[str, str | None, str | None, tuple[str, ...]]] = [
    ("checker", "rejected", None, ("benchmarks/results/aggrefact-2026-12-08-stage1-absence.md",)),
    ("checker", "rejected", None, ("benchmarks/results/aggrefact-2026-12-08-stage2-cover.md",)),
    ("checker", "rejected", None, ("benchmarks/results/aggrefact-2026-12-08-stage3-atoms.md",)),
    (
        "checker",
        "rejected",
        "docs/prereg/2026-12-08-grounding-s5-combiner.md",
        ("benchmarks/results/aggrefact-2026-12-08-stage5-combiner.md",),
    ),
    (
        "checker",
        "rejected",
        "docs/prereg/2026-12-08-grounding-s5-combiner.md",
        (
            "benchmarks/results/aggrefact-2026-12-08-stage5-override.md",
            "docs/adr/0020-grounding-combiner-not-shipped.md",
        ),
    ),
    (
        "abstention",
        "rejected",
        "docs/prereg/2026-12-08-grounding-s6-abstention.md",
        ("benchmarks/results/aggrefact-2026-12-08-stage6-test.md",),
    ),
    ("checker", "not_run", "docs/prereg/2026-12-08-grounding-s7-cascade.md", ()),
    (
        "checker",
        "rejected",
        "docs/prereg/2026-12-10-grounding-s8-variant-b.md",
        ("benchmarks/results/aggrefact-2026-12-14-s8-variant-b.md",),
    ),
    (
        "checker",
        "rejected",
        "docs/prereg/2026-12-09-ship-combiner.md",
        ("benchmarks/results/aggrefact-2026-12-13-product-combiner.md",),
    ),
    (
        "checker",
        "rejected",
        "docs/prereg/2026-12-13-ship-combiner-redesign.md",
        ("benchmarks/results/aggrefact-2026-12-13-product-combiner-redesign.md",),
    ),
    (
        "checker",
        "rejected",
        "docs/prereg/2026-12-13-beat-the-market.md",
        ("benchmarks/results/btm-b3-combiner-refit.md",),
    ),
    *[
        (
            "checker",
            "rejected",
            "docs/prereg/2026-12-15-learn-sim.md",
            ("benchmarks/results/learnsim/linux-s7.json",),
        )
    ]
    * 3,
    (
        "recipe",
        "rejected",
        "docs/prereg/2026-12-16-recipe-h8.md",
        ("benchmarks/results/recipe/linux-h8.json", "benchmarks/results/recipe/headroom.json"),
    ),
    ("recipe", None, "docs/prereg/2026-12-17-recipe-h8-l3.md", ()),
    (
        "calibration",
        "inconclusive",
        "docs/prereg/2026-12-16-capability-eval.md",
        ("docs/prereg/2026-12-20-capability-eval-addendum-3.md",),
    ),
    (
        "drift",
        "inconclusive",
        "docs/prereg/2026-12-16-capability-eval.md",
        ("docs/prereg/2026-12-17-capability-eval-addendum-2.md",),
    ),
    (
        "recipe",
        "inconclusive",
        "docs/prereg/2026-12-16-capability-eval.md",
        ("docs/prereg/2026-12-17-capability-eval-addendum-2.md",),
    ),
    (
        "labels",
        "inconclusive",
        "docs/prereg/2026-12-16-capability-eval.md",
        ("docs/prereg/2026-12-17-capability-eval-addendum-2.md",),
    ),
    (
        "retrieval",
        "inconclusive",
        "docs/prereg/2026-12-16-capability-eval.md",
        ("docs/prereg/2026-12-17-capability-eval-addendum-2.md",),
    ),
    (
        "checker",
        "inconclusive",
        "docs/prereg/2026-12-16-capability-eval.md",
        ("docs/prereg/2026-12-20-capability-eval-addendum-4.md",),
    ),
    (
        "checker",
        "inconclusive",
        "docs/prereg/2026-12-16-capability-eval.md",
        ("docs/prereg/2026-12-20-capability-eval-addendum-4.md",),
    ),
    (
        "checker",
        "rejected",
        "docs/prereg/2026-12-13-beat-the-market.md",
        ("benchmarks/results/btm-b2-runs.md", "benchmarks/results/btm-c2-teacher.json"),
    ),
    (
        "checker",
        "rejected",
        "docs/prereg/2026-12-13-beat-the-market.md",
        ("benchmarks/results/btm-c2-audit.md", "benchmarks/results/btm-c2-audit.json"),
    ),
]


def test_backfill_expectations_cite_files_that_exist() -> None:
    assert len(BACKFILL) == 25
    for _, _, prereg, files in BACKFILL:
        for p in (prereg, *files):
            if p is not None:
                assert (ROOT / p).is_file(), p


def test_every_backfill_row_is_present() -> None:
    rows = ex().load(LOG)
    unused = list(rows)
    for subsystem, outcome, prereg, files in BACKFILL:
        match = next(
            (
                r
                for r in unused
                if r["subsystem"] == subsystem
                and r["prereg"] == prereg
                and (outcome is None or r["outcome"] == outcome)
                and set(files) <= set(r["result_files"])
            ),
            None,
        )
        assert match is not None, (subsystem, outcome, prereg, files)
        unused.remove(match)
    assert [r["id"] for r in rows[:25]] == [f"E{i:04d}" for i in range(1, 26)]


def test_backfill_rows_hold_no_guessed_promotion_or_config() -> None:
    rows = ex().load(LOG)[:25]
    assert len(rows) == 25
    assert all(r["outcome"] != "promoted" for r in rows)
    assert all(r["config"] is None for r in rows)
    assert all(r["prereg"] or r["result_files"] for r in rows)


def test_backfill_code_and_runs_are_stated_in_the_cited_files() -> None:
    rows = ex().load(LOG)[:25]
    for r in rows:
        cited = "\n".join((ROOT / p).read_text(encoding="utf-8") for p in r["result_files"])
        for value in (r["code"], *re.findall(r"\d{11}", r["budget"] or "")):
            assert value is None or value in cited, (r["id"], value)
    teacher = rows[23]
    assert teacher["code"] == "c81c265d090c27bbaa1bcb0dad9fac9d3146d8d8"
    assert teacher["budget"] == "run 50700329918, 9585 claims"


SCORED_WORKFLOWS = (
    "adapter-linux.yml",
    "aggrefact.yml",
    "capeval-linux.yml",
    "corpus-cert.yml",
    "display-eval.yml",
    "drift-recipe.yml",
    "judge.yml",
    "learnsim-linux.yml",
    "machine-checks.yml",
    "pii-linux.yml",
    "recipe-linux.yml",
    "release-risk.yml",
    "repair-linux.yml",
    "simulated-use.yml",
    "verify-accuracy.yml",
    "verify-speed.yml",
)

EXEMPT_WORKFLOWS = {
    "ci.yml": "tests and lint, no experiment",
    "eval-gate.yml": "merge gate on pull requests, not an experiment",
    "capeval-memory.yml": "memory measurement that no preregistration judges",
    "load.yml": "load measurement that no preregistration judges",
    "e2e.yml": "end-to-end measurement and failure checks that no preregistration judges",
    "btm-b1.yml": "latency of candidate models, feeds trainmcp submit",
    "btm-b2-data.yml": "data preparation",
    "btm-b3-data.yml": "data preparation",
    "btm-resume.yml": "resumes training; the scored kernel goes through trainmcp submit",
    "tagger-linux.yml": "exports tagger candidates and measures size, memory and time, scores nothing",
    "tiers-linux.yml": "hardware tier tests on push and pull requests",
    "dco.yml": "sign-off check",
    "desktop.yml": "desktop window build and process checks, scores nothing",
    "desktop-packages.yml": "desktop installer and package build and install checks, scores nothing",
    "desktop-journey.yml": "desktop update and go-back journey on release candidates, scores nothing",
    "desktop-journey-system.yml": "one system's part of desktop-journey.yml, scores nothing",
    "docs.yml": "documentation build",
    "folder-random.yml": "random folder change checks, scores nothing",
    "image.yml": "container image build",
    "langchain.yml": "integration tests",
    "pypi.yml": "package release",
    "release-please.yml": "release automation",
    "release.yml": "release build",
    "verify-docker.yml": "container smoke test",
}


def test_every_scored_workflow_calls_the_check_and_every_other_is_exempt() -> None:
    present = {p.name for p in WORKFLOWS.glob("*.yml")}
    assert not set(SCORED_WORKFLOWS) & set(EXEMPT_WORKFLOWS)
    assert present <= set(SCORED_WORKFLOWS) | set(EXEMPT_WORKFLOWS)
    assert {"aggrefact.yml", "capeval-linux.yml", "learnsim-linux.yml", "recipe-linux.yml"} <= present
    for name in sorted(present & set(SCORED_WORKFLOWS)):
        text = (WORKFLOWS / name).read_text(encoding="utf-8")
        assert "lumen-lab experiments check" in text, name
        assert "--out" in text, name
        assert "experiment-row" in text, name
        assert "GITHUB_STEP_SUMMARY" in text, name
        assert "rerun_of" in text, name


def test_the_drift6b_suite_is_checked_as_drift_with_its_seed_set_in_the_config() -> None:
    text = (WORKFLOWS / "drift-recipe.yml").read_text(encoding="utf-8")
    options = re.search(r"options: \[all, (.+?)\]", text)
    assert options is not None
    assert set(options[1].split(", ")) - {"drift6b"} <= set(ex().SUBSYSTEMS)
    assert "SUBSYSTEMS: ${{ matrix.suite == 'drift6b' && 'drift' || matrix.suite }}" in text
    assert "matrix.suite == 'drift6b' && format('-{0}', inputs.seeds)" in text
