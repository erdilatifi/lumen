import sys
import types
from pathlib import Path

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "aggrefact"))

import autopsy
import infoaudit
import run

from lumen_lab import aggrefact

LABELS = np.array([0, 1] * 500)
WEIGHTS = np.ones(len(LABELS))
GROUPS = np.array(["a"] * len(LABELS))


def audit(values: np.ndarray, current: np.ndarray | None = None) -> dict[str, object]:
    draws = infoaudit.resamples(LABELS, GROUPS, 200, 0)
    return infoaudit.audit_signal(values, LABELS, WEIGHTS, draws, current)


def test_constant_signal_has_no_information() -> None:
    result = audit(np.full(len(LABELS), 0.3))
    assert result["information_bits"] == 0.0
    assert result["conditional_entropy_bits"] == 1.0
    assert result["fano_error"] == 0.5
    assert result["auroc"] == 0.5


def test_perfect_signal_carries_the_label_entropy() -> None:
    result = audit(LABELS.astype(float))
    assert result["information_bits"] == result["label_entropy_bits"] == 1.0
    assert result["fano_error"] == pytest.approx(0.0, abs=1e-12)
    assert result["auroc"] == 1.0


def test_admission_takes_new_information_and_refuses_noise_and_copies() -> None:
    rng = np.random.default_rng(1)
    current = rng.random(len(LABELS))
    assert audit(LABELS.astype(float), current)["admitted"] is True
    assert audit(rng.random(len(LABELS)), current)["admitted"] is False
    assert audit(current.copy(), current)["admitted"] is False


def test_fano_inverts_binary_entropy() -> None:
    assert infoaudit.binary_entropy(0.05) == pytest.approx(0.2864, abs=1e-4)
    assert infoaudit.fano_error(infoaudit.binary_entropy(0.05)) == pytest.approx(0.05)


def test_auroc_matches_the_harness() -> None:
    rng = np.random.default_rng(2)
    values = np.round(rng.random(len(LABELS)), 1)
    assert infoaudit.auroc(LABELS, values, WEIGHTS) == pytest.approx(aggrefact.auroc(LABELS.tolist(), values.tolist()))


def test_balanced_weights_equalise_classes_and_subsets() -> None:
    labels = np.array([1, 1, 1, 0, 1, 0])
    groups = np.array(["a", "a", "a", "a", "b", "b"])
    weights = infoaudit.balanced_weights(labels, groups)
    for group in ("a", "b"):
        for label in (0, 1):
            assert weights[(groups == group) & (labels == label)].sum() == pytest.approx(1.5)


def test_audit_reads_scores_and_evidence_from_records() -> None:
    def record(index: int) -> dict[str, object]:
        label = index % 2
        sentence = {"verdict": "supported", "score": float(label), "evidence_scores": [float(label), 0.0]}
        entry = {"score": float(label), "error": None, "sentences": [sentence], "signals": {"novel": 1.0 - label}}
        return {"i": index, "label": label, "claim_chars": 10, "doc_chars": 20, "systems": {"probe": entry}}

    result = infoaudit.audit({"s": {i: record(i) for i in range(40)}}, "probe", rounds=20)
    assert {"score", "evidence_best_min", "novel", "claim_chars", "doc_chars"} <= set(result["pooled"]["signals"])
    assert result["headline"]["conditional_entropy_bits"] == 0.0


def test_probe_records_signals_and_evidence_scores_without_quotes(monkeypatch: pytest.MonkeyPatch) -> None:
    def check(claim: str, passages: list[str], **_: object) -> dict[str, object]:
        evidence = [{"passage": "p1", "score": 0.7, "quote": "secret text"}]
        sentence = {"verdict": "supported", "score": 0.9, "evidence": evidence}
        return {"verifier": "v", "sentences": [sentence]}

    monkeypatch.setitem(sys.modules, "lumen_verify", types.SimpleNamespace(check=check))
    monkeypatch.setattr(run, "importlib_version", lambda _: "0")
    probe = run.Probe("probe@x", {"half": lambda p, doc, claim: p.nli(claim, doc[:1])[0] / 2})
    entry = run.score_claim({"probe@x": probe}, {"doc": "d", "claim": "c"})["probe@x"]
    assert entry["signals"] == {"half": 0.45}
    assert entry["sentences"][0]["evidence_scores"] == [0.7]
    assert "secret text" not in str(entry)


def test_autopsy_samples_errors_in_proportion_and_bounds_shares() -> None:
    def record(index: int) -> dict[str, object]:
        entry = {"pred": 1 - index % 2, "score": index / 1000, "error": None}
        return {"i": index, "label": index % 2, "systems": {"s": entry}}

    subsets = {"a": {i: record(i) for i in range(600)}, "b": {i: record(i) for i in range(300)}}
    sampled = autopsy.draw(subsets, "s")
    assert len(sampled) == 300
    assert sum(r["subset"] == "a" for r in sampled) in (199, 200, 201)
    assert sum(r["owner"] for r in sampled) == 50
    assert sampled == autopsy.draw(subsets, "s")
    assert autopsy.clopper_pearson(0, 10) == (0.0, pytest.approx(0.3085, abs=1e-4))
    assert autopsy.clopper_pearson(5, 10) == (pytest.approx(0.1871, abs=1e-4), pytest.approx(0.8129, abs=1e-4))
    assert autopsy.kappa(["x", "y"], ["x", "y"]) == 1.0
