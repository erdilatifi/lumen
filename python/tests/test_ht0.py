import importlib.util
import json
import os
import subprocess
import sys
from pathlib import Path
from types import ModuleType
from typing import Any

import pytest

HARNESS = Path(__file__).resolve().parents[2] / "benchmarks" / "tiers" / "ht0.py"


def load() -> ModuleType:
    spec = importlib.util.spec_from_file_location("ht0", HARNESS)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules["ht0"] = module
    spec.loader.exec_module(module)
    return module


ht0 = load()
needs_binary = pytest.mark.skipif(
    not ht0.binary().exists() and not os.environ.get("LUMEN_BIN"), reason="lumen is not built"
)


def test_timing_and_identity_fields_are_stripped() -> None:
    noisy = {
        "a": 1,
        "elapsed_ms": 3,
        "timings": {"x": 1},
        "trace_id": "t",
        "hits": [{"id": "1", "rank_ms": 2, "score": 0.5}],
    }
    quiet = {"a": 1, "hits": [{"score": 0.5}]}
    assert ht0.strip(noisy) == quiet
    assert ht0.digest(noisy) == ht0.digest(quiet)
    assert ht0.digest({"score": 0.5}) != ht0.digest({"score": 0.25})


def test_reference_is_well_formed() -> None:
    reference = ht0.load_reference()
    assert reference["format"] == ht0.FORMAT
    assert reference["strip_keys"] == list(ht0.STRIP_KEYS)
    assert reference["entries"]
    assert all(len(v) == 64 for v in reference["entries"].values())


def test_strip_keeps_everything_that_orders_or_scores_a_hit() -> None:
    hit = {
        "pk": 3,
        "chunk": {"id": "3", "document_id": "d", "text": "t", "start": 0, "end": 4, "ordinal": 0},
        "dense_rank": 0,
        "dense_score": 0.2,
        "fused_rank": 1,
        "fused_score": 0.1,
        "rank": 1,
        "created_at": 5,
        "rank_ms": 4,
    }
    assert ht0.strip(hit) == {
        "pk": 3,
        "chunk": {"text": "t", "start": 0, "end": 4, "ordinal": 0},
        "dense_rank": 0,
        "dense_score": 0.2,
        "fused_rank": 1,
        "fused_score": 0.1,
        "rank": 1,
    }


def test_a_reference_entry_that_is_not_produced_is_a_failure() -> None:
    reference = {"entries": {"a": "1", "b": "2"}}
    assert ht0.compare(reference, {"a": "1", "b": "2"}) == []
    assert ht0.compare(reference, {"a": "1"}) == ["b: not produced"]
    assert ht0.compare(reference, {"a": "1"}, partial=True) == []
    assert ht0.compare(reference, {"a": "9", "b": "2"}) == ["a: 9 != 1"]


def test_append_only_allows_new_entries_and_refuses_edits_and_removals() -> None:
    old = {
        "format": ht0.FORMAT,
        "reference_commit": "c",
        "strip_keys": [],
        "strip_suffixes": [],
        "commits": {"a": "c", "b": "c"},
        "entries": {"a": "1", "b": "2"},
    }
    grown = {**old, "commits": {**old["commits"], "c": "d"}, "entries": {"a": "1", "b": "2", "c": "3"}}
    assert ht0.append_only(old, grown) == []
    changed = {**old, "entries": {"a": "9", "b": "2"}}
    assert ht0.append_only(old, changed) == ["entries a changed"]
    removed = {**old, "entries": {"a": "1"}}
    assert ht0.append_only(old, removed) == ["entries b removed"]
    moved = {**old, "commits": {"a": "x", "b": "c"}}
    assert ht0.append_only(old, moved) == ["commits a changed"]
    assert ht0.append_only(old, {**old, "reference_commit": "d"}) == ["reference_commit changed"]
    assert ht0.append_only(old, {**old, "strip_keys": ["id"]}) == ["strip_keys changed"]


def git(root: Path, *args: str) -> None:
    subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args],
        cwd=root,
        check=True,
        capture_output=True,
    )


def test_append_only_check_reads_the_base_ref(tmp_path: Path) -> None:
    path = tmp_path / "benchmarks" / "tiers" / "lite-reference.json"
    path.parent.mkdir(parents=True)
    first = {
        "format": ht0.FORMAT,
        "reference_commit": "c",
        "strip_keys": [],
        "strip_suffixes": [],
        "commits": {"a": "c"},
        "entries": {"a": "1"},
    }
    git(tmp_path, "init", "-q", "-b", "main")
    git(tmp_path, "commit", "-q", "--allow-empty", "-m", "empty")
    assert ht0.check_append_only("main", tmp_path, path) == []
    path.write_text(json.dumps(first), encoding="utf-8")
    git(tmp_path, "add", ".")
    git(tmp_path, "commit", "-q", "-m", "first")
    grown = {**first, "commits": {"a": "c", "b": "d"}, "entries": {"a": "1", "b": "2"}}
    path.write_text(json.dumps(grown), encoding="utf-8")
    assert ht0.check_append_only("main", tmp_path, path) == []
    path.write_text(json.dumps({**first, "entries": {"a": "2"}}), encoding="utf-8")
    assert ht0.check_append_only("main", tmp_path, path) == ["entries a changed"]
    assert ht0.check_append_only("origin/main", tmp_path, path) == ["origin/main is not a commit here"]


