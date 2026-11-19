from lumen_lab import novelty


def test_unique_gold_counts_only_what_no_other_channel_found() -> None:
    gold = {"d": [(0, 100)]}
    retrieved = {"bm25": {"d": [(0, 60)]}, "dense": {"d": [(40, 100)], "e": [(0, 50)]}}
    found = novelty.contribution(gold, retrieved)
    assert found["bm25"]["gold_chars"] == 60
    assert found["bm25"]["unique_gold_chars"] == 40
    assert found["dense"]["unique_gold_chars"] == 40
    assert found["dense"]["redundant_chars"] == 20
    assert found["dense"]["retrieved_chars"] == 110


def test_table_reports_each_channel() -> None:
    rows = [
        {
            "case_id": "a",
            "channel": "bm25",
            "gold": 10,
            "gold_chars": 5,
            "unique_gold_chars": 5,
            "retrieved_chars": 20,
            "redundant_chars": 0,
        },
        {
            "case_id": "a",
            "channel": "dense",
            "gold": 10,
            "gold_chars": 0,
            "unique_gold_chars": 0,
            "retrieved_chars": 20,
            "redundant_chars": 0,
        },
    ]
    text = novelty.table({"s dev": rows})
    assert "| s dev | bm25 | 1 | 50.0% | 50.0% | 100.0% | 0.0% |" in text
