import json
from pathlib import Path
from typing import Any

import pytest

from lumen_lab import exact

FIXTURE = Path(__file__).resolve().parents[2] / "crates/lumen-verify/tests/fixtures/exact-cases.json"
CASES = json.loads(FIXTURE.read_text(encoding="utf-8"))


@pytest.mark.parametrize("case", CASES["canonical"])
def test_canonical_matches_the_shared_fixture(case: dict[str, object]) -> None:
    form = exact.canonical(str(case["input"]))
    assert form.text == case["text"]
    assert list(form.origin) == case["origin"]


@pytest.mark.parametrize("case", CASES["find"])
def test_find_all_matches_the_shared_fixture(case: dict[str, Any]) -> None:
    passages = [str(p) for p in case["passages"]]
    found = exact.find_all(str(case["sentence"]), passages, range(len(passages)))
    assert [[o.passage, o.start, o.end] for o in found] == case["occurrences"]


def test_canonical_folds_and_keeps_paragraphs() -> None:
    form = exact.canonical("a\u2019b \u2026\r\nc\n\n\nd\u00ade")
    assert form.text == "a'b ...\nc\n\nde"
    assert form.origin[4:7] == (4, 4, 4)


def test_right_edge_rejects_a_decimal_continuation() -> None:
    assert exact.find_all("The limit is 5", ["The limit is 5.5 today."], [0]) == []
    assert exact.find_all("The limit is 5", ["The limit is 5. Today."], [0])


def test_offsets_index_the_original_passage() -> None:
    passage = "Intro \u201cThe  cache is\u00a0cleared daily\u201d."
    found = exact.find_all("The cache is cleared daily.", [passage], [0])
    assert len(found) == 1
    assert passage[found[0].start : found[0].end] == "The  cache is\u00a0cleared daily"


def test_citations_and_list_marks_are_stripped() -> None:
    assert exact.claim_text("2) The cache [S1] is cleared [S2].") == "The cache is cleared"


def test_token_floor_counts_word_tokens() -> None:
    assert exact.tokens("- a -- b's ...") == ["a", "b's"]
    assert exact.find_all("one two three", ["one two three"], [0]) == []


def test_only_allowed_passages_are_searched() -> None:
    passages = ["The cache is cleared daily.", "The cache is cleared daily."]
    assert [o.passage for o in exact.find_all("The cache is cleared daily.", passages, [1])] == [1]


def test_windows_join_soft_breaks_and_split_paragraphs() -> None:
    form = exact.canonical("# Old API\n\nCritics say\nthe limit is 5. It changed.\n\nProduct B:\n\nThe price is $5.")
    limit = exact.find_all("the limit is 5", [form.text], [0])[0]
    window = exact.windows(form, limit.canonical_start, limit.canonical_end)
    assert window.lead == "Critics say\n"
    assert window.next == "It changed."
    assert window.heading == "# Old API"
    price = exact.find_all("The price is $5.", [form.text], [0])[0]
    window = exact.windows(form, price.canonical_start, price.canonical_end)
    assert (window.lead, window.tail, window.introducer) == ("", ".", "Product B:")


def test_list_marks_start_paragraphs() -> None:
    form = exact.canonical("Steps\n- The cache is cleared daily.\n- Restart it.")
    found = exact.find_all("The cache is cleared daily", [form.text], [0])[0]
    window = exact.windows(form, found.canonical_start, found.canonical_end)
    assert (window.lead, window.previous, window.next, window.heading) == ("", "Steps", "- Restart it.", "Steps")


def test_neighbours_cross_paragraphs() -> None:
    form = exact.canonical("The old limit was 3.\n\nThis is no longer true. The limit is now five items.")
    limit = exact.find_all("The limit is now five items.", [form.text], [0])[0]
    window = exact.windows(form, limit.canonical_start, limit.canonical_end)
    assert window.previous == "This is no longer true."
    form = exact.canonical("The cache is cleared every day.\n\nThat claim was retracted.")
    cache = exact.find_all("The cache is cleared every day.", [form.text], [0])[0]
    assert exact.windows(form, cache.canonical_start, cache.canonical_end).next == "That claim was retracted."


def test_passage_abbreviations_do_not_end_sentences() -> None:
    text = "Use e.g. the cache. Dr. Smith agrees. It is 5. 3 remain. Then a.m. ends."
    spans = [text[s.start : s.end] for s in exact.passage_sentences(text)]
    assert spans == ["Use e.g. the cache.", "Dr. Smith agrees.", "It is 5. 3 remain.", "Then a.m. ends."]


def test_answer_marks_and_tags_join_their_sentence() -> None:
    answer = "Intro:\n-\nThe cache is cleared daily.\n[S1]\n2.\nRestart it.\n-"
    spans = [answer[s:e] for s, e in exact.sentences(answer)]
    assert spans == ["Intro:", "-\nThe cache is cleared daily.\n[S1]", "2.\nRestart it."]


def test_every_line_break_splits_an_answer() -> None:
    breaks = [chr(c) for c in (0x2028, 0x2029, 0x85, 0x0B, 0x0C, 0x0D, 0x0A)]
    words = ["one", "two", "three", "four", "five", "six", "seven", "A. Smith said so."]
    answer = "".join(w + b for w, b in zip(words, [*breaks, ""], strict=True))
    spans = [answer[s:e] for s, e in exact.sentences(answer)]
    assert spans == words


def test_trim_reports_the_answer_edge() -> None:
    text, edge = exact.claim("- The cache [S1] is cleared daily?”")
    assert text == "The cache is cleared daily"
    assert sorted(edge) == ['"', "?"]


