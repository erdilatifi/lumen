import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from lumen_lab import cascade
from lumen_lab.bakeoff import Sentence
from lumen_lab.cascade import CASCADE, LARGE, SMALL


def sentence(i: int, unsupported: bool, small: float, large: float, missing: bool = False) -> Sentence:
    scores = {SMALL: small, LARGE: large, CASCADE: large if 0.2 <= small < 0.9 else small}
    flags = {label: missing for label in scores}
    return Sentence(f"a{i}", 0, "text", unsupported, scores, dict(scores), {k: [] for k in scores}, flags)


def clusters() -> list[list[Sentence]]:
    rows = [
        sentence(0, False, 0.95, 0.97),
        sentence(1, False, 0.5, 0.9),
        sentence(2, True, 0.6, 0.1),
        sentence(3, True, 0.02, 0.05),
        sentence(4, False, 0.3, 0.8),
        sentence(5, True, 0.85, 0.2),
        sentence(6, False, 0.0, 0.0, missing=True),
    ]
    return [[r] for r in rows]


def test_routed_replaces_only_in_band() -> None:
    s = sentence(0, False, 0.2, 0.9)
    assert cascade.routed(0.2, 0.9)(s) == 0.9
    assert cascade.routed(0.3, 0.9)(s) == 0.2
    assert not cascade.in_band(0.9, 0.2, 0.9)


def test_choose_band_picks_smallest_qualifying_share() -> None:
    band = cascade.choose_band(clusters())
    assert band["sentences"] == 6
    assert band["large_auroc"] == 1.0
    assert not band["fallback"]
    qualifying = [c for c in band["grid"] if c["auroc"] >= band["floor"]]
    best = min(qualifying, key=lambda c: (c["share"], c["low"], c["high"]))
    assert (band["low"], band["high"]) == (best["low"], best["high"])
    assert all(c["share"] >= best["share"] for c in qualifying)


def test_choose_band_falls_back_to_full_escalation() -> None:
    rows = [
        [sentence(0, False, 0.01, 0.9)],
        [sentence(1, True, 0.995, 0.1)],
        [sentence(2, False, 0.001, 0.8)],
    ]
    band = cascade.choose_band(rows)
    assert band["fallback"]
    assert (band["low"], band["high"]) == cascade.FALLBACK


def test_ltt_answers_clamp_and_drop_uncheckable() -> None:
    items = [
        {
            "sentences": [
                {"support": -0.4, "unsupported": True, "checkable": True},
                {"support": None, "unsupported": False, "checkable": False},
                {"support": 0.8, "unsupported": False, "checkable": True},
            ]
        }
    ]
    assert cascade.ltt_answers(items) == [
        {"sentences": [{"support": 0.0, "flagged": True}, {"support": 0.8, "flagged": False}]}
    ]


def test_ltt_tables_target_and_half_delta(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    calls: list[list[str]] = []

    def fake(command: list[str], **_: Any) -> subprocess.CompletedProcess[str]:
        calls.append(command)
        return subprocess.CompletedProcess(command, 0, json.dumps({"steps": [], "chosen": None}), "")

    monkeypatch.setattr(subprocess, "run", fake)
    tables = cascade.ltt_tables("lumen", tmp_path / "a.jsonl")
    assert len(tables) == 6
    first = calls[0]
    assert first[first.index("--target") + 1] == repr(0.01)
    assert first[first.index("--delta") + 1] == repr(0.005)
    assert first[first.index("--grid") + 1].startswith("1,0.95,")
    assert tables[2]["target"] == pytest.approx(0.009)


def test_verdict_checks_both_halves() -> None:
    p50 = {SMALL: 100.0, LARGE: 200.0, CASCADE: 290.0}
    met = cascade.verdict(p50, {SMALL: 0.7, LARGE: 0.75, CASCADE: 0.735})
    assert met["met"] and met["latency_ratio"] == pytest.approx(2.9)
    slow = cascade.verdict({**p50, CASCADE: 301.0}, {SMALL: 0.7, LARGE: 0.75, CASCADE: 0.74})
    assert not slow["latency_met"] and slow["accuracy_met"]
    weak = cascade.verdict(p50, {SMALL: 0.7, LARGE: 0.75, CASCADE: 0.72})
    assert weak["latency_met"] and not weak["accuracy_met"]


def test_report_counts_escalations_and_excludes_uncheckable() -> None:
    reports = {CASCADE: [{"verifier": {"escalation": {"escalated": 3}}}, {"verifier": {}}]}
    timing = {label: {"p50_ms": 100.0} for label in (SMALL, LARGE, CASCADE)}
    body = cascade.report(clusters(), reports, timing)
    assert body["sentences"] == 6
    assert body["escalated"] == 3
    assert body["escalated_share"] == 0.5
    assert body["auroc"][CASCADE]["value"] is not None
    assert body["t5"]["latency_met"]


def test_markdown_names_xsmall_and_shows_the_load_time() -> None:
    from lumen_lab.cli import cascade_markdown

    estimate = {"value": 0.75, "low": 0.72, "high": 0.78}
    timing = {"p50_ms": 1000.0, "p95_ms": 2000.0, "peak_working_set_bytes": 2**30, "escalation_load_ms": None}
    body: dict[str, Any] = {
        "sentences": 10,
        "unsupported": 2,
        "clusters": 3,
        "label_type": "constructed",
        "band": {"low": 0.3, "high": 0.9},
        "auroc": {SMALL: estimate, LARGE: estimate, CASCADE: estimate},
        "timing": {SMALL: timing, LARGE: timing, CASCADE: {**timing, "escalation_load_ms": 1095.0}},
        "cascade_minus_large": estimate,
        "escalated": 4,
        "escalated_share": 0.4,
        "t5": {"latency_ratio": 1.0, "latency_met": True, "accuracy_floor": 0.73, "accuracy_met": True, "met": True},
        "ltt": {},
    }
    text = cascade_markdown(body)
    assert "the xsmall p50, limit 3x" in text
    assert "| 1095 |" in text
    assert text.count("| n/a |") == 2


def test_swap_sentences_keep_only_the_dev_half_and_score_unguarded_checks() -> None:
    claims = [
        {"id": "a", "claim": "x", "label": "supported", "split": "dev"},
        {"id": "b", "claim": "y", "label": "unsupported", "split": "dev"},
        {"id": "c", "claim": "z", "label": "supported", "split": "test"},
    ]
    scored = [
        {"id": i, "verifier": f"{m}{kind}", "score": score}
        for i, score in (("a", 0.9), ("b", 0.2), ("c", 0.5))
        for m in (SMALL, LARGE)
        for kind in ("", " unguarded")
    ]
    rows = cascade.swap_sentences(claims, scored)
    assert [s.id for s in rows] == ["a", "b"]
    assert rows[1].unsupported and rows[1].scores == {SMALL: 0.2, LARGE: 0.2}
    band = cascade.choose_band([[s] for s in rows], cascade.SWAP_LABELS)
    assert band["label_type"] == cascade.SWAP_LABELS
