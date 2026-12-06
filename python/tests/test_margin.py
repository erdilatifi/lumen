from lumen_lab.margin import GRID, Band, bands, choose, fit, labels, threshold


def test_grid_runs_to_045() -> None:
    assert GRID[0] == 0.0 and GRID[-1] == 0.45 and len(GRID) == 10


def test_band_is_half_open() -> None:
    found = {b.margin: b for b in bands([0.5, 0.549, 0.55, 0.9], ["unsupported"] * 4, 0.5)}
    assert found[0.0] == Band(0.0, 0, 0)
    assert found[0.05] == Band(0.05, 2, 0)
    assert found[0.1] == Band(0.1, 3, 0)


def test_ties_go_to_the_smaller_margin() -> None:
    assert choose((Band(0.0, 0, 0), Band(0.05, 3, 0), Band(0.1, 4, 1))) == 0.05


def test_small_gains_keep_no_margin() -> None:
    assert choose((Band(0.0, 0, 0), Band(0.05, 2, 0), Band(0.1, 3, 1))) == 0.0


def test_foreign_rows_are_kept() -> None:
    claims = [
        {"id": "a", "label": "unsupported", "construction": "negated"},
        {"id": "f", "label": "unsupported", "construction": "foreign"},
    ]
    assert labels(claims) == {"a": "unsupported", "f": "unsupported"}


def test_fit_uses_guarded_non_quoted_supported_rows() -> None:
    scored = [
        {"id": i, "verifier": "nli-x", "verdict": "supported", "status": "entailed", "score": 0.52} for i in "abc"
    ] + [
        {"id": "q", "verifier": "nli-x", "verdict": "supported", "status": "quoted", "score": 0.51},
        {"id": "d", "verifier": "nli-x", "verdict": "partial", "status": "partial", "score": 0.52},
        {"id": "a", "verifier": "nli-x unguarded", "verdict": "supported", "status": "entailed", "score": 0.52},
        {"id": "g", "verifier": "nli-x", "verdict": "supported", "status": "entailed", "score": 0.9},
    ]
    labelled = {"a": "unsupported", "b": "partial", "c": "unsupported", "q": "supported", "d": "x", "g": "supported"}
    [only] = fit(scored, labelled)
    assert only.verifier == "nli-x"
    assert only.margin == 0.05
    assert not only.at_edge
    assert threshold("lexical") == 0.6


def test_contradicted_rows_are_dropped() -> None:
    row = {"verifier": "nli-x", "verdict": "supported", "status": "entailed", "score": 0.52, "contradicted": True}
    scored = [{**row, "id": i} for i in "abc"] + [{**row, "id": "d", "contradicted": False}]
    labelled = dict.fromkeys("abcd", "unsupported")
    [only] = fit(scored, labelled)
    assert only.margin == 0.0
    assert sum(b.bad + b.good for b in only.bands if b.margin == 0.05) == 1
