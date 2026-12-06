import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from lumen_lab import exact, exactmeasure
from lumen_lab.exactmeasure import Case, Outcome

QUOTE = "The cache is flushed when the server stops."


def request(answer: str, passages: list[str], rid: str = "a") -> dict[str, Any]:
    return {
        "format": "lumen-verify/0.1",
        "id": rid,
        "answer": answer,
        "passages": [{"id": f"p{i}", "text": t} for i, t in enumerate(passages, 1)],
    }


def report_for(req: dict[str, Any]) -> dict[str, Any]:
    rows = []
    for start, end in exact.sentences(str(req["answer"])):
        d = exact.decide(req, (start, end))
        rows.append(
            {
                "start": start,
                "end": end,
                "verdict": d.verdict,
                "score": d.score,
                "reasons": list(d.reasons),
                "evidence": [
                    {"passage": e.passage, "start": e.start, "end": e.end, "quote": e.quote} for e in d.evidence
                ],
            }
        )
    return {"id": req["id"], "sentences": rows}


def test_upper_bound_matches_hand_values() -> None:
    assert exactmeasure.rate(0, 299)["u"] == pytest.approx(0.00997, abs=1e-4)
    assert exactmeasure.rate(0, 50)["u"] == pytest.approx(0.0582, abs=1e-3)
    assert exactmeasure.rate(1, 100)["p"] == 0.01


@pytest.mark.parametrize(
    ("k", "n", "want"),
    [
        (0, 299, "confirmed"),
        (0, 100, "within target, not confirmed"),
        (1, 100, "within target, not confirmed"),
        (2, 100, "missed"),
        (0, 49, "inconclusive"),
        (0, 0, "inconclusive"),
    ],
)
def test_decision_rule_classes(k: int, n: int, want: str) -> None:
    assert exactmeasure.decision(k, n) == want


def test_zero_released_is_inconclusive_without_division() -> None:
    body = exactmeasure.half([Case("a", 0, True, "negation", {})], [Outcome(True, False, ("context_negation",))])
    assert body["t10"] == {"k": 0, "n": 0, "p": None, "u": 1.0}
    assert body["decision"] == "inconclusive"
    assert body["wording"] == "0 of 0 released quotes were context errors (n/a; one-sided 95% upper bound 100.0%)"


def cases(errors: int, clean: int) -> list[Case]:
    return [Case(f"e{i}", 0, True, "scope", {}) for i in range(errors)] + [
        Case(f"c{i}", 0, False, "clean", {}) for i in range(clean)
    ]


def test_utility_floor_counts_dropped_clean_items_as_held() -> None:
    items = cases(2, 4)
    released = (
        [Outcome(True, False, ("context_scope",))] * 2
        + [Outcome(True, True, ())] * 2
        + [Outcome(True, False, ("not_verbatim",))] * 2
    )
    body = exactmeasure.constructed_half(items, released, clean_dropped=1)
    assert body["utility"] == {"released_clean": 2, "clean": 5, "share": 0.4}
    assert body["decision"] == "fails the utility floor"
    assert body["t10_decision"] == "inconclusive"
    assert body["miss_rate"]["k"] == 0 and body["miss_rate"]["n"] == 2
    assert body["held_by_cause"] == {"clean": 2, "scope": 2}
    passing = exactmeasure.constructed_half(items, released, clean_dropped=0)
    assert passing["decision"] == "inconclusive"


def test_parity_failures_are_not_released_and_listed() -> None:
    items = cases(1, 1)
    body = exactmeasure.half(items, [Outcome(False, False, ("parity",)), Outcome(True, True, ())])
    assert body["parity"] == {"agree": 1, "items": 2}
    assert body["parity_failures"] == ["e0"]
    assert body["t10"]["k"] == 0 and body["t10"]["n"] == 1


def test_natural_half_needs_five_labelled_errors() -> None:
    released = [Outcome(True, True, ())] * 10
    few = exactmeasure.natural_half(cases(4, 6), released)
    assert few["decision"] == "uninformative: no errors to miss"
    assert few["base_rate"]["p"] == 0.4
    enough = exactmeasure.natural_half(cases(5, 5), released)
    assert enough["decision"] == enough["t10_decision"] == "inconclusive"


