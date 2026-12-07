from __future__ import annotations

import pytest
from conftest import REPORT, fake_checker, needs_binary, report_with

from lumen_verify import assert_grounded, ground
from lumen_verify.grounding import passages_from

PASSAGE = "The cache is flushed when the server stops."


def test_every_sentence_supported_passes() -> None:
    result = assert_grounded(
        "x", [PASSAGE], checker=fake_checker(report_with("supported", "supported"))
    )
    assert result.grounded
    assert result.score == 1.0


def test_unsupported_sentence_fails_with_text_score_and_reason() -> None:
    checker = fake_checker(REPORT)
    with pytest.raises(AssertionError) as raised:
        assert_grounded("x", [PASSAGE], checker=checker)
    message = str(raised.value)
    assert "2 of 3 sentences are not grounded" in message
    assert '"The engine was written in 1999."' in message
    assert "[unsupported] score 0.333" in message
    assert "reasons: no_entailing_passage" in message
    assert "Each answer sentence links to its evidence." not in message


def test_abstention_fails_by_default_and_says_so() -> None:
    with pytest.raises(AssertionError) as raised:
        assert_grounded("x", [PASSAGE], checker=fake_checker(REPORT))
    message = str(raised.value)
    assert "[abstained] score 0.750" in message
    assert "reasons: low_margin" in message
    assert "closest passages: readme" in message


def test_abstention_can_be_allowed() -> None:
    checker = fake_checker(report_with("supported", "uncertain"))
    assert assert_grounded("x", [PASSAGE], allow_uncertain=True, checker=checker).grounded
    result = ground("x", [PASSAGE], checker=checker)
    assert not result.grounded
    assert result.failures[0].abstained


def test_min_score_fails_a_supported_sentence_below_it() -> None:
    report = report_with("supported")
    report["sentences"][0]["score"] = 0.6
    with pytest.raises(AssertionError, match="score 0.600"):
        assert_grounded("x", [PASSAGE], min_score=0.9, checker=fake_checker(report))


def test_empty_report_is_grounded() -> None:
    assert ground("", [PASSAGE], checker=fake_checker(report_with())).grounded


def test_passage_ids_are_unique() -> None:
    items = [("a", "one"), (None, "two"), ("a", "three")]
    assert [p["id"] for p in passages_from(items)] == ["a", "p2", "a#3"]


@needs_binary
def test_real_verifier_passes_and_fails(lexical: None) -> None:
    assert assert_grounded(PASSAGE, [PASSAGE]).grounded
    with pytest.raises(AssertionError, match="not grounded"):
        assert_grounded("The moon is made of cheese.", [PASSAGE])
