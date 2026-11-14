from lumen_lab.stats import bootstrap, paired


def test_bootstrap_interval_contains_mean() -> None:
    e = bootstrap([0.0, 1.0] * 50)
    assert e.low < 0.5 < e.high
    assert e.n == 100


def test_paired_detects_consistent_drop() -> None:
    base = [0.8, 0.7, 0.9, 0.6, 0.75] * 20
    worse = [b - 0.05 for b in base]
    c = paired(worse, base)
    assert c.delta.high < 0
    assert c.p_not_worse == 0.0
