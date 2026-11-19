from lumen_lab.trust import calibration, complete, row, strata, summary


def test_complete_sentences() -> None:
    assert complete("Ownership moves the value. [S1]")
    assert complete("`fn call_tool(&self, request: CallToolRequestParam)` [S2]")
    assert complete("He said “done.”")
    assert not complete("and then the")
    assert not complete("an `unclosed tick.")
    assert not complete("``")


def test_summary_counts_false_abstains_and_gold() -> None:
    rows = [
        {"answerable": True, "reason": "answered", "cites_gold": True, "broken": False, "timings": {"total_ms": 10}},
        {
            "answerable": True,
            "reason": "no_evidence",
            "cites_gold": False,
            "broken": False,
            "timings": {"total_ms": 30},
        },
        {"answerable": False, "reason": "answered", "cites_gold": False, "broken": False, "timings": {}},
    ]
    s = summary(rows)
    assert s["false_abstain"] == 0.5
    assert s["cites_gold"] == 1.0
    assert s["unanswerable_answered"] == 1
    assert s["total_ms_p50"] == 20


def test_row_records_class_slots_reader_and_statuses() -> None:
    gold = [{"document_id": "d", "start": 0, "end": 50}]
    span = {"source_tag": "S1", "document_id": "d", "start": 20, "end": 30, "text": "30 seconds", "score": 2.0}
    slot = {"kind": "duration", "attribute": "timeout"}
    events = [
        {"type": "retrieval", "signals": {}, "question": {"class": "factoid", "slots": [slot]}},
        {
            "type": "claim_check",
            "verdict": "supported",
            "status": "entailed",
            "score": 0.9,
            "sentence": "The timeout is 30 seconds.",
            "evidence": [span],
        },
        {
            "type": "done",
            "answer": "The timeout is 30 seconds.",
            "support": "supported",
            "completeness": {
                "status": "complete",
                "slots": [{"slot": slot, "in_evidence": True, "in_answer": True}],
            },
            "reader": {"model": "r", "margin": 2.0, "span": span, "in_answer": True},
            "timings": {"total_ms": 5.0, "generate_ms": 1.0, "reader_ms": 2.0},
        },
    ]
    r = row("s", {"id": "c1", "question": "What is the default timeout?", "gold_spans": gold}, events)
    assert r["class"] == "factoid"
    assert r["completeness"] == "complete" and r["missing_slots"] == []
    assert r["slots"][0]["by_reader"] is False
    assert r["support"] == "supported" and r["claims"][0]["status"] == "entailed"
    assert r["reader_margin"] == 2.0 and r["reader_cites_gold"]
    assert set(strata([r, {**r, "class": None}])) == {"factoid", "unclassified"}


def test_row_derives_paired_arm_metrics() -> None:
    gold = [{"document_id": "d", "start": 0, "end": 50}]
    abstained = [{"type": "abstain", "reason": "off_topic"}]
    r = row("s", {"id": "c1", "question": "q", "gold_spans": gold}, abstained)
    assert (r["answered"], r["wrong"], r["false_abstain"], r["complete"]) == (False, False, True, None)
    done = [{"type": "done", "answer": "Something.", "completeness": {"status": "missing"}}]
    off = row("s", {"id": "c2", "question": "q"}, done)
    assert (off["answered"], off["wrong"], off["false_abstain"], off["complete"]) == (True, True, None, False)
    assert (r["dropped"], off["dropped"]) == (0, 0)
    trimmed = row("s", {"id": "c3", "question": "q"}, [{**done[0], "dropped": [1, 2]}])
    assert trimmed["dropped"] == 2


def test_calibration_reports_each_large_class_and_pools_small_ones() -> None:
    def answered(cls: str, confidence: float, correct: bool) -> dict[str, object]:
        return {"class": cls, "answered": True, "answerable": True, "confidence": confidence, "correct": correct}

    rows = [answered("factoid", 0.9, i % 10 != 0) for i in range(20)]
    rows += [answered("comparison", 0.9, False) for _ in range(3)]
    rows += [answered("multi_part", 0.5, True) for _ in range(2)]
    rows.append({"class": "factoid", "answered": False, "answerable": True, "confidence": None, "correct": False})
    lines = calibration(rows, min_class=15).splitlines()
    assert lines[2] == "| factoid | 20 | 90.0% | 0.900 | 0.000 | 0.090 |"
    assert lines[3].startswith("| pooled (comparison, multi_part) | 5 | 40.0% | 0.740 |")
    assert lines[4].startswith("| all | 25 |")
