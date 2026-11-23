import zlib

import numpy as np

from lumen_lab import residual
from lumen_lab.residual import Encoded, Piece


def encoded(words: list[str], vectors: list[list[float]]) -> Encoded:
    states = np.asarray(vectors, dtype=float)
    states = states / np.linalg.norm(states, axis=1, keepdims=True)
    return Encoded([Piece(zlib.crc32(w.encode()), w) for w in words], states)


def test_sinkhorn_moves_mass_to_the_cheapest_column() -> None:
    cost = np.asarray([[0.0, 1.0], [1.0, 0.0]])
    a = b = np.asarray([0.5, 0.5])
    plan = residual.sinkhorn(cost, a, b)
    assert plan[0, 0] > 0.45 and plan[0, 1] < 0.01
    assert np.allclose(plan.sum(), 1.0, atol=0.05)


def test_a_claim_copied_from_its_premise_has_almost_no_residual() -> None:
    words = ["Ownership", "rules", "memory"]
    vectors = [[1, 0, 0], [0, 1, 0], [0, 0, 1]]
    s = residual.signal(encoded(words, vectors), encoded(words, vectors))
    assert s.residual < 0.05
    assert not s.flag


def test_a_claim_far_from_its_premise_leaves_mass_behind() -> None:
    claim = encoded(["Ownership", "rules"], [[1, 0, 0], [0, 1, 0]])
    premise = encoded(["kitchen", "recipes"], [[0, 0, 1], [0, 0, 1]])
    assert residual.signal(claim, premise).residual > 0.3


def test_a_near_number_swap_raises_the_flag() -> None:
    claim = encoded(["takes", "15", "minutes"], [[1, 0, 0], [0, 1, 0.2], [0, 0, 1]])
    premise = encoded(["takes", "16", "minutes"], [[1, 0, 0], [0, 1, 0.1], [0, 0, 1]])
    assert residual.signal(claim, premise).flag
    plain = encoded(["takes", "quick", "minutes"], [[1, 0, 0], [0, 1, 0.2], [0, 0, 1]])
    assert not residual.signal(plain, premise).flag


def test_stopwords_carry_no_mass_and_digits_always_do() -> None:
    assert not residual.content("the")
    assert not residual.content("not")
    assert residual.content("15")
    assert residual.content("Rust")
    empty = encoded(["the", "and"], [[1, 0], [0, 1]])
    assert residual.signal(empty, empty).residual == 0.0


def test_the_threshold_is_the_smallest_r_meeting_the_pooled_share() -> None:
    values = {c: np.linspace(0.0, 1.0, 1001) for c in residual.POOLED_CONTROLS}
    r = residual.threshold(values)
    assert np.isclose(r, 0.995, atol=1e-9)
    assert np.mean([np.mean(v > r) for v in values.values()]) <= residual.CONTROL_SHARE
    assert residual.shares({"format-date": np.asarray([0.1, 0.9])}, 0.5) == {"format-date": 0.5}


def test_word_lookup_maps_wordpieces_back_to_their_word() -> None:
    text = "Rust 1.75 shipped"
    spans = [(m.start(), m.end(), m.group()) for m in residual.WORD.finditer(text)]
    assert residual.word_at(spans, text, (0, 2)) == "Rust"
    assert residual.word_at(spans, text, (5, 6)) == "1"
    assert residual.word_at(spans, text, (6, 7)) == "."


def test_a_row_without_an_evidence_span_has_no_residual() -> None:
    items = [{"id": "a", "claim": "Ownership rules"}, {"id": "b", "claim": "Ownership rules"}]
    rows = [
        {"id": "a", "verifier": "v", "evidence": "Ownership rules"},
        {"id": "b", "verifier": "v", "verdict": "unsupported"},
    ]
    vectors = {"Ownership": [1.0, 0.0], "rules": [0.0, 1.0]}

    def embed(text: str) -> Encoded:
        words = text.split()
        return encoded(words, [vectors[w] for w in words])

    out = residual.score(items, rows, "v", embed)
    assert [r["id"] for r in out] == ["a"]
