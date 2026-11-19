from lumen_lab.survival import INSERTED, edits, table

TEXT = "# Limits\n\nThe default timeout is 'thirty' seconds.\n\nCaches expire hourly.\n\nLogs rotate daily.\n"


def span(needle: str) -> tuple[int, int]:
    at = TEXT.index(needle)
    return at, at + len(needle)


def test_each_edit_states_where_the_span_text_should_land() -> None:
    start, end = span("Caches expire hourly.")
    made = edits(TEXT, start, end)
    assert set(made) == {"typo", "insert", "reflow", "quotes", "move", "delete"}
    for kind in ("insert", "reflow", "quotes", "move"):
        new, expected = made[kind]
        assert expected is not None
        landed = new[expected[0] : expected[1]]
        assert landed.replace("\n", " ") == "Caches expire hourly.", kind
    new, expected = made["typo"]
    assert expected == (start, end + 1) and new[start : end + 1] == "Cacches expire hourly."
    assert made["insert"][0].count(INSERTED) == 1
    assert made["delete"] == (TEXT.replace("Caches expire hourly.\n\n", ""), None)


def test_a_span_in_the_last_paragraph_is_not_moved() -> None:
    start, end = span("Logs rotate daily.")
    assert "move" not in edits(TEXT, start, end)


def test_table_reports_correct_and_survived_per_method() -> None:
    rows = [
        {"edit": "move", "method": m, "correct": m != "diff", "survived": m != "diff"}
        for m in ("anchor", "diff", "both")
    ]
    text = table({"docs dev": rows})
    assert "| docs dev | move | 1 | 100.0% | 100.0% | 0.0% | 0.0% | 100.0% | 100.0% |" in text
