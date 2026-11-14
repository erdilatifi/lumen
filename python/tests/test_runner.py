import pytest

from lumen_lab.runner import Arm, arms_for, request_options, score_case, scored, summarize


def result(sources: list[tuple[int, int]], hits: list[tuple[int, int]]) -> dict[str, object]:
    return {
        "timings": {"total_ms": 12.0},
        "signals": {"top_score": 0.8, "gap": 0.1, "coverage": None},
        "sources": [{"document_id": "d", "start": s, "end": e, "tokens": (e - s) // 4} for s, e in sources],
        "hits": [{"chunk": {"document_id": "d", "start": s, "end": e}} for s, e in hits],
    }


def test_score_case_uses_packed_sources_for_recall_and_hits_for_rank() -> None:
    case = {
        "id": "c",
        "kind": "factual",
        "split": "test",
        "gold_spans": [{"document_id": "d", "start": 100, "end": 200}],
    }
    row = score_case(case, result([(150, 250)], [(0, 50), (150, 250)]))
    assert row["recall_at_budget"] == pytest.approx(0.5)
    assert row["context_precision"] == 1.0
    assert row["mrr"] == 0.5


def test_unanswerable_cases_carry_signals_but_no_span_metrics() -> None:
    case = {"id": "u", "kind": "unanswerable", "split": "test", "gold_spans": []}
    row = score_case(case, result([(0, 10)], [(0, 10)]))
    assert "recall_at_budget" not in row and row["signals"]["top_score"] == 0.8
    metrics, intervals, p50, p95 = summarize(
        [
            row,
            score_case(
                {**case, "id": "a", "gold_spans": [{"document_id": "d", "start": 0, "end": 10}]},
                result([(0, 10)], [(0, 10)]),
            ),
        ]
    )
    assert metrics["recall_at_budget"] == 1.0 and intervals["recall_at_budget"]["n"] == 1
    assert p50 == p95 == 12.0


def test_arms_cover_each_index_and_mode() -> None:
    arms = arms_for([{"id": "i1", "pipeline": "default"}, {"id": "i2", "pipeline": "fixed-256"}])
    assert [a.name for a in arms][:3] == ["default/hybrid", "default/dense", "default/bm25"]
    assert len(arms) == 6 and arms[2].dense is False


def test_pipeline_override_arms_let_the_pipeline_decide_rerank() -> None:
    plain = request_options(Arm("default/hybrid", "i", "default"))
    probe = request_options(Arm("default/probe", "i", "default", rerank=None, override="probe"))
    assert plain["rerank"] is False and "pipeline" not in plain
    assert probe["pipeline"] == "probe" and "rerank" not in probe


def test_scored_drops_stale_and_rejected_cases() -> None:
    cases = [
        {"id": "a", "stale": False, "review": "accepted"},
        {"id": "b", "stale": True, "review": "pending"},
        {"id": "c", "stale": False, "review": "rejected"},
        {"id": "d", "stale": False, "review": "pending"},
    ]
    assert [c["id"] for c in scored(cases)] == ["a", "d"]
