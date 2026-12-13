import re

COVERED = 0.6
WORD = re.compile(r"\w+")
NUMBER = re.compile(r"\b\d+\b")
STOP = frozenset(
    [
        "the",
        "a",
        "an",
        "and",
        "or",
        "but",
        "of",
        "in",
        "on",
        "at",
        "to",
        "for",
        "from",
        "by",
        "with",
        "as",
        "is",
        "are",
        "was",
        "were",
        "be",
        "been",
        "it",
        "its",
        "this",
        "that",
        "these",
        "those",
        "has",
        "have",
        "had",
        "do",
        "does",
        "did",
        "not",
        "no",
        "than",
        "then",
        "so",
        "such",
        "into",
        "over",
        "under",
        "which",
        "who",
        "what",
        "when",
        "where",
        "while",
    ]
)


def content(text: str) -> set[str]:
    return {w for w in (m.lower() for m in WORD.findall(text)) if w not in STOP}


def delete_edge(sentences: list[str], edge: set[int]) -> list[str] | None:
    removed = set().union(*(content(sentences[i]) for i in edge)) if edge else set()
    kept = [s for i, s in enumerate(sentences) if i not in edge]
    if not removed or not kept:
        return None
    if any(len(removed & content(s)) >= COVERED * len(removed) for s in kept):
        return None
    return kept


def swap_value(claim: str, sentences: list[str]) -> str | None:
    found = NUMBER.search(claim)
    if not found:
        return None
    present = {int(n) for s in sentences for n in NUMBER.findall(s)}
    value = int(found.group()) + 1
    while value in present:
        value += 1
    return claim[: found.start()] + str(value) + claim[found.end() :]
