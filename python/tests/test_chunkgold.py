import numpy as np
import pytest

from lumen_lab.chunkgold import (
    Retrieved,
    agreement,
    chunk_scores,
    corpus_of,
    gold_chunks,
    kendall_tau_b,
    rule_scores,
    span_scores,
)
from lumen_lab.spans import Span

CHUNKS = {"d": [(0, 100), (100, 200), (200, 300)]}


def test_gold_chunks_are_the_reference_chunks_that_overlap_a_gold_span() -> None:
    assert gold_chunks([Span("d", 150, 250)], CHUNKS) == [("d", 100, 200), ("d", 200, 300)]
    assert gold_chunks([Span("d", 100, 100)], CHUNKS) == []
    assert gold_chunks([Span("x", 0, 10)], CHUNKS) == []


def test_strict_matching_scores_other_boundaries_as_misses_and_overlap_does_not() -> None:
    gold = [("d", 100, 200), ("d", 200, 300)]
    shifted = Retrieved(ranked=[("d", 90, 290)], context=[("d", 90, 290)])
    assert chunk_scores(gold, shifted, "strict") == {"recall_at_budget": 0.0, "recall_at_5": 0.0, "mrr": 0.0}
    assert chunk_scores(gold, shifted, "overlap") == {"recall_at_budget": 1.0, "recall_at_5": 1.0, "mrr": 1.0}


def test_one_long_chunk_earns_full_chunk_recall_but_only_its_share_of_span_recall() -> None:
    gold_span = [Span("d", 150, 250)]
    gold = gold_chunks(gold_span, CHUNKS)
    long_hit = Retrieved(ranked=[("d", 0, 160)], context=[("d", 0, 160)])
    assert chunk_scores(gold, long_hit, "overlap")["recall_at_budget"] == 0.5
    assert span_scores(gold_span, long_hit)["recall_at_budget"] == pytest.approx(0.1)


def test_rank_metrics_use_the_first_matching_hit_within_the_cutoff() -> None:
    gold = [("d", 200, 300)]
    found = Retrieved(ranked=[("d", 0, 100)] * 5 + [("d", 200, 300)], context=[])
    assert chunk_scores(gold, found, "strict") == {"recall_at_budget": 0.0, "recall_at_5": 0.0, "mrr": 1 / 6}
    assert span_scores([Span("d", 210, 220)], found)["mrr"] == pytest.approx(1 / 6)


def test_kendall_tau_b_handles_ties_and_batches() -> None:
    assert kendall_tau_b(np.array([1, 2, 3]), np.array([1, 2, 3]))[0] == 1.0
    assert kendall_tau_b(np.array([1, 2, 3]), np.array([3, 2, 1]))[0] == -1.0
    assert kendall_tau_b(np.array([1, 2, 3]), np.array([0, 0, 1]))[0] == pytest.approx(2 / np.sqrt(6))
    batch = kendall_tau_b(np.array([[1, 2, 3], [1, 2, 3]]), np.array([[1, 2, 3], [3, 2, 1]]))
    assert batch.tolist() == [1.0, -1.0]


def test_agreement_counts_a_flip_as_significant_only_when_span_gold_separates_the_pair() -> None:
    rng = np.random.default_rng(1)
    span = np.vstack([rng.uniform(0.6, 1.0, 80), rng.uniform(0.0, 0.4, 80), rng.uniform(0.0, 0.4, 80) + 0.001])
    chunk = span[[1, 0, 2]]
    result = agreement(["a", "b", "c"], span, chunk, resamples=500)
    assert ("a", "b") in result.significant_flips
    assert ("b", "c") in result.flips
    assert ("b", "c") not in result.significant_flips
    assert result.tau < 1.0
    assert result.low <= result.tau <= result.high


def test_rules_score_the_top_five_by_characters_coverage_and_chunk_identity() -> None:
    gold = [Span("d", 150, 250)]
    found = Retrieved(ranked=[("d", 0, 160), ("d", 200, 300)], context=[])
    scores = rule_scores(gold, gold_chunks(gold, CHUNKS), found)
    assert scores["chroma_recall"] == pytest.approx(0.6)
    assert scores["chroma_precision"] == pytest.approx(60 / 260)
    assert scores["chroma_iou"] == pytest.approx(60 / 300)
    assert scores["raglign_hit_at_5"] == 1.0
    assert scores["chunk_id_hit_at_5"] == 1.0
    shifted = Retrieved(ranked=[("d", 0, 160), ("d", 240, 340)], context=[])
    shifted_scores = rule_scores(gold, gold_chunks(gold, CHUNKS), shifted)
    assert shifted_scores["raglign_hit_at_5"] == 0.0
    assert shifted_scores["chunk_id_hit_at_5"] == 0.0


def test_corpus_is_the_first_path_segment() -> None:
    assert corpus_of("rust-book/src/ch01.md") == "rust-book"
    assert corpus_of("rmcp\\crates\\x.rs") == "rmcp"
