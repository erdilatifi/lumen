import pytest

from lumen_lab import neardup


def rec(rid: str, source: str, question: str, passages: list[str]) -> dict[str, object]:
    return {"id": rid, "source_id": source, "question": question, "passages": passages}


def test_only_a_completed_logged_read_names_the_split() -> None:
    entries = [
        {"kind": "read", "status": "started", "split": "lock", "output_sha256": None},
        {"kind": "read", "status": "completed", "split": "fit", "output_sha256": "abc"},
    ]
    assert neardup.logged_split("abc", entries) == "fit"
    with pytest.raises(neardup.Unlogged):
        neardup.logged_split("def", entries)


def test_paraphrases_score_above_unrelated_questions() -> None:
    v = neardup.tfidf(["how long to boil an egg", "how long should you boil eggs", "capital city of peru"])
    assert neardup.cosine(v[0], v[1]) > neardup.QUESTION_CANDIDATE > neardup.cosine(v[0], v[2])


def test_pairs_are_only_formed_across_groups() -> None:
    records = {
        "fit": [
            rec("1", "s1", "how long to boil an egg", ["eggs boil in ten minutes in hot water today"]),
            rec("2", "s1", "how long to boil an egg", ["eggs boil in ten minutes in hot water today"]),
            rec("3", "s2", "how long should you boil eggs", ["eggs boil in ten minutes in hot water now"]),
        ]
    }
    questions, passages = neardup.items(records)
    assert len(questions) == 2
    pairs = neardup.question_pairs(questions)
    assert len(pairs) == 1 and pairs[0][2] > neardup.QUESTION_CANDIDATE
    near = neardup.passage_pairs(passages)
    assert len(near) == 1 and near[0][2] >= neardup.PASSAGE_NEAR
    assert neardup.kind(*pairs[0][:2]) == "within fit"


def test_judge_reads_the_verdict_and_tolerates_noise() -> None:
    assert neardup.judge(lambda _: 'x {"same": true, "reason": "r"}', "a", "b") == {"same": True, "reason": "r"}
    assert neardup.judge(lambda _: "no json", "a", "b")["same"] is None
    assert neardup.judge(lambda _: '{"same": "yes"}', "a", "b")["same"] is None


def test_report_counts_the_groups_a_paraphrase_joins() -> None:
    a = neardup.Item("s1", "g1", "fit", "q")
    b = neardup.Item("s2", "g2", "fit", "q")
    judged = [
        {
            "source_a": "s1",
            "source_b": "s2",
            "group_a": "g1",
            "group_b": "g2",
            "where": "within fit",
            "cosine": 0.9,
            "same": True,
            "reason": "",
        }
    ]
    text = neardup.report(["- h"], {"fit": 4}, [(a, b, 0.9)], [(a, b, 0.6)], judged, 4, "groq/m")
    assert "joining 2 of 4 groups (50.0%)" in text
    assert "Near copies (Jaccard 0.5 or more): 1, joining 2 of 4 groups." in text
