import sys
import types
from pathlib import Path

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "aggrefact"))

import absence
import cover
import cover_eval
import cover_swaps
import run

IDF = absence.document_idf([])
DOC = (
    "The harbour opened in 1901. Fishing boats left daily.\n\n"
    "Mr. Lund managed the harbour for nine years. It rained often. "
    "A ferry service to Norway began later."
)


def test_premise_gathers_distant_sentences_in_document_order() -> None:
    premise = cover.premise(DOC, "Lund ran a ferry from the harbour opened in 1901.", IDF)
    assert premise == (
        "The harbour opened in 1901. Mr. Lund managed the harbour for nine years. "
        "A ferry service to Norway began later."
    )


def test_premise_stops_at_k_max_and_at_a_small_gain() -> None:
    words = "alpha bravo charlie delta echo foxtrot"
    doc = " ".join(f"We saw {word}." for word in words.split())
    assert cover.premise(doc, words, IDF).count("We saw") == cover.K_MAX == 4
    heavy = ({"zebra": 100.0}, 1.0)
    assert cover.premise("The zebra ran. An alpha stood.", "zebra alpha", heavy) == "The zebra ran. An alpha stood."
    weak = ({"zebra": 100.0, "yak": 100.0}, 1.0)
    assert cover.premise("The zebra ran. An alpha stood.", "zebra alpha yak", weak) == "The zebra ran."
    assert cover.premise("Nothing here.", "zebra", IDF) == ""
    assert cover.premise(doc, "", IDF) == ""


def fake_verifier(monkeypatch: pytest.MonkeyPatch) -> list[str]:
    seen: list[str] = []

    def check(claim: str, passages: list[str], **_: object) -> dict[str, object]:
        seen.append(passages[0])
        verdict = "supported" if "ferry" in passages[0] else "unsupported"
        return {"verifier": "v", "sentences": [{"verdict": verdict, "score": 0.8, "evidence": []}]}

    monkeypatch.setitem(sys.modules, "lumen_verify", types.SimpleNamespace(check=check))
    monkeypatch.setattr(run, "importlib_version", lambda _: "0")
    return seen


def test_probe_records_cover_score_and_its_time(monkeypatch: pytest.MonkeyPatch) -> None:
    seen = fake_verifier(monkeypatch)
    probe = run.Probe("probe@x", {"cover_score": run.SIGNALS["cover_score"]})
    entry = run.score_claim({"p": probe}, {"doc": DOC, "claim": "A ferry service began."})["p"]
    assert entry["signals"] == {"cover_score": 0.8, "cover_supported": 1.0}
    assert set(entry["signal_ms"]) == {"cover_score"}
    assert seen[-1] == "A ferry service to Norway began later."
    calls = len(seen)
    assert probe.cover(DOC, "Zebras.") == {"cover_score": 0.0, "cover_supported": 0.0}
    assert len(seen) == calls


def test_swaps_count_either_rule(monkeypatch: pytest.MonkeyPatch) -> None:
    fake_verifier(monkeypatch)
    probe = run.Probe("probe@x", {"cover_score": run.SIGNALS["cover_score"]})
    rows = [
        {"id": "a", "construction": "exact", "label": "supported", "claim": "A ferry.", "premise": {"text": DOC}},
        {"id": "b", "construction": "swap", "label": "partial", "claim": "Lund.", "premise": {"text": "Lund left."}},
    ]
    result = cover_swaps.measure(probe, rows)
    assert (result["claims"], result["m57_agreement"], result["combined_agreement"]) == (2, 2, 2)


def test_evaluate_measures_the_max_rule_and_the_decision() -> None:
    n = 40
    labels = np.arange(n) % 2
    rows = {
        "subset": np.array(["AggreFact-CNN", "Wice"] * (n // 4) + ["Wice", "AggreFact-CNN"] * (n // 4)),
        "label": labels,
        "pred": np.zeros(n, dtype=int),
        "score": np.zeros(n),
        "cover": labels * 0.9,
        "cover_pred": labels,
        "m57_ms": np.full(n, 100.0),
        "cover_ms": np.full(n, 50.0),
    }
    result = cover_eval.evaluate(rows, rounds=20)
    assert result["auroc"]["M57"] == 0.5 and result["auroc"]["max"] == 1.0
    assert result["bacc_gain"] == 0.5
    assert result["latency_ms"]["M57 plus cover p50"] == 150.0
    audit = {"pooled": {"signals": {"cover_score": {"admitted": True}}}}
    assert cover_eval.judge(result, audit, {"combined_agreement": 101, "required": 101})["go"]
    assert not cover_eval.judge(result, audit, {"combined_agreement": 100, "required": 101})["go"]


def test_gate_opens_only_when_no_sentence_holds_most_of_the_claim() -> None:
    assert not cover.spread(DOC, "Mr. Lund managed the harbour for nine years.")
    assert cover.spread(DOC, "Lund ran a ferry from the harbour opened in 1901.")
    assert cover.content_words("The cache_size is 5 MB, the CACHE.") == ["cache_size", "cache"]


def test_gated_cover_calls_the_premise_only_for_spread_sentences(monkeypatch: pytest.MonkeyPatch) -> None:
    seen: list[str] = []

    def check(claim: str, passages: list[str], **_: object) -> dict[str, object]:
        seen.append(passages[0])
        whole = passages[0] == DOC
        texts = ["Mr. Lund managed the harbour for nine years.", "Boats and a ferry served Norway in 1901."]
        sentences = [
            {"text": t, "verdict": "unsupported", "score": 0.2, "evidence": []} for t in (texts if whole else [claim])
        ]
        if not whole:
            sentences[0].update(verdict="supported", score=0.9)
        return {"verifier": "v", "sentences": sentences}

    monkeypatch.setitem(sys.modules, "lumen_verify", types.SimpleNamespace(check=check))
    monkeypatch.setattr(run, "importlib_version", lambda _: "0")
    probe = run.Probe("probe@x", {"gated_score": run.SIGNALS["gated_score"]})
    before = len(seen)
    signals = probe.check(DOC, "claim").signals
    assert signals == {"gated_score": 0.2, "gated_supported": 0.0, "gated_calls": 1.0}
    assert len(seen) - before == 2
