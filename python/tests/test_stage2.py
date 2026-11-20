from typing import Any, cast

from lumen_lab.llm import Llm
from lumen_lab.stage2 import (
    fallback_error,
    judge,
    overruled,
    paired,
    relabelled,
    report,
    shown_correct,
    shown_wrong,
    summarize,
)


def test_extractive_fallback_counts_as_an_error_so_the_case_is_retried() -> None:
    assert fallback_error({"generator": "extractive (provider unavailable)"})
    assert fallback_error({"generator": "groq/qwen/qwen3.8-27b"}) is None
    assert fallback_error(None) is None


CASES: dict[str, dict[str, Any]] = {
    "a": {"gold_spans": [{"start": 0}]},
    "b": {"gold_spans": [{"start": 0}]},
    "c": {"gold_spans": [{"start": 0}]},
    "u": {"gold_spans": []},
    "v": {"gold_spans": []},
}


def row(abstained: bool, verdict: str | None = None, error: str | None = None) -> dict[str, Any]:
    found: dict[str, Any] = {"abstained": abstained, "error": error}
    if verdict:
        found["judge"] = {"verdict": verdict, "reason": ""}
    return found


def test_summary_counts_shown_held_and_unanswerable_answers() -> None:
    rows = {
        "a": row(False, "correct"),
        "b": row(False, "incorrect"),
        "c": row(True, "correct"),
        "u": row(False),
        "v": row(True),
        "z": row(False, "correct"),
    }
    s = summarize(CASES, rows)
    assert (s.answerable, s.unanswerable, s.shown, s.correct, s.incorrect) == (3, 2, 2, 1, 1)
    assert (s.held_correct, s.shown_unanswerable, s.wrong, s.returned) == (1, 1, 2, 3)


def test_summary_leaves_errored_rows_out() -> None:
    s = summarize(CASES, {"a": row(False, "correct", error="timeout"), "b": row(False, "correct")})
    assert (s.answerable, s.shown, s.errors) == (1, 1, 1)


def test_paired_counts_discordant_cases_on_shared_rows_only() -> None:
    run = {"a": row(False, "correct"), "b": row(False, "correct"), "u": row(True), "c": row(False, "correct")}
    base = {"a": row(False, "correct"), "b": row(True, "correct"), "u": row(False), "c": row(False, error="x")}
    better = paired(CASES, run, base, shown_correct)
    assert (better.shared, better.gains, better.losses) == (3, 1, 0)
    safer = paired(CASES, run, base, shown_wrong)
    assert (safer.gains, safer.losses) == (0, 1)
    assert safer.p == 1.0


def test_audit_relabels_only_answerable_rows_of_its_eval_set() -> None:
    audit = [
        {"case_id": "u", "eval_set": "s", "answerable": True},
        {"case_id": "v", "eval_set": "s", "answerable": False},
        {"case_id": "w", "eval_set": "other", "answerable": True},
    ]
    assert relabelled(audit, "s") == {"u"}


def test_report_pairs_every_run_with_the_baseline_but_not_itself() -> None:
    runs = {"new": {"a": row(False, "correct")}, "old": {"a": row(True)}}
    text = report(CASES, runs, "old")
    assert "| new | 1 | shown and correct | 1 | 0 | 1 |" in text
    assert "| old | 1 | shown" not in text


class Replies:
    def __init__(self, *replies: str) -> None:
        self.replies = list(replies)
        self.limits: list[int] = []

    def chat(self, messages: list[dict[str, str]], temperature: float = 0.2, max_tokens: int = 600) -> str:
        self.limits.append(max_tokens)
        return self.replies.pop(0)


def test_judge_retries_a_cut_off_reply_with_more_room_and_gives_up_without_crashing() -> None:
    case = {"question": "q", "answer": "a"}
    retried = Replies('{"verdict": "corr', '{"verdict": "Correct", "reason": "same"}')
    assert judge(cast(Llm, retried), case, {"answer": "a"}, "e") == {"verdict": "correct", "reason": "same"}
    assert retried.limits == [200, 800]
    assert judge(cast(Llm, Replies("no", "still no")), case, {"answer": "a"}, "e") is None
    assert judge(cast(Llm, Replies('{"verdict": "maybe"}')), case, {"answer": "a"}, "e") == {
        "verdict": "incorrect",
        "reason": "",
    }


def test_hand_review_replaces_only_its_run_and_case() -> None:
    runs = {"new": {"a": row(False, "incorrect"), "b": row(False, "correct")}, "old": {"a": row(False, "incorrect")}}
    fixes = [
        {"run": "new", "case_id": "a", "eval_set": "s", "verdict": "correct", "note": "name is in the source"},
        {"run": "new", "case_id": "b", "eval_set": "other", "verdict": "incorrect", "note": ""},
        {"run": "old", "case_id": "a", "eval_set": "s", "verdict": "partial"},
    ]
    regraded = overruled(runs, fixes, "s")
    assert regraded["old"]["a"]["judge"] == {"verdict": "partial", "reason": ""}
    assert regraded["new"]["a"]["judge"] == {"verdict": "correct", "reason": "name is in the source"}
    assert regraded["new"]["b"] == runs["new"]["b"]
    assert runs["old"]["a"]["judge"]["verdict"] == "incorrect"
    assert runs["new"]["a"]["judge"]["verdict"] == "incorrect"
    assert summarize(CASES, regraded["new"]).correct == 2
