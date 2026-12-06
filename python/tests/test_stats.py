import math

import numpy as np

from lumen_lab.stats import (
    auroc,
    benjamini_hochberg,
    bootstrap,
    clopper_pearson,
    clopper_pearson_upper,
    cluster_bootstrap,
    detectable,
    needed,
    paired,
    scores,
    sweep,
    wilson,
)


def test_bootstrap_interval_contains_mean() -> None:
    e = bootstrap([0.0, 1.0] * 50)
    assert e.low < 0.5 < e.high
    assert e.n == 100


def test_paired_detects_consistent_drop() -> None:
    base = [0.8, 0.7, 0.9, 0.6, 0.75] * 20
    worse = [b - 0.05 + 0.01 * (i % 3) for i, b in enumerate(base)]
    c = paired(worse, base)
    assert c.delta.high < 0
    assert c.p_not_worse == 0.0
    assert c.p_value < 0.001
    assert c.mde > 0


def test_permutation_does_not_reject_noise() -> None:
    rng = np.random.default_rng(1)
    base = rng.random(200)
    noisy = base + rng.normal(0, 0.1, 200)
    assert paired(noisy.tolist(), base.tolist()).p_value > 0.05


def test_power_analysis_round_trips() -> None:
    n = needed(0.3, 0.05)
    assert 280 <= n <= 285
    assert detectable(0.3, n) <= 0.05
    assert math.isinf(detectable(0.3, 0))


def test_benjamini_hochberg_step_up() -> None:
    assert benjamini_hochberg([0.001, 0.02, 0.03, 0.5], q=0.10) == [True, True, True, False]
    assert benjamini_hochberg([0.2, 0.3], q=0.10) == [False, False]
    assert benjamini_hochberg([]) == []


def test_benjamini_hochberg_ignores_untestable() -> None:
    nan = float("nan")
    assert benjamini_hochberg([nan, 0.001, nan, 1.0, nan], q=0.10) == [False, True, False, False, False]


def test_sweep_labels_rows() -> None:
    base = [0.5] * 50 + [0.6] * 50
    rows = sweep(base, {"same": list(base), "better": [b + 0.2 for b in base]})
    verdicts = {r.name: r.verdict for r in rows}
    assert verdicts == {"same": "not distinguishable", "better": "higher"}


def test_scores_for_perfect_and_constant_forecasts() -> None:
    perfect = scores([1.0, 0.0, 1.0, 0.0], [True, False, True, False])
    assert perfect.brier == 0.0
    assert perfect.ece == 0.0
    constant = scores([0.5] * 4, [True, False, True, False])
    assert constant.brier == 0.25
    assert math.isclose(constant.log_loss, math.log(2))
    assert math.isclose(constant.brier, constant.reliability - constant.resolution + constant.uncertainty)


def test_wilson_interval_brackets_the_share_and_stays_in_range() -> None:
    low, high = wilson(9, 10)
    assert low < 0.9 < high <= 1.0
    assert wilson(0, 10)[0] == 0.0
    assert wilson(10, 10)[1] == 1.0
    assert wilson(0, 0) == (0.0, 1.0)
    assert round(wilson(50, 100)[0], 3) == 0.404


def test_auroc_counts_ties_as_half() -> None:
    assert auroc([0.1, 0.4, 0.5, 0.8], [False, True, False, True]) == 0.75
    assert auroc([0.5, 0.5], [True, False]) == 0.5
    assert auroc([0.9, 0.1], [True, False]) == 1.0
    assert math.isnan(auroc([0.1, 0.2], [True, True]))


def test_clopper_pearson_upper_matches_closed_form_and_known_values() -> None:
    assert math.isclose(clopper_pearson_upper(0, 528, 0.005), 1 - 0.005 ** (1 / 528), rel_tol=1e-9)
    assert clopper_pearson_upper(0, 528, 0.005) <= 0.01 < clopper_pearson_upper(0, 527, 0.005)
    assert math.isclose(clopper_pearson_upper(1, 10, 0.025), 0.4450, abs_tol=1e-4)
    assert clopper_pearson_upper(5, 5, 0.05) == 1.0


def test_clopper_pearson_two_sided_known_values() -> None:
    low, high = clopper_pearson(8, 10)
    assert math.isclose(low, 0.4439, abs_tol=1e-4) and math.isclose(high, 0.9748, abs_tol=1e-4)
    assert clopper_pearson(0, 10)[0] == 0.0 and clopper_pearson(10, 10)[1] == 1.0
    assert clopper_pearson(0, 0) == (0.0, 1.0)


def test_cluster_bootstrap_is_reproducible_and_brackets_the_point() -> None:
    clusters = [[1.0, 1.0], [0.0], [1.0, 0.0, 1.0], [0.0, 0.0]] * 5
    mean = lambda xs: sum(xs) / len(xs)  # noqa: E731
    a = cluster_bootstrap(clusters, mean, resamples=500, seed=3)
    b = cluster_bootstrap(clusters, mean, resamples=500, seed=3)
    assert a == b
    assert a.low <= a.mean <= a.high
    assert a.n == 20