def test_the_ci_workflow_runs_the_check_on_pull_requests_and_pushes() -> None:
    workflow = (Path(HARNESS).parents[2] / ".github" / "workflows" / "tiers-linux.yml").read_text(encoding="utf-8")
    assert 'append-only "origin/${{ github.base_ref }}"' in workflow
    assert "append-only ${{ github.event.before }}" in workflow


def test_the_reference_covers_every_surface_the_layer_touches() -> None:
    entries = ht0.load_reference()["entries"]
    for surface in ("ingest", "query-full-0", "ask-0", "ask-answered-extractive", "ask-answered-mock"):
        assert f"tier-layer/{surface}" in entries
    for surface in ("verify-exact", "verify-lexical", "settings", "doctor"):
        assert f"tier-layer/{surface}" in entries
    assert ht0.load_reference()["commits"].keys() == entries.keys()


LATER = {
    "learning.display": "LUMEN_LEARNING_DISPLAY",
    "learning.check_again": "LUMEN_LEARNING_CHECK_AGAIN",
    "learning.catch_up": "LUMEN_LEARNING_CATCH_UP",
    "learning.project_ranking": "LUMEN_LEARNING_PROJECT_RANKING",
}
later_settings = pytest.mark.parametrize("key", sorted(LATER))
SHOWN: dict[str, Any] = {
    "file": None,
    "keys": [{"key": "host", "variable": "LUMEN_HOST", "value": None, "source": "default"}],
    "secrets": [],
}


def at_default(key: str) -> dict[str, Any]:
    return {"key": key, "variable": LATER[key], "value": None, "source": "default"}


def with_row(row: dict[str, Any]) -> dict[str, Any]:
    return {**SHOWN, "keys": [*SHOWN["keys"], row]}


@later_settings
def test_a_later_setting_is_left_out_only_at_its_default(key: str) -> None:
    plain = ht0.settings_digest(SHOWN)
    row = at_default(key)
    assert ht0.settings_digest(with_row(row)) == plain
    for change in ({"value": "true"}, {"value": "false"}, {"source": "env"}, {"value": "true", "source": "env"}):
        assert ht0.settings_digest(with_row({**row, **change})) != plain


@later_settings
def test_no_other_setting_is_left_out_at_its_default(key: str) -> None:
    plain = ht0.settings_digest(SHOWN)
    row = at_default(key)
    assert ht0.settings_digest({**SHOWN, "keys": []}) != plain
    assert ht0.settings_digest(with_row({**row, "key": "learning.explore"})) != plain
    assert ht0.settings_digest(with_row({**row, "variable": "LUMEN_LEARNING_EXPLORE"})) != plain


def test_only_the_known_later_settings_are_left_out() -> None:
    assert list(ht0.LATER_DEFAULTS) == [at_default(key) for key in LATER]


@needs_binary
@later_settings
def test_a_later_setting_is_off_by_default_and_a_change_shows(key: str, tmp_path: Path) -> None:
    def shown(env: dict[str, str | None]) -> dict[str, Any]:
        report: dict[str, Any] = json.loads(ht0.run(["config", "show", "--json"], tmp_path, env))
        return report

    default = shown({})
    assert [row for row in default["keys"] if row["key"] == key] == [at_default(key)]
    changed = shown({LATER[key]: "true"})
    assert ht0.settings_digest(changed) != ht0.settings_digest(default)


@needs_binary
def test_lite_outputs_match_the_reference() -> None:
    assert ht0.compare(ht0.load_reference(), ht0.outputs()) == []


VARIANTS: dict[str, dict[str, Any]] = {
    "accel-none-env": {"env_extra": {"LUMEN_ACCEL": "none"}},
    "accel-cuda-env": {"env_extra": {"LUMEN_ACCEL": "cuda"}},
    "accel-none-flag": {"env_extra": {}, "prefix": ("--accel", "none")},
    "profile-flag": {"env_extra": {"LUMEN_PROFILE": None}, "prefix": ("--profile", "lite"), "surfaces": False},
    "profile-toml": {
        "env_extra": {"LUMEN_PROFILE": None},
        "toml": 'profile = "lite"\naccel = "cuda"\n',
        "surfaces": False,
    },
}


@needs_binary
@pytest.mark.parametrize("name", sorted(VARIANTS))
def test_every_lite_resolution_path_matches_the_reference(name: str) -> None:
    current = ht0.outputs(**VARIANTS[name])
    assert ht0.compare(ht0.load_reference(), current, partial=True) == []
    assert len(current) >= 12
