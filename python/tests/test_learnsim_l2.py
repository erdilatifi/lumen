from lumen_lab.learnsim import l2
from lumen_lab.learnsim.data import Claim


def claim(index: int, label: int) -> Claim:
    return Claim("toy", index, label, label, 0.9, index)


def test_candidates_are_in_base_order_and_only_supported_claims_have_evidence():
    candidates, relevant = l2.retrieval(0, claim(1, 1))
    assert [c["base"] for c in candidates] == sorted((c["base"] for c in candidates), reverse=True)
    assert relevant is not None
    assert [c["position"] for c in candidates] == [0, 1, 2, 3, None, None, None, None]
    assert l2.retrieval(0, claim(1, 0))[1] is None


def test_exploration_only_swaps_neighbouring_context_positions():
    swapped = 0
    for index in range(2000):
        candidates, _ = l2.retrieval(0, claim(index, 1))
        view = l2.shown(0, claim(index, 1), candidates, True)
        positions = [c["position"] for c in view[: l2.CONTEXT]]
        assert sorted(positions) == [0, 1, 2, 3]
        assert all(abs(p - i) <= 1 for i, p in enumerate(positions))
        swapped += any(c["swapped"] for c in view)
    assert 0 < swapped < 400


def test_without_exploration_the_clicks_carry_no_exploration_mark():
    query = l2.query(0, claim(3, 1), None, "noexplore")
    assert not any(c["explored"] for c in query["candidates"])
    assert l2.query(0, claim(3, 1), None, "explicit")["clicks"] == []


def test_dropping_evidence_from_the_context_withholds_support():
    supported = claim(5, 1)
    _, relevant = l2.retrieval(0, supported)
    assert relevant is not None
    inside = l2.outcome(0, [supported], [[relevant]])
    outside = l2.outcome(0, [supported], [[i for i in range(l2.CANDIDATES) if i != relevant]])
    assert (inside["found"], inside["released"]) == (1, 1)
    assert (outside["found"], outside["released"]) == (0, 0)
