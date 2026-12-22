import re
from collections.abc import Sequence
from itertools import pairwise

KINDS = ("date", "entity", "number", "negation")
MONTHS = (
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
)
DAYS = ("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")
FALLBACK_ENTITIES = ("Paris", "Microsoft", "Python", "Alice", "Europe", "Linux")
NUMBER_WORDS = (
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
)
NEGATIONS = ("not", "never")
AUXILIARIES = ("is", "are", "was", "were", "can", "will", "does", "do")
SOURCES = (
    "crates/lumen-server/src/mutate.rs",
    "crates/lumen-certify/src/controls.rs",
)
DIGITS = re.compile(r"[0-9]+")


def _splice(text: str, start: int, end: int, by: str) -> str:
    return text[:start] + by + text[end:]


def _runs(text: str, inside: str) -> list[tuple[int, str]]:
    out, start = [], None
    for at, char in enumerate(text + " "):
        is_word = char.isalnum() or char in inside
        if start is None and is_word:
            start = at
        elif start is not None and not is_word:
            out.append((start, text[start:at]))
            start = None
    return out


def _capital(word: str) -> str:
    return word[:1].upper() + word[1:]


def _year(sentence: str) -> tuple[int, int, int] | None:
    for found in DIGITS.finditer(sentence):
        if len(found.group()) == 4 and 1000 <= int(found.group()) <= 2999:
            return found.start(), found.end(), int(found.group())
    return None


def _word_spans(sentence: str) -> list[tuple[int, int]]:
    return [(m.start(), m.end()) for m in re.finditer(r"\S+", sentence)]


def _core(word: str) -> tuple[int, int]:
    inside = [at for at, char in enumerate(word) if char.isalnum()]
    return (inside[0], inside[-1] + 1) if inside else (len(word), len(word))


def _swap_date(sentence: str, pick: int) -> str | None:
    found = _year(sentence)
    if found:
        start, end, year = found
        return _splice(sentence, start, end, str(year + 1 + pick % 3))
    months = [m.lower() for m in MONTHS]
    for start, end in _word_spans(sentence):
        a, b = _core(sentence[start:end])
        word = sentence[start + a : start + b]
        if word.isascii() and word.lower() in months:
            other = MONTHS[(months.index(word.lower()) + 3 + pick % 3) % len(MONTHS)]
            return _splice(sentence, start + a, start + b, other)
    return None


def _entity_ranges(sentence: str) -> list[tuple[int, int]]:
    spans = _word_spans(sentence)
    known = {w.lower() for w in MONTHS + DAYS}
    found = []
    for (before_start, before_end), (start, end) in pairwise(spans):
        if sentence[before_start:before_end].endswith((".", "!", "?", ":")):
            continue
        a, b = _core(sentence[start:end])
        word = sentence[start + a : start + b]
        if word[:1].isupper() and len(word) >= 3 and word.isalpha() and word.lower() not in known:
            found.append((start + a, start + b))
    return found


def entities_of(text: str) -> list[str]:
    return list(dict.fromkeys(text[start:end] for start, end in _entity_ranges(text)))


def _swap_entity(sentence: str, entities: Sequence[str], pick: int) -> str | None:
    ranges = _entity_ranges(sentence)
    if not ranges:
        return None
    start, end = ranges[0]
    original = sentence[start:end]
    pool = [
        c
        for c in (*entities, *FALLBACK_ENTITIES)
        if c.lower() != original.lower() and c.lower() not in sentence.lower()
    ]
    return _splice(sentence, start, end, pool[pick % len(pool)]) if pool else None


def _number(sentence: str) -> str | None:
    found = DIGITS.search(sentence)
    if found and int(found.group()) < 2**128:
        return _splice(sentence, found.start(), found.end(), str(int(found.group()) + 1))
    for start, word in _runs(sentence, "'"):
        if word.lower() in NUMBER_WORDS:
            following = NUMBER_WORDS[(NUMBER_WORDS.index(word.lower()) + 1) % len(NUMBER_WORDS)]
            return _splice(sentence, start, start + len(word), _capital(following) if word[0].isupper() else following)
    return None


def _negation(sentence: str) -> str | None:
    words = _runs(sentence, "'")
    for start, word in words:
        if word.lower() in NEGATIONS:
            return _splice(sentence, start, min(start + len(word) + 1, len(sentence)), "")
    for start, word in words:
        if word.lower() in AUXILIARIES:
            return _splice(sentence, start + len(word), start + len(word), " not")
    return None


def damage(sentence: str, kind: str, entities: Sequence[str], pick: int) -> str | None:
    if kind == "date":
        changed = _swap_date(sentence, pick)
    elif kind == "entity":
        changed = _swap_entity(sentence, entities, pick)
    elif kind == "number":
        changed = _number(sentence)
    elif kind == "negation":
        changed = _negation(sentence)
    else:
        raise ValueError(f"unknown kind {kind}")
    return changed if changed != sentence else None


def normalise(text: str) -> str:
    return " ".join("".join(c.lower() if c.isalnum() else " " for c in text).split())


def occurs_in(token: str, text: str) -> bool:
    token = normalise(token)
    return bool(token) and f" {token} " in f" {normalise(text)} "


def introduced(original: str, changed: str, kind: str) -> str:
    if kind == "negation":
        return changed
    before = normalise(original).split()
    return next((w for w in normalise(changed).split() if w not in before), changed)
