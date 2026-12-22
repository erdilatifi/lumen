import json
from typing import Any, cast

import httpx
import pytest

from lumen_lab.llm import Llm
from lumen_lab.testset import (
    Doc,
    answered_in,
    audit,
    candidates,
    index,
    llm_cases,
    locate,
    near_duplicate,
    nearest,
    paragraphs,
    split_of,
    template_cases,
)

TEXT = (
    "# Ownership\n\nOwnership is a set of rules that govern how a Rust program manages memory. "
    "Each value in Rust has an owner and there can only be one owner at a time.\n\n"
    '```rust\nlet s = String::from("hello");\n```\n\n'
    "## Moves\n\nAssigning a heap value to another variable moves it and invalidates the original binding.\n"
)


def test_candidates_skip_code_and_headings() -> None:
    doc = Doc("d", "a.md", TEXT)
    found = [doc.text[s:e] for s, e in candidates(doc)]
    assert found[0].startswith("Ownership is a set of rules")
    assert not any("String::from" in f or f.startswith("#") for f in found)


def test_locate_exact_and_fuzzy() -> None:
    doc = Doc("d", "a.md", TEXT)
    exact = locate(doc, "Each value in Rust has an owner and there can only be one owner at a time.", 0)
    assert exact is not None and doc.text[exact[0] : exact[1]].startswith("Each value")
    fuzzy = locate(doc, "Assigning a heap value to another variable moves it and invalidates the original", 0)
    assert fuzzy is not None and doc.text[fuzzy[0] : fuzzy[1]].startswith("Assigning")
    wrapped = Doc("w", "w.md", "First, we extract the module to its own file. Remove the\ncode inside the braces.")
    found = locate(wrapped, "Remove the code inside the braces.", 0)
    assert found is not None and wrapped.text[found[0] : found[1]] == "Remove the\ncode inside the braces."


def test_template_cases_have_valid_spans_and_unanswerables() -> None:
    doc = Doc("d", "a.md", TEXT)
    alien = Doc("x", "b.md", "# Tokio\n\nThe runtime schedules asynchronous tasks across worker threads in a pool.\n")
    cases = template_cases([doc], [alien], per_corpus=4)
    answerable = [c for c in cases if c.kind == "factual"]
    assert answerable
    for c in answerable:
        g = c.gold_spans[0]
        assert doc.text[g["start"] : g["end"]] == c.answer
    assert any(c.kind == "unanswerable" and not c.gold_spans for c in cases)


def test_split_is_stable_and_duplicates_detected() -> None:
    assert split_of("src/ch01.md") == split_of("src/ch01.md")
    assert near_duplicate("What is ownership in Rust programs?", ["What is ownership in Rust programs today?"])
    assert not near_duplicate("How do lifetimes work?", ["What is a trait object?"])


class Scripted:
    def __init__(self, replies: list[Any]) -> None:
        self.replies = replies
        self.prompts: list[str] = []

    def chat(self, messages: list[dict[str, str]], temperature: float = 0.2, max_tokens: int = 600) -> str:
        self.prompts.append(messages[-1]["content"])
        reply = self.replies.pop(0)
        if isinstance(reply, Exception):
            raise reply
        return reply if isinstance(reply, str) else json.dumps(reply)


def scripted(*replies: Any) -> Llm:
    return cast(Llm, Scripted(list(replies)))


def test_paragraphs_group_short_blocks_and_cover_the_text() -> None:
    doc = Doc("d", "a.md", TEXT)
    small = paragraphs(doc, words=10)
    assert len(small) > 1
    assert all(doc.text[p.start : p.start + len(p.text)] == p.text for p in small)
    assert [p.text for p in paragraphs(doc, words=10_000)] == [TEXT]
    code = Doc("c", "c.rs", "\n".join(f"    let value_{i} = compute(value_{i - 1});" for i in range(400)))
    pieces = paragraphs(code, words=10_000, chars=500)
    assert len(pieces) > 1 and max(len(p.text) for p in pieces) < 600
    assert "".join(p.text for p in pieces) == code.text


def test_nearest_ranks_by_rare_shared_words() -> None:
    docs = [
        Doc("a", "a.md", TEXT),
        Doc("b", "b.md", "# Tokio\n\nThe runtime schedules asynchronous tasks across worker threads in a pool.\n"),
    ]
    found = index(docs)
    top = nearest(found, "How does the runtime schedule asynchronous worker tasks?", k=1)
    assert [p.doc.id for p in top] == ["b"]
    assert nearest(found, "zebra giraffe") == []
    numbered = index([Doc("a", "a.md", "Listing 17-24 shows a loop."), Doc("b", "b.md", "Listing 17-25 shows a loop.")])
    assert [p.doc.id for p in nearest(numbered, "What is Listing 17-25 called?", k=1)] == ["b"]


