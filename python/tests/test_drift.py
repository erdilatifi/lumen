from datetime import UTC, datetime

import numpy as np

from lumen_lab import contract, drift


def rows(n: int, top: float, answered: float, seed: int) -> list[dict[str, object]]:
    rng = np.random.default_rng(seed)
    return [
        {
            "case_id": f"c{seed}-{i}",
            "answered": bool(rng.random() < answered),
            "confidence": float(rng.normal(0.8, 0.05)),
            "signals": {"top_score": float(rng.normal(top, 0.05)), "gap": float(abs(rng.normal(0.05, 0.02)))},
        }
        for i in range(n)
    ]


def test_two_samples_from_one_distribution_raise_no_alarm() -> None:
    rng = np.random.default_rng(1)
    vectors = rng.normal(size=(80, 8))
    signals = drift.detect(rows(80, 0.7, 0.7, 2), rows(80, 0.7, 0.7, 3), vectors[:40], vectors[40:])
    assert not [s for s in signals if s.alarm], drift.table({"same": signals})
    assert drift.reasons(signals) == []


def test_shifted_questions_and_scores_raise_query_and_retrieval_alarms() -> None:
    rng = np.random.default_rng(4)
    reference, live = rng.normal(size=(40, 8)), rng.normal(loc=1.0, size=(40, 8))
    signals = drift.detect(rows(80, 0.7, 0.7, 5), rows(80, 0.5, 0.7, 6), reference, live)
    alarms = {(s.kind, s.signal) for s in signals if s.alarm}
    assert ("query", "question embeddings MMD") in alarms and ("retrieval", "top_score KS") in alarms
    assert "Risk Contract no longer holds" in drift.reasons(signals)[-1]


def test_a_quality_shift_alone_points_at_the_engine() -> None:
    signals = drift.detect(rows(80, 0.7, 0.8, 7), rows(80, 0.7, 0.2, 8))
    assert {s.kind for s in signals if s.alarm} == {"quality"}
    assert "points at the engine" in drift.reasons(signals)[-1]


def test_one_outlier_is_not_a_quality_shift() -> None:
    reference, live = rows(80, 0.7, 0.7, 10), rows(80, 0.7, 0.7, 11)
    live[20] = {**live[20], "confidence": -5.0}
    assert not [s for s in drift.detect(reference, live) if s.kind == "quality" and s.alarm]
    shifted = [{**r, "confidence": r["confidence"] - 0.1} for r in live]
    assert [s for s in drift.detect(reference, shifted) if s.signal.startswith("confidence") and s.alarm]


def test_ks_matches_known_values() -> None:
    d, p = drift.ks([0.0, 1.0, 2.0], [0.0, 1.0, 2.0])
    assert d == 0.0 and p == 1.0
    d, p = drift.ks(list(range(50)), list(range(100, 150)))
    assert d == 1.0 and p < 1e-6
    assert drift.js([0.1] * 10, [0.1] * 10) < 1e-6


def test_charts_flag_the_first_point_out_of_control() -> None:
    reference = list(np.random.default_rng(9).normal(0.3, 0.1, 200))
    bound = drift.limit(drift.ewma, reference, 50)
    assert 2.0 < bound < 4.5
    assert drift.crossing(drift.ewma(0.3, 0.1, [0.3] * 50), bound) is None
    assert drift.crossing(drift.ewma(0.3, 0.1, [0.9] * 50), bound) == 1
    cusum_bound = drift.limit(drift.cusum, reference, 50)
    assert drift.crossing(drift.cusum(0.3, 0.1, [0.45] * 50), cusum_bound) is not None
    assert drift.crossing(drift.cusum(0.3, 0.1, [0.3] * 50), cusum_bound) is None


def test_drift_alarms_become_recalibration_reasons() -> None:
    terms = {
        "recalibrate": {
            "after_days": 30,
            "corpus_change": 0.1,
            "created_at": "2026-11-16T00:00:00Z",
            "corpus": {"documents": {}},
        },
        "threshold": None,
        "observed": None,
    }
    alarm = drift.Signal("query", "question embeddings MMD", 0.2, 0.002, True, "permutation p over 500")
    reasons = contract.due(terms, datetime(2026, 11, 17, tzinfo=UTC), {}, None, [alarm])
    assert reasons[0].startswith("query drift: question embeddings MMD")