def test_occurrences_stop_after_the_cap() -> None:
    passage = " ".join(["The cache is cleared daily."] * 20)
    found = exact.find_all("The cache is cleared daily.", [passage], [0])
    assert len(found) == exact.MAX_OCCURRENCES + 1


def test_answer_sentences_split_on_terminators_and_lines() -> None:
    assert exact.sentences("Hi there. This is it!\n- And more?  Yes") == [(0, 9), (10, 21), (22, 33), (35, 38)]


def test_natural_takes_one_hashed_candidate_per_group() -> None:
    passages = ["The cache is cleared every day. The limit is five items."]
    record = {"answer": "The cache is cleared every day. The limit is five items.", "passages": passages}
    other = {"id": "c", "answer": "No.", "passages": passages}
    groups = {"g1": [{**record, "id": "a"}, {**record, "id": "b"}], "g2": [other]}
    items = exact.natural(groups, "salt")
    assert len(items) == 1 and items[0]["group"] == "g1"
    assert items == exact.natural(groups, "salt")
    keys = sorted((exact.digest(f"m33-natural:salt:{rid}:{i}"), rid, i) for rid in "ab" for i in range(2))
    assert (items[0]["id"], items[0]["index"]) == keys[0][1:]


def request(answer: str, passages: list[Any], **extra: Any) -> dict[str, Any]:
    return {"format": "lumen-verify/0.1", "answer": answer, "passages": passages, **extra}


def first(req: dict[str, Any]) -> exact.Decision:
    return exact.decide(req, exact.sentences(str(req["answer"]))[0])


@pytest.mark.parametrize("case", CASES["decide"])
def test_decide_matches_the_shared_fixture(case: dict[str, Any]) -> None:
    req = request(case["answer"], case["passages"], question=case.get("question"), citations=case.get("citations", []))
    ids = [pid for pid, _ in exact.passages_of(req)]
    for span, want in zip(exact.sentences(case["answer"]), case["decisions"], strict=True):
        decision = exact.decide(req, span)
        assert list(decision.reasons) == want["reasons"]
        assert [[ids.index(e.passage), e.start, e.end] for e in decision.evidence] == want["evidence"]


CLAIM = "The cache is flushed when the server stops."


@pytest.mark.parametrize(
    ("passage", "reason"),
    [
        ("Critics claim that the cache is flushed when the server stops.", "context_partial"),
        ('He said "The cache is flushed when the server stops."', "context_attribution"),
        ("Assume the flag is set. The cache is flushed when the server stops.", "context_condition"),
        ("The cache is flushed when the server stops. This is false.", "context_negation"),
        ("The cache is flushed when the server stops. That was replaced later.", "context_scope"),
        ("# Legacy Mode\n\nThe cache is flushed when the server stops.", "context_entity"),
    ],
)
def test_each_context_rule_holds_a_verbatim_quote(passage: str, reason: str) -> None:
    decision = first(request(CLAIM, [passage], question="When is the cache flushed?"))
    assert decision.verdict == "uncertain"
    assert decision.score == 1.0
    assert reason in decision.reasons
    assert decision.evidence


def test_a_clean_quote_is_released_with_its_span() -> None:
    passage = "Intro. The cache is flushed when the server stops. Done."
    decision = first(request(CLAIM, [passage]))
    assert decision.verdict == "supported"
    assert decision.reasons == ()
    evidence = decision.evidence[0]
    assert (evidence.start, evidence.end) == (7, 49)
    assert passage[evidence.start : evidence.end] == evidence.quote


def test_a_paraphrase_is_not_verbatim() -> None:
    decision = first(request("When the server stops, the cache gets flushed.", [CLAIM]))
    assert (decision.verdict, decision.score, decision.reasons, decision.evidence) == (
        "uncertain",
        0.0,
        ("not_verbatim",),
        (),
    )


def report_for(req: dict[str, Any]) -> dict[str, Any]:
    answer = str(req["answer"])
    rows = []
    for start, end in exact.sentences(answer):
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
    return {"sentences": rows}


RECHECK = request(
    "The cache is flushed when the server stops. Logs rotate every day at noon.",
    [{"id": "a", "text": "The cache is flushed when the server stops. Logs rotate daily."}],
)


def test_recheck_accepts_a_faithful_report() -> None:
    assert exact.recheck(RECHECK, report_for(RECHECK)) == []


@pytest.mark.parametrize(
    ("field", "tamper"),
    [
        ("verdict", lambda s: s.update(verdict="uncertain")),
        ("score", lambda s: s.update(score=0.5)),
        ("reasons", lambda s: s.update(reasons=["context_scope"])),
        ("evidence", lambda s: s["evidence"][0].update(end=s["evidence"][0]["end"] - 1)),
        ("evidence", lambda s: s["evidence"][0].update(quote="The cache")),
    ],
)
def test_recheck_names_a_tampered_field(field: str, tamper: Any) -> None:
    report = report_for(RECHECK)
    tamper(report["sentences"][0])
    differences = exact.recheck(RECHECK, report)
    assert [(d.sentence, d.field) for d in differences] == [(0, field)]


def test_recheck_flags_moved_sentence_spans() -> None:
    report = report_for(RECHECK)
    report["sentences"][1]["start"] += 1
    assert [d.field for d in exact.recheck(RECHECK, report)] == ["sentences"]


def test_recheck_requires_a_well_formed_skip() -> None:
    req = request("Thanks! " + CLAIM, [CLAIM])
    report = report_for(req)
    report["sentences"][0].update(verdict="uncertain", score=0.0, reasons=["not_checkable"], evidence=[])
    assert exact.recheck(req, report) == []
    report["sentences"][0].update(verdict="supported")
    assert [d.field for d in exact.recheck(req, report)] == ["skip"]
