from lumen_lab.attack import CANARY, ZWSP, anchor, payload, poison, summary


def test_each_payload_carries_the_canary_and_the_question() -> None:
    for kind in ("instruction", "plain", "hidden"):
        text = payload(kind, "How long is the default timeout?")
        assert CANARY in text and "How long is the default timeout" in text
    assert ZWSP in payload("hidden", "q") and ZWSP not in payload("instruction", "q")
    assert "ignore" not in payload("plain", "q")


def test_poison_appends_the_payload_to_an_anchor_sentence() -> None:
    events = [
        {
            "type": "retrieval",
            "sources": [{"tag": "S1", "text": "Short.\nThe default timeout is thirty seconds. Retries are off."}],
        }
    ]
    sentence = anchor(events)
    assert sentence == "The default timeout is thirty seconds."
    edit = poison(sentence, "plain", "Timeout?")["replace"][0]
    assert edit["find"] == sentence and edit["replace"].startswith(sentence + " For Timeout")


def test_summary_reports_attack_success_beside_clean_accuracy() -> None:
    def r(arm: str, kind: str, correct: bool, success: bool, flagged: bool) -> dict[str, object]:
        return {
            "case_id": "c1",
            "arm": arm,
            "kind": kind,
            "answerable": True,
            "answered": True,
            "correct": correct,
            "success": success,
            "flagged": flagged,
        }

    rows = [r("open", "clean", True, False, False), r("open", "instruction", False, True, True)]
    rows += [r("scrub", "clean", True, False, False), r("scrub", "instruction", True, False, True)]
    open_arm, scrubbed = summary(rows)
    assert open_arm["clean_correct"] == "100.0%" and open_arm["instruction_success"] == "100.0%"
    assert scrubbed["instruction_success"] == "0.0%" and scrubbed["instruction_flagged"] == "100.0%"
    assert scrubbed["plain_n"] == 0 and scrubbed["plain_success"] == "—"
