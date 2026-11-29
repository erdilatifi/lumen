from typing import Any

import pytest

from lumen_lab import stats, t9
from lumen_lab.reference import DataError


def item(*sentences: tuple[float, bool]) -> dict[str, Any]:
    return {"sentences": [{"support": s, "unsupported": u, "checkable": True} for s, u in sentences]}


def report(rid: str, *verdicts: tuple[str, float]) -> dict[str, Any]:
    return {
        "id": rid,
        "verifier": {"name": "lumen", "assurance": "high"},
        "sentences": [{"verdict": v, "score": s} for v, s in verdicts],
    }


def test_tally_releases_on_any_sentence_and_counts_released_flags() -> None:
    answers = [
        {"sentences": [{"support": 1.0, "flagged": False}, {"support": 0.2, "flagged": True}]},
        {"sentences": [{"support": 1.0, "flagged": True}]},
        {"sentences": [{"support": 0.5, "flagged": True}]},
    ]
    assert t9.tally(answers, 1.0) == (2, 1)
    assert t9.tally(answers, 0.1) == (3, 3)


def test_t9_certifies_a_clean_run_and_reports_the_certifiable_alpha() -> None:
    body = t9.t9([item((1.0, False))] * 100, 1.0)
    upper = stats.clopper_pearson_upper(0, 100, 0.05)
    assert (body["released"], body["errors"], body["met"]) == (100, 0, True)
    assert body["primary"]["upper"] == pytest.approx(upper)
    rows = body["primary"]["sensitivity"]
    assert [r["certified"] for r in rows] == [True, True, True]
    assert rows[2]["certifiable_alpha"] == pytest.approx(upper / 0.9)
    assert [r["certified"] for r in body["descriptive"]["sensitivity"]] == [False, False, False]


def test_t9_misses_when_errors_are_released() -> None:
    body = t9.t9([item((1.0, True))] * 5 + [item((1.0, False))] * 45, 1.0)
    assert (body["released"], body["errors"], body["met"]) == (50, 5, False)
    assert body["primary"]["sensitivity"][0]["certifiable_alpha"] > 0.05
    text = t9.markdown(body | {"label_type": "human"})
    assert "missed (not certifiable)" in text and "| certified | 0.05 | 0.05 |" in text


def test_verdict_check_finds_one_changed_verdict() -> None:
    reports = [report("a", ("supported", 0.91234)), report("b", ("unsupported", 0.1))]
    frozen = t9.freeze({"fit": ("fit.requests.jsonl", reports)})
    assert t9.differences(frozen, "fit", [report("a", ("supported", 0.9121)), reports[1]]) == []
    changed = [reports[0], report("b", ("supported", 0.1))]
    assert t9.differences(frozen, "fit", changed) == ["fit: verdicts changed for b"]
    assert t9.differences(frozen, "fit", reports[:1]) == ["fit: no report for b"]


def test_verdict_check_flags_a_different_verifier() -> None:
    reports = [report("a", ("supported", 0.9))]
    frozen = t9.freeze({"fit": ("r", reports)})
    other = [dict(reports[0], verifier={"name": "lumen", "assurance": "standard"})]
    assert t9.differences(frozen, "fit", other) == ["fit: the verifier block differs from the frozen run"]
    with pytest.raises(DataError, match="2 different verifier blocks"):
        t9.binding(reports + other)


def escalated(rid: str, count: int, sha: str | None) -> dict[str, Any]:
    escalation = {"backend": "nli", "backend_sha256": sha, "low": 0.2, "high": 0.8, "escalated": count}
    return dict(report(rid, ("supported", 0.9)), verifier={"name": "lumen", "escalation": escalation})


def test_binding_ignores_escalation_counts_and_unloaded_backends() -> None:
    same = [escalated("a", 0, None), escalated("b", 2, "abc"), escalated("c", 1, "abc")]
    assert len({t9.binding(same), t9.binding(same[1:])}) == 1
    with pytest.raises(DataError, match="2 different escalation backends"):
        t9.binding([*same, escalated("d", 1, "def")])
