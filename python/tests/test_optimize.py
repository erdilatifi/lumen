from dataclasses import replace

from lumen_lab import optimize
from lumen_lab.optimize import Config, Cost


def hit(
    dense: int | None,
    keyword: int | None,
    rerank: float | None,
    start: int,
    tokens: int = 100,
    words: str = "",
) -> dict[str, object]:
    return {
        "dense_rank": dense,
        "dense_score": 1.0 - (dense or 0) / 10 if dense is not None else 0.0,
        "keyword_rank": keyword,
        "keyword_score": 10.0 - (keyword or 0) if keyword is not None else 0.0,
        "rerank": rerank,
        "id": f"c{start}",
        "document_id": "d",
        "start": start,
        "end": start + 100,
        "ordinal": start // 100,
        "tokens": tokens,
        "words": frozenset(words.split()),
    }


HITS = [hit(0, None, 0.1, 0), hit(None, 0, 0.9, 100), hit(1, 1, 0.5, 200)]


def test_rrf_rewards_agreement_between_retrievers() -> None:
    assert optimize.fuse(HITS, Config())[0] == 2


def test_zero_keyword_weight_is_dense_only() -> None:
    assert optimize.fuse(HITS, Config(w_keyword=0.0))[:2] == [0, 2]


def test_rerank_reorders_only_the_head() -> None:
    assert optimize.fuse(HITS, Config()) == [2, 0, 1]
    assert optimize.fuse(HITS, Config(rerank_n=2)) == [2, 0, 1]
    assert optimize.fuse(HITS, Config(rerank_n=3)) == [1, 2, 0]


def test_budget_skips_what_does_not_fit_and_overlap_is_free() -> None:
    hits = [hit(0, 0, None, 0, 60), hit(1, 1, None, 50, 60), hit(2, 2, None, 400, 60)]
    assert optimize.select(hits, [0, 1, 2], Config(budget=100)) == [0, 1]


def test_mmr_pushes_near_duplicates_down() -> None:
    hits = [hit(0, 0, None, 0, words="a b c"), hit(1, 1, None, 300, words="a b c"), hit(2, 2, None, 600, words="x y")]
    assert optimize.select(hits, [0, 1, 2], Config(diversity=1.0))[:2] == [0, 2]


def test_front_keeps_only_non_dominated_points() -> None:
    a = (Config(), {"recall": 0.8, "tokens": 1000.0, "latency_ms": 30.0})
    b = (replace(Config(), budget=500), {"recall": 0.7, "tokens": 500.0, "latency_ms": 30.0})
    c = (replace(Config(), budget=750), {"recall": 0.6, "tokens": 900.0, "latency_ms": 30.0})
    assert optimize.front([a, b, c]) == [a, b]


def test_knee_never_trades_away_recall() -> None:
    base = {"recall": 0.8, "tokens": 1000.0, "latency_ms": 30.0}
    cheap = (replace(Config(), budget=500), {"recall": 0.7, "tokens": 500.0, "latency_ms": 30.0})
    same = (replace(Config(), budget=1500), {"recall": 0.8, "tokens": 900.0, "latency_ms": 30.0})
    assert optimize.knee([(Config(), base), cheap, same], base) == same


def test_latency_model_charges_per_reranked_pair() -> None:
    assert Cost(30.0, 50.0).latency(Config(rerank_n=10)) == 530.0
