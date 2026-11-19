from lumen_lab import slots


def answered(question: str, shown: str, answerable: bool, correct: bool, missing: list[str]) -> dict[str, object]:
    return {
        "reason": "answered",
        "question": question,
        "shown": shown,
        "answerable": answerable,
        "correct": correct,
        "missing_slots": missing,
    }


def test_crude_check_flags_numeric_questions_answered_without_digits() -> None:
    assert slots.crude({"question": "How many retries are allowed?", "shown": "Retries are capped."})
    assert not slots.crude({"question": "How many retries are allowed?", "shown": "Three, capped at 3."})
    assert not slots.crude({"question": "How do I enable TLS?", "shown": "Set the flag."})


def test_tradeoff_counts_losses_and_catches_per_check() -> None:
    rows = [
        answered("How many retries?", "Retries are capped.", True, True, []),
        answered("How many retries?", "Retries are capped.", False, False, ["retries"]),
        answered("What is the timeout?", "It is 30 seconds.", True, False, ["timeout"]),
        {"reason": "missing_slot", "answerable": True, "missing_slots": ["x"]},
    ]
    result = slots.tradeoff(rows)
    crude = result["crude number check (M8)"]
    typed = result["typed slots"]
    assert (crude.answered, crude.flagged, crude.correct_lost, crude.unanswerable_caught) == (3, 2, 1, 1)
    assert (typed.flagged, typed.correct_lost, typed.wrong_caught, typed.unanswerable_caught) == (2, 0, 1, 1)
    assert "typed slots | 2/3 | 0 | 1 | 1" in slots.table(result)
