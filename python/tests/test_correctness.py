from lumen_lab.correctness import answer_recall, correct, sentences, wrong_rate

CASE = {
    "answer": "The default request timeout is thirty seconds.",
    "anchors": [{"text": "Requests time out after thirty seconds unless a timeout is configured on the client."}],
}


def test_citing_the_gold_span_is_correct() -> None:
    assert correct(CASE, "Anything at all. [S1]", cited_gold=True)


def test_matching_the_reference_answer_is_correct() -> None:
    assert answer_recall(CASE["answer"], "The default timeout for a request is thirty seconds. [S2]") >= 0.7
    assert correct(CASE, "The default timeout for a request is thirty seconds. [S2]", cited_gold=False)


def test_quoting_the_gold_passage_is_correct() -> None:
    case = {"anchors": CASE["anchors"]}
    assert correct(case, "Requests time out after thirty seconds unless configured on the client. [S1]", False)


def test_a_neighbouring_answer_is_wrong() -> None:
    assert not correct(CASE, "Retries use exponential backoff with jitter between attempts. [S3]", cited_gold=False)


def test_citations_are_stripped_from_sentences() -> None:
    assert sentences("One fact. [S1] Two facts. [S2]") == ["One fact.", "Two facts."]


def test_wrong_rate_counts_answered_unanswerables_as_wrong() -> None:
    rows = [
        {"reason": "answered", "answerable": True, "correct": True},
        {"reason": "answered", "answerable": True, "correct": False},
        {"reason": "answered", "answerable": False, "correct": False},
        {"reason": "no_evidence", "answerable": True, "correct": False},
    ]
    rate = wrong_rate(rows)
    assert rate["wrong"] == 1
    assert rate["wrong_rate"] == 2 / 3
    assert rate["wrong_answerable_rate"] == 0.5
