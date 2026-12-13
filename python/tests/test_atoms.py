import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "aggrefact"))

import atoms
import atoms_eval


def test_clauses_and_coordinated_predicates_become_atoms() -> None:
    assert atoms.atoms(["The harbour opened in 1901, and the ferry began two years later."]) == [
        "The harbour opened in 1901.",
        "The ferry began two years later.",
    ]
    assert atoms.atoms(["Anna Lund managed the harbour and later founded a ferry line."]) == [
        "Anna Lund managed the harbour.",
        "Anna Lund later founded a ferry line.",
    ]
    assert atoms.atoms(["The firm bought a mill, which employs ninety people."]) == [
        "The firm bought a mill.",
        "It employs ninety people.",
    ]


def test_short_or_plain_sentences_stay_whole() -> None:
    for sentence in ("Cats and dogs are common pets.", "He sang, and left."):
        assert atoms.atoms([sentence]) == [sentence]


def test_noisy_and_learns_that_the_weakest_atom_decides() -> None:
    rng = np.random.default_rng(0)
    ps = [rng.uniform(0.02, 0.98, size=int(rng.integers(1, 4))) for _ in range(400)]
    labels = np.array([int(p.min() > 0.5) for p in ps])
    x = np.array([atoms_eval.features(p) for p in ps])
    beta = atoms_eval.logistic(x, labels, np.ones(len(labels)))
    right = [(atoms_eval.predict_noisy(beta, p) >= 0.5) == bool(y) for p, y in zip(ps, labels, strict=True)]
    assert np.mean(right) > 0.95


def test_evaluate_scores_atomised_claims_and_leaves_the_rest() -> None:
    subsets = {}
    for subset in ("a", "b"):
        records = {}
        for i in range(40):
            label = i % 2
            entry = {
                "error": None,
                "score": 0.9,
                "pred": 1,
                "ms": 30.0,
                "signal_ms": {"atom_score": 20.0},
                "signals": {"atom_m": 2.0},
                "atoms": [{"p": 0.9, "ms": 5.0, "cover": 0.1}, {"p": 0.9 if label else 0.1, "ms": 5.0, "cover": 0.1}],
            }
            records[i] = {"i": i, "label": label, "systems": {"s": entry}}
        subsets[subset] = records
    result = atoms_eval.evaluate(atoms_eval.rows_of(subsets, "s"), rounds=20)
    assert result["dev_b"]["noisy-AND"]["bacc"] == 1.0
    assert result["dev_b"]["baseline"]["bacc"] == 0.5
    assert result["bacc_gain"] == 0.5
    assert result["latency_ms"] == {"baseline p50": 10.0, "atoms p50": 10.0, "atoms p50, atomised claims": 10.0}
