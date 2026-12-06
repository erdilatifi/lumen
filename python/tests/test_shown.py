from typing import Any, cast

from lumen_lab.client import Lumen
from lumen_lab.shown import DEFAULT_ABSTAIN, Shown, graded, shown_answer
from lumen_lab.stage2 import answer
from lumen_lab.trust import row


def done(**over: Any) -> dict[str, Any]:
    return {"type": "done", "answer": "draft. extra.", "verified_answer": None, "abstained": False, **over}


def test_verified_shows_only_checked_text_and_never_the_draft() -> None:
    assert shown_answer([done(status="verified", verified_answer="draft.")]) == Shown("draft.", "verified")
    assert shown_answer([done(status="verified")]) == Shown("", "verified")


def test_provisional_and_legacy_done_show_the_draft() -> None:
    assert shown_answer([done(status="provisional")]) == Shown("draft. extra.", "provisional")
    assert shown_answer([done()]) == Shown("draft. extra.", "provisional")


def test_abstained_shows_the_notice() -> None:
    abstain = {"type": "abstain", "reason": "unsupported_answer", "message": "Too weak."}
    assert shown_answer([abstain, done(status="abstained", abstained=True)]) == Shown("Too weak.", "abstained")
    assert shown_answer([done(abstained=True)]) == Shown(DEFAULT_ABSTAIN, "abstained")


def test_failed_error_and_cut_streams_show_nothing() -> None:
    assert shown_answer([done(status="failed", error="cut")]) is None
    assert shown_answer([{"type": "error", "message": "boom"}, done(status="verified")]) is None
    assert shown_answer([{"type": "retrieval"}]) is None


def test_graded_prefers_shown_and_falls_back_to_the_draft_for_old_rows() -> None:
    assert graded({"answer": "draft.", "shown": ""}) == ""
    assert graded({"answer": "draft."}) == "draft."


def test_trust_row_counts_a_failed_run_as_an_error() -> None:
    case = {"id": "c", "question": "q", "gold_spans": [{"document_id": "d", "start": 0, "end": 5}]}
    r = row("s", case, [done(status="failed", error="cut", confidence=0.9)])
    assert r["reason"] == "error" and not r["answered"] and r["shown"] == ""


class Client:
    def __init__(self, events: list[dict[str, Any]]) -> None:
        self.events = events

    def post(self, path: str, body: dict[str, Any]) -> list[dict[str, Any]]:
        return self.events


def ask(events: list[dict[str, Any]]) -> dict[str, Any]:
    case = {"id": "c", "kind": "k", "split": "dev", "question": "q"}
    return answer(cast(Lumen, Client(events)), "docs", case, "mock", None)


def test_stage2_grades_the_shown_answer_and_records_failures() -> None:
    base = {"confidence": 0.5, "coverage": None, "generator": "mock"}
    verified = ask([done(status="verified", verified_answer="draft.", **base)])
    assert verified["answer"] == "draft. extra." and verified["shown"] == "draft." and verified["error"] is None
    failed = ask([done(status="failed", error="cut", **base)])
    assert failed["status"] == "failed" and failed["error"] == "cut" and failed["shown"] == ""
    assert ask([])["error"] == "the answer stream ended before it finished"
