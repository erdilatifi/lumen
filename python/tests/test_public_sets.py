import random

from lumen_lab.public_sets import cuad, qasper, resolve, squad

SQUAD = {
    "data": [
        {
            "title": "Some Title",
            "paragraphs": [
                {
                    "context": "alpha beta",
                    "qas": [{"id": "q1", "question": "a?", "answers": [{"text": "beta", "answer_start": 6}]}],
                },
                {
                    "context": "gamma delta",
                    "qas": [{"id": "q2", "question": "b?", "answers": [{"text": "delta", "answer_start": 6}]}],
                },
            ],
        }
    ]
}


def test_squad_joins_paragraphs_and_shifts_answer_offsets() -> None:
    built = squad(SQUAD, 2, random.Random(1))
    text = built.docs["00-Some-Title.txt"]
    assert text == "alpha beta\n\ngamma delta"
    spans = {c.id: c.gold[0] for c in built.cases}
    assert text[spans["q2"].start : spans["q2"].end] == "delta"


def answer(evidence: list[str], unanswerable: bool = False) -> dict[str, object]:
    return {"answers": [{"answer": {"unanswerable": unanswerable, "evidence": evidence}}]}


def test_qasper_keeps_text_evidence_and_skips_figures_and_unanswerable() -> None:
    paper = {
        "title": "T",
        "abstract": "Abs.",
        "full_text": [{"section_name": "Intro", "paragraphs": ["First para.", "Second para."]}],
        "qas": [
            {"question": "q1", "question_id": "a"} | answer(["Second para.", "FLOAT SELECTED: Table 1"]),
            {"question": "q2", "question_id": "b"} | answer(["FLOAT SELECTED: Figure 2"]),
            {"question": "q3", "question_id": "c"} | answer([], unanswerable=True),
            {"question": "q4", "question_id": "d"} | answer(["Not in the paper."]),
        ],
    }
    built = qasper({"p1": paper}, 10, random.Random(1))
    assert [c.id for c in built.cases] == ["a"]
    gold = built.cases[0].gold
    assert [g.text for g in gold] == ["Second para."]
    assert built.docs["p1.txt"][gold[0].start : gold[0].end] == "Second para."


def test_cuad_names_the_contract_in_the_question_and_skips_impossible() -> None:
    qas = [
        {
            "id": "x__Law",
            "question": 'Highlight the parts (if any) of this contract related to "Law"',
            "is_impossible": False,
            "answers": [{"text": "Ohio", "answer_start": 4}, {"text": "Ohio", "answer_start": 4}],
        },
        {"id": "x__Cap", "question": "cap", "is_impossible": True, "answers": []},
    ]
    built = cuad(
        {"data": [{"title": "Acme Deal", "paragraphs": [{"context": "Law Ohio.", "qas": qas}]}]}, 10, random.Random(1)
    )
    assert len(built.cases) == 1
    assert 'of the contract "Acme Deal"' in built.cases[0].question
    assert len(built.cases[0].gold) == 1


def test_resolve_finds_the_nearest_occurrence_and_drops_missing_text() -> None:
    cases = [
        {"id": "a", "question": "q", "uri": "d.txt", "gold": [{"start": 10, "end": 13, "text": "cat"}]},
        {"id": "b", "question": "q", "uri": "d.txt", "gold": [{"start": 0, "end": 3, "text": "dog"}]},
        {"id": "c", "question": "q", "uri": "gone.txt", "gold": [{"start": 0, "end": 3, "text": "cat"}]},
    ]
    payload, dropped = resolve("set", cases, {"set/d.txt": ("doc1", "cat ... cat ... cat", 2)})
    assert dropped == ["b", "c"]
    assert payload[0]["gold_spans"] == [{"document_id": "doc1", "start": 8, "end": 11, "revision": 2}]