def test_pooled_adds_counts_and_carries_its_label() -> None:
    a = exactmeasure.half(cases(1, 30), [Outcome(True, True, ())] * 31)
    b = exactmeasure.half(cases(0, 30), [Outcome(True, True, ())] * 30)
    pooled = exactmeasure.pooled(a, b)
    assert pooled["t10"]["k"] == 1 and pooled["t10"]["n"] == 61
    assert pooled["label"] == exactmeasure.POOLED


def test_group_secondary_counts_groups_not_sentences() -> None:
    rows = [("g1", True), ("g1", True), ("g1", False), ("g2", False), ("g3", False)]
    body = exactmeasure.secondary(rows)
    assert body["sentences"] == {"errors": 2, "released": 5, "rate": 0.4}
    assert body["groups"]["k"] == 1 and body["groups"]["n"] == 3


def test_outcome_releases_only_a_faithful_supported_sentence() -> None:
    req = request(f"{QUOTE} The moon is cheese.", [QUOTE])
    report = report_for(req)
    assert exactmeasure.outcome(req, report, 0) == Outcome(True, True, ())
    assert exactmeasure.outcome(req, report, 1).released is False
    report["sentences"][0]["evidence"][0]["start"] += 1
    assert exactmeasure.outcome(req, report, 0) == Outcome(False, False, ("parity",))
    assert exactmeasure.outcome(req, {"type": "/problems/verify/invalid-request"}, 0).reasons == ("failed",)


def test_labelled_needs_content_in_the_overlap() -> None:
    record = {"answer": "Alpha beta gamma. Delta epsilon.", "spans": [{"start": 16, "end": 25}]}
    assert exactmeasure.labelled(record, 18, 32) is True
    assert exactmeasure.labelled({**record, "spans": [{"start": 16, "end": 18}]}, 18, 32) is False


def test_coverage_excludes_answers_without_checkable_sentences() -> None:
    reports = [
        {"id": "a", "sentences": [{"verdict": "supported", "reasons": []}, {"verdict": "uncertain", "reasons": ["x"]}]},
        {"id": "b", "sentences": [{"verdict": "supported", "reasons": []}]},
        {"id": "c", "sentences": [{"verdict": "uncertain", "reasons": ["not_checkable"]}]},
        {"id": "d", "type": "/problems/verify/too-large"},
    ]
    body = exactmeasure.coverage(reports, ["b", "c"])
    every = body["all"]
    assert (every["answers_checkable"], every["answers_excluded"], every["answers_failed"]) == (2, 1, 1)
    assert (every["sentences_released"], every["sentences_checkable"]) == (2, 3)
    assert (every["answers_fully_released"], every["answers_some_released"]) == (1, 2)
    assert body["primary"]["answers"] == 2 and body["primary"]["share_answers_fully_released"] == 1.0
    assert body["label_type"] == "measured"


def test_recheck_files_reports_tampering(tmp_path: Path) -> None:
    req = request(QUOTE, [QUOTE])
    report = report_for(req)
    requests, reports = tmp_path / "q.jsonl", tmp_path / "r.jsonl"
    requests.write_text(json.dumps(req) + "\n", encoding="utf-8")
    reports.write_text(json.dumps(report) + "\n", encoding="utf-8")
    assert exactmeasure.recheck_files(requests, reports) == []
    report["sentences"][0]["verdict"] = "uncertain"
    reports.write_text(json.dumps(report) + "\n", encoding="utf-8")
    assert len(exactmeasure.recheck_files(requests, reports)) == 1
    reports.write_text("", encoding="utf-8")
    assert exactmeasure.recheck_files(requests, reports) == ["1 requests and 0 reports"]


def test_pin_refuses_dirty_exact_paths(tmp_path: Path) -> None:
    def git(*args: str) -> None:
        subprocess.run(["git", "-C", str(tmp_path), *args], check=True, capture_output=True)

    git("init", "-q")
    git("config", "user.email", "t@example.com")
    git("config", "user.name", "t")
    cues = tmp_path / "configs" / "exact-cues.json"
    cues.parent.mkdir()
    cues.write_text("{}", encoding="utf-8")
    git("add", ".")
    git("commit", "-q", "-m", "freeze")
    pinned = exactmeasure.pin(tmp_path)
    assert pinned["commit"] == pinned["rule_freeze"]
    cues.write_text('{"x": 1}', encoding="utf-8")
    with pytest.raises(exactmeasure.Dirty):
        exactmeasure.pin(tmp_path)