def test_answered_in_locates_the_quote() -> None:
    doc = Doc("d", "a.md", TEXT)
    passages = paragraphs(doc, words=10)
    quote = "Each value in Rust has an owner and there can only be one owner at a time."
    hit = answered_in(scripted({"answered": True, "quote": quote}), "How many owners can a value have?", passages)
    assert hit is not None and hit[1] == quote and hit[0].doc.id == "d"
    assert answered_in(scripted({"answered": False, "quote": ""}), "What is a lifetime?", passages) is None
    assert answered_in(scripted(), "Anything?", []) is None
    with pytest.raises(ValueError):
        answered_in(scripted("[1, 2]"), "Anything?", passages)


def test_unanswerable_questions_answered_elsewhere_are_rejected() -> None:
    doc = Doc("d", "a.md", TEXT)
    owner = "Each value in Rust has an owner and there can only be one owner at a time."
    llm = scripted(
        {"question": "How many owners can a Rust value have at once?", "quotes": []},
        {"answered": True, "quote": owner},
        {"question": "Which garbage collector does Rust ship with?", "quotes": []},
        {"answered": False, "quote": ""},
    )
    cases, rejected = llm_cases([doc], llm, per_corpus=1, mix={"unanswerable": 1.0})
    assert [c.question for c in cases] == ["Which garbage collector does Rust ship with?"]
    assert cases[0].kind == "unanswerable" and cases[0].gold_spans == []
    assert rejected["answered"] == 1
    unsure = scripted(
        {"question": "Does Rust have a garbage collector?", "quotes": []},
        "[1]",
        {"question": "Which garbage collector does Rust ship with?", "quotes": []},
        {"answered": False, "quote": ""},
    )
    cases, rejected = llm_cases([doc], unsure, per_corpus=1, mix={"unanswerable": 1.0})
    assert len(cases) == 1 and rejected["unchecked"] == 1


def test_audit_keeps_reviewed_rows_and_records_unparsed_replies() -> None:
    doc = Doc("d", "a.md", TEXT)
    owner = "Each value in Rust has an owner and there can only be one owner at a time."
    cases = [
        {"id": "kept", "question": "Is Rust garbage collected?"},
        {"id": "hit", "question": "How many owners can a Rust value have?"},
        {"id": "miss", "question": "Which garbage collector does Rust ship with?"},
        {"id": "bad", "question": "What does ownership govern?"},
    ]
    previous = [
        {"case_id": "kept", "eval_set": "s", "answerable": True, "quote": "x", "reviewed": "assistant"},
        {"case_id": "old", "eval_set": "other", "answerable": False},
    ]
    request = httpx.Request("POST", "http://llm/chat/completions")
    too_large = httpx.HTTPStatusError("413", request=request, response=httpx.Response(413, request=request))
    cases.append({"id": "large", "question": "What does ownership govern in memory?"})
    llm = scripted({"answered": True, "quote": owner}, {"answered": False, "quote": ""}, "not json", too_large)
    rows = {r["case_id"]: r for r in audit(llm, index([doc]), cases, "s", previous)}
    assert rows["large"]["answerable"] is False and "413" in rows["large"]["error"]
    assert rows["kept"] == previous[0] and rows["old"] == previous[1]
    assert rows["hit"]["answerable"] and rows["hit"]["located"] and rows["hit"]["source"] == "a.md"
    assert rows["miss"]["answerable"] is False and "error" not in rows["miss"]
    assert rows["bad"]["answerable"] is False and rows["bad"]["error"]


def test_a_question_from_an_earlier_file_is_not_written_again() -> None:
    doc = Doc("d", "a.md", TEXT)
    reply = {"question": "Which garbage collector does Rust ship with?", "quotes": []}
    llm = scripted(reply, {"answered": False, "quote": ""})
    cases, _ = llm_cases([doc], llm, per_corpus=1, mix={"unanswerable": 1.0})
    assert [c.question for c in cases] == [reply["question"]]
    llm = scripted(reply, {"answered": False, "quote": ""})
    cases, rejected = llm_cases([doc], llm, per_corpus=1, mix={"unanswerable": 1.0}, avoid=[reply["question"]])
    assert cases == [] and rejected["duplicate"] >= 1
