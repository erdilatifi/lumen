import pytest

from lumen_lab.spans import Span, intersection, merge, ndcg, precision, recall, reciprocal_rank, total


def test_recall_counts_covered_gold_characters_once() -> None:
    gold = [Span("d", 100, 200)]
    context = [Span("d", 50, 150), Span("d", 120, 170), Span("e", 100, 200)]
    assert recall(gold, context) == pytest.approx(0.7)


def character_share(gold: list[Span], context: list[Span]) -> float:
    c = merge(context)
    return intersection(merge(gold), c) / total(c)


def filled_budget(evidence_rank: int) -> list[Span]:
    passages = [Span("noise", i * 800, (i + 1) * 800) for i in range(10)]
    passages[evidence_rank - 1] = Span("d", 0, 800)
    return passages


def test_character_share_was_flat_because_a_full_budget_dwarfs_one_gold_sentence() -> None:
    gold = [Span("d", 100, 220)]
    first, last = filled_budget(1), filled_budget(10)
    assert character_share(gold, first) == character_share(gold, last) == pytest.approx(120 / 8000)
    assert precision(gold, first) == 1.0
    assert precision(gold, last) == pytest.approx(0.1)


def test_precision_averages_precision_at_each_relevant_rank() -> None:
    gold = [Span("d", 0, 10), Span("d", 500, 510)]
    ranked = [Span("d", 0, 50), Span("x", 0, 50), Span("d", 480, 520), Span("x", 50, 90)]
    assert precision(gold, ranked) == pytest.approx((1 / 1 + 2 / 3) / 2)
    assert precision(gold, [Span("x", 0, 50)]) == 0.0
    assert precision(gold, []) == 0.0


def test_rank_metrics() -> None:
    gold = [Span("d", 10, 20)]
    ranked = [Span("x", 0, 50), Span("d", 0, 15), Span("d", 15, 30)]
    assert reciprocal_rank(gold, ranked) == 0.5
    assert 0 < ndcg(gold, ranked) < 1
    assert ndcg(gold, [Span("d", 0, 30)]) == 1.0
    assert recall([], ranked) == 0.0
