import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "aggrefact"))

import cascade
import run

MODEL = {
    "signals": {"supported": "score", "unsupported": "not_score"},
    "strata": [],
    "cuts": {"supported": {"all": {"threshold": 0.9}}, "unsupported": {"all": None}},
}
SIGNALS = {"novel_number": 0.0, "novel_name": 0.0, "novel_mass": 0.0, "atom_score": 0.5, "cover_score": 0.5}


def entry(score: float) -> dict[str, object]:
    return {"pred": 1, "score": score, "sentences": [], "signals": SIGNALS}


def test_thresholds_decide_or_abstain(tmp_path: Path) -> None:
    path = tmp_path / "frozen.json"
    path.write_text(json.dumps({"model": MODEL}), encoding="utf-8")
    model = cascade.frozen(path)
    record = {"claim_words": 5, "claim_named": False}
    assert cascade.local_decision(model, record, entry(0.95)) == 1
    assert cascade.local_decision(model, record, entry(0.2)) == cascade.UNDECIDED


def test_the_committed_thresholds_load_and_decide() -> None:
    results = Path(__file__).resolve().parents[2] / "benchmarks" / "results"
    model = cascade.frozen(results / "aggrefact-2026-12-08-stage6-dev-pooled.json")
    record = {"claim_words": 5, "claim_named": False}
    assert cascade.local_decision(model, record, entry(0.01)) in (1, cascade.UNDECIDED)


def test_only_the_abstained_claims_reach_the_judge() -> None:
    records = [
        {"label": 1, "systems": {"c": {"local": 1}}},
        {"label": 0, "systems": {"c": {"local": cascade.UNDECIDED, "judge": 0}}},
    ]
    summary = cascade.summarise(records, "c")
    assert summary["judge_calls_per_1000"] == 500
    assert summary["judge_on_band"]["accuracy"] == 1.0
    assert summary["certified_coverage"] == 0.5
    assert run.Cascade.__mro__[1] is run.Probe
