import math

import numpy as np

from lumen_lab import labels
from lumen_lab.stats import ppi_mean


def row(i: int, correct: bool, supported: bool, confidence: float) -> dict[str, object]:
    return {
        "case_id": f"c{i}",
        "reason": "answered",
        "correct": correct,
        "claims": [{"verdict": "supported" if supported else "unsupported"}],
        "relevance": 0.5,
        "confidence": confidence,
    }


def test_entropy_is_zero_when_predictors_agree() -> None:
    assert labels.entropy(labels.votes(row(1, True, True, 0.9))) == 0.0
    split = labels.entropy(labels.votes(row(2, False, True, 0.2)))
    assert 0.9 < split <= 1.0


def test_pick_mixes_random_and_disagreement_and_flags_doubles() -> None:
    rows = [row(i, i % 2 == 0, i % 3 == 0, (i % 10) / 10) for i in range(100)]
    clusters = {f"c{i}": f"k{i % 4}" for i in range(100)}
    picks = labels.pick(rows, clusters, n=40, random_share=0.5)
    assert len(picks) == 40
    assert len({p.case_id for p in picks}) == 40
    assert sum(p.pick == "random" for p in picks) == 20
    assert all(p.entropy > 0 for p in picks if p.pick == "disagreement")
    assert sum(p.double for p in picks) == 8
    assert len({p.cluster for p in picks if p.pick == "disagreement"}) == 4


def test_kmeans_separates_clear_clusters() -> None:
    x = np.vstack([np.zeros((20, 2)), np.ones((20, 2)) * 10])
    found = labels.kmeans(x, 2)
    assert len(set(found[:20])) == 1
    assert len(set(found[20:])) == 1
    assert found[0] != found[-1]


def test_kappa_report_per_field() -> None:
    a = [{"case_id": f"c{i}", "answerable": i % 2 == 0, "correct": True, "supported": None} for i in range(20)]
    b = [{"case_id": f"c{i}", "answerable": i % 2 == 0, "correct": i % 4 != 0, "supported": None} for i in range(20)]
    report = labels.kappa_report(a, b)
    assert report["answerable"].mean == 1.0
    assert report["supported"].n == 0


def test_ppi_corrects_a_biased_judge() -> None:
    rng = np.random.default_rng(0)
    truth = rng.random(2000) < 0.6
    judge = truth | (rng.random(2000) < 0.3)
    labelled = rng.choice(2000, 200, replace=False)
    estimate, rectifier = ppi_mean(judge.tolist(), judge[labelled].tolist(), truth[labelled].tolist())
    assert rectifier < 0
    assert estimate.low < truth.mean() < estimate.high
    assert not math.isnan(estimate.mean)


def test_error_correlation_tables_and_phi() -> None:
    rows = [
        {"case_id": "a", "reason": "answered", "correct": True, "completeness": "complete", "missing_slots": []},
        {"case_id": "b", "reason": "answered", "correct": False, "completeness": "missing", "missing_slots": ["x"]},
        {"case_id": "c", "reason": "answered", "correct": True, "completeness": "missing", "missing_slots": ["x"]},
        {"case_id": "d", "reason": "answered", "correct": True, "completeness": "complete", "missing_slots": []},
    ]
    human = {"a": True, "b": False, "c": True, "d": False}
    pairs = {(p.first, p.second): p for p in labels.error_correlation(rows, human)}
    engine_judge = pairs[("engine", "judge")]
    assert (engine_judge.both, engine_judge.first_only, engine_judge.second_only, engine_judge.neither) == (1, 1, 0, 2)
    assert math.isclose(engine_judge.phi, 1 / math.sqrt(3))
    slots_judge = pairs[("judge", "slots")]
    assert (slots_judge.both, slots_judge.first_only, slots_judge.second_only) == (1, 0, 1)
    assert "engine / judge | 4 | 1 | 1 | 0 | 2 | +0.58" in labels.correlation_table(list(pairs.values()))


def test_votes_include_new_signals_only_when_present() -> None:
    v = labels.votes({"reason": "answered", "reader_margin": -1.0, "support": "partial"})
    assert v["reader"] is False and v["support"] is False
    assert "slots" not in v
