import re
from typing import Any

WORD = re.compile(r"[a-z0-9_]+")
CITATION = re.compile(r"\s*\[S\d+\]")
SENTENCE = re.compile(r"(?<=[.!?`])\s+|\n+")
STOP = frozenset(
    """the and for are but not you your with this that from have has had was were will would can could
    should does did its into than then them they their there these those what when where which while who
    why how all any each also only use used using may might must more most other some such very just
    about after before over under same been being because both between through during per one two""".split()
)
ANSWER_RECALL = 0.7
QUOTE_PRECISION = 0.8
MIN_QUOTE_TERMS = 4


def stem(word: str) -> str:
    for suffix, keep in (("ies", "y"), ("ing", ""), ("ed", ""), ("es", ""), ("s", "")):
        if word.endswith(suffix) and len(word) - len(suffix) >= 3:
            return word[: -len(suffix)] + keep
    return word


def terms(text: str) -> set[str]:
    return {stem(w) for w in WORD.findall(text.lower()) if len(w) > 2 and w not in STOP}


def sentences(answer: str) -> list[str]:
    return [s for s in (CITATION.sub("", p).strip() for p in SENTENCE.split(answer)) if s]


def answer_recall(reference: str, answer: str) -> float:
    wanted = terms(reference)
    return len(wanted & terms(answer)) / len(wanted) if wanted else 0.0


def quotes(passage: str, answer: str) -> bool:
    source = terms(passage)
    for sentence in sentences(answer):
        own = terms(sentence)
        if len(own) >= MIN_QUOTE_TERMS and len(own & source) / len(own) >= QUOTE_PRECISION:
            return True
    return False


def references(case: dict[str, Any]) -> tuple[str, list[str]]:
    return case.get("answer") or "", [a["text"] for a in case.get("anchors") or [] if a.get("text")]


def correct(case: dict[str, Any], answer: str, cited_gold: bool) -> bool:
    reference, passages = references(case)
    if cited_gold:
        return True
    if reference and answer_recall(reference, answer) >= ANSWER_RECALL:
        return True
    return any(quotes(p, answer) for p in passages)


def wrong_rate(rows: list[dict[str, Any]]) -> dict[str, Any]:
    answered = [r for r in rows if r["reason"] == "answered"]
    answerable = [r for r in answered if r["answerable"]]
    wrong = sum(not r["correct"] for r in answerable)
    off = sum(not r["answerable"] for r in answered)
    return {
        "wrong": wrong,
        "wrong_rate": (wrong + off) / len(answered) if answered else None,
        "wrong_answerable_rate": wrong / len(answerable) if answerable else None,
    }
