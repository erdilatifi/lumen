import importlib.util
import sys
from pathlib import Path
from types import ModuleType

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
needs_binary = pytest.mark.skipif(not ht0.binary().exists(), reason="lumen is not built")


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


def test_append_only_allows_new_entries_and_refuses_edits_and_removals() -> None:
    old = {
        "format": ht0.FORMAT,
        "reference_commit": "c",
        "strip_keys": [],
        "strip_suffixes": [],
        "entries": {"a": "1", "b": "2"},
    }
    grown = {**old, "entries": {"a": "1", "b": "2", "c": "3"}}
    assert ht0.append_only(old, grown) == []
    changed = {**old, "entries": {"a": "9", "b": "2"}}
    assert ht0.append_only(old, changed) == ["a changed"]
    removed = {**old, "entries": {"a": "1"}}
    assert ht0.append_only(old, removed) == ["b removed"]
    assert ht0.append_only(old, {**old, "reference_commit": "d"}) == ["reference_commit changed"]


@needs_binary
def test_lite_outputs_match_the_reference() -> None:
    assert ht0.compare(ht0.load_reference(), ht0.outputs()) == []


@needs_binary
@pytest.mark.parametrize("extra", [{"LUMEN_ACCEL": "none"}, {"LUMEN_ACCEL": "cuda"}])
def test_forced_lite_matches_with_any_accelerator_setting(extra: dict[str, str]) -> None:
    assert ht0.compare(ht0.load_reference(), ht0.outputs(extra)) == []
