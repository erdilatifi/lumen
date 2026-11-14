import pytest

from lumen_lab.spans import Span, ndcg, precision, recall, reciprocal_rank


def test_recall_counts_covered_gold_characters_once() -> None:
    gold = [Span("d", 100, 200)]
    context = [Span("d", 50, 150), Span("d", 120, 170), Span("e", 100, 200)]
    assert recall(gold, context) == pytest.approx(0.7)


def test_precision_penalises_oversized_context() -> None:
    gold = [Span("d", 100, 200)]
    assert precision(gold, [Span("d", 100, 200)]) == 1.0
    assert precision(gold, [Span("d", 0, 400)]) == pytest.approx(0.25)


def test_rank_metrics() -> None:
    gold = [Span("d", 10, 20)]
    ranked = [Span("x", 0, 50), Span("d", 0, 15), Span("d", 15, 30)]
    assert reciprocal_rank(gold, ranked) == 0.5
    assert 0 < ndcg(gold, ranked) < 1
    assert ndcg(gold, [Span("d", 0, 30)]) == 1.0
    assert recall([], ranked) == 0.0
