from pathlib import Path
from typing import Any

import pytest

from lumen_lab import record


def base() -> dict[str, Any]:
    return {f: {"value": f} for f in record.FACTORS} | {"run": "a", "created_at": "t"}


def test_guard_allows_only_the_factor_under_test() -> None:
    a, b = base(), base() | {"run": "b", "created_at": "u", "config": {"value": "other"}}
    record.guard(a, b, "config")
    assert record.differences(a, b) == ["config"]
    with pytest.raises(record.Mismatch, match="commit"):
        record.guard(a, b | {"commit": "x"}, "config")


def test_a_model_comparison_allows_the_models_and_the_relevance_threshold_to_change() -> None:
    def run(model: str, minimum: float, budget: int) -> dict[str, Any]:
        pipeline = {
            "name": model,
            "embedder": model,
            "rerank": {"model": model, "top_n": 10},
            "verify": {"relevance_min": minimum},
            "pack": budget,
        }
        return base() | {"models": {"value": model}, "config": {"pipeline": pipeline}}

    record.guard(run("a", 0.05, 2000), run("b", 0.3, 2000), "models")
    with pytest.raises(record.Mismatch, match="config"):
        record.guard(run("a", 0.05, 2000), run("b", 0.3, 1000), "models")
    with pytest.raises(record.Mismatch, match="config"):
        record.guard(run("a", 0.05, 2000), run("b", 0.3, 2000), "commit")


def test_dataset_hash_separates_questions_from_gold() -> None:
    cases = [{"id": "c1", "question": "q", "gold_spans": [{"document_id": "d", "start": 0, "end": 3}]}]
    moved = [{**cases[0], "gold_spans": [{"document_id": "d", "start": 1, "end": 3}]}]
    q1, g1 = record.dataset(cases)
    q2, g2 = record.dataset(moved)
    assert q1 == q2
    assert g1 != g2


def test_model_hashes_are_cached_by_size_and_mtime(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("LUMEN_MODELS_DIR", str(tmp_path / "models"))
    model = tmp_path / "models" / "m" / "model.onnx"
    model.parent.mkdir(parents=True)
    model.write_bytes(b"weights")
    cache = tmp_path / "hashes.json"
    first = record.model_hashes(["m", "absent"], cache)
    assert first["absent"] == "missing"
    assert first["m"] == record.file_hash(model)
    assert record.model_hashes(["m"], cache) == {"m": first["m"]}


def test_paired_rows_use_shared_cases_and_nested_fields() -> None:
    before = [{"case_id": f"c{i}", "correct": False, "timings": {"engine_ms": 10.0}} for i in range(30)]
    after = [{"case_id": f"c{i}", "correct": i % 2 == 0, "timings": {"engine_ms": 8.0}} for i in range(1, 31)]
    found = dict(record.paired_rows(before, after, ["correct", "timings.engine_ms"]))
    assert found["correct"].delta.n == 29
    assert found["timings.engine_ms"].delta.mean == pytest.approx(-2.0)
