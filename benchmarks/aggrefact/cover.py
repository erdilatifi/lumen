import re
from functools import lru_cache

import absence

K_MAX = 4
G_MIN = 0.1
WINDOW_BELOW = 0.75
SHORTEST_PREMISE = 12
TERM = re.compile(r"\w+")

BREAK = re.compile(
    r"(?<!\bMr\.)(?<!\bMrs\.)(?<!\bMs\.)(?<!\bDr\.)(?<!\bSt\.)(?<!\be\.g\.)(?<!\bi\.e\.)(?<!\b[A-Z]\.)"
    r"(?:(?<=[.!?])|(?<=[.!?][\"'”’)\]]))\s+"
    r"|\n[ \t]*\n\s*"
    r"|\n(?=[ \t]*(?:[-*•|#]|\d+[.)]\s|[A-Z]))"
)


def sentences(doc: str) -> list[str]:
    return [" ".join(part.split()) for part in BREAK.split(doc) if part.strip()]


@lru_cache(maxsize=4)
def covers(doc: str) -> tuple[tuple[str, frozenset[str], frozenset[float]], ...]:
    out = []
    for sentence in sentences(doc):
        found = absence.evidence.__wrapped__(sentence)
        out.append((sentence, found.lemmas, found.numbers))
    return tuple(out)


def premise(doc: str, claim: str, idf: tuple[dict[str, float], float]) -> str:
    weights, unseen = idf
    words = {word: weights.get(word, unseen) for word in absence.content_lemmas(claim)}
    values = set(absence.claim_numbers(claim))
    parts = covers(doc)
    chosen: list[int] = []

    def gain(index: int) -> float:
        _, lemmas, numbers = parts[index]
        return sum(w for word, w in words.items() if word in lemmas) + unseen * sum(
            absence.has_number(v, numbers) for v in values
        )

    for _ in range(K_MAX):
        remaining = sum(words.values()) + unseen * len(values)
        gains = [(gain(i), -i) for i in range(len(parts)) if i not in chosen]
        if not gains:
            break
        best, index = max(gains)
        if best <= 0 or best < G_MIN * remaining:
            break
        chosen.append(-index)
        _, lemmas, numbers = parts[-index]
        words = {word: w for word, w in words.items() if word not in lemmas}
        values = {v for v in values if not absence.has_number(v, numbers)}
    return " ".join(parts[i][0] for i in sorted(chosen))


def content_words(text: str) -> list[str]:
    return [word for word in (m.lower() for m in TERM.findall(text)) if absence.is_content(word)]


@lru_cache(maxsize=4)
def vocabularies(doc: str) -> tuple[frozenset[str], ...]:
    return tuple(frozenset(content_words(s)) for s in sentences(doc) if len(s) >= SHORTEST_PREMISE)


def spread(doc: str, claim: str) -> bool:
    words = content_words(claim)
    parts = vocabularies(doc)
    if not parts:
        return False
    best = max(sum(w in part for w in words) for part in parts)
    return not words or best / len(words) < WINDOW_BELOW
