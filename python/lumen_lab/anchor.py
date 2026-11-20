from dataclasses import dataclass
from typing import Literal

CONTEXT_CHARS = 48
FUZZY_CONTEXT_CHARS = 24
FUZZY_SLACK = 64

INVISIBLE_RANGES = (
    (0x00AD, 0x00AD),
    (0x200B, 0x200C),
    (0x200E, 0x200F),
    (0x202A, 0x202E),
    (0x2060, 0x2064),
    (0x2066, 0x2069),
    (0xFEFF, 0xFEFF),
    (0xE0000, 0xE007F),
)

Kind = Literal["exact", "fuzzy", "stale"]


@dataclass(frozen=True)
class Anchor:
    text: str
    prefix: str
    suffix: str


@dataclass(frozen=True)
class Landing:
    kind: Kind
    start: int = 0
    end: int = 0


def invisible(c: str) -> bool:
    code = ord(c)
    return any(lo <= code <= hi for lo, hi in INVISIBLE_RANGES)


def normalize(raw: str) -> str:
    return "".join(c for c in raw.replace("\r\n", "\n") if not invisible(c))


def capture(doc: str, start: int, end: int) -> Anchor:
    return Anchor(
        text=doc[start:end],
        prefix=doc[max(0, start - CONTEXT_CHARS) : start],
        suffix=doc[end : end + CONTEXT_CHARS],
    )


def occurrences(doc: str, needle: str) -> list[int]:
    found = []
    i = doc.find(needle)
    while i >= 0:
        found.append(i)
        i = doc.find(needle, i + len(needle))
    return found


def common_before(doc: str, start: int, prefix: str) -> int:
    n = 0
    while n < min(start, len(prefix)) and doc[start - 1 - n] == prefix[-1 - n]:
        n += 1
    return n


def common_after(doc: str, end: int, suffix: str) -> int:
    n = 0
    while n < min(len(doc) - end, len(suffix)) and doc[end + n] == suffix[n]:
        n += 1
    return n


def reanchor(doc: str, anchor: Anchor) -> Landing:
    size = len(anchor.text)
    exact = occurrences(doc, anchor.text) if anchor.text else []
    if exact:
        best = max(
            exact,
            key=lambda i: (common_before(doc, i, anchor.prefix) + common_after(doc, i + size, anchor.suffix), -i),
        )
        return Landing("exact", best, best + size)
    prefix = anchor.prefix[-FUZZY_CONTEXT_CHARS:]
    suffix = anchor.suffix[:FUZZY_CONTEXT_CHARS]
    if not prefix or not suffix:
        return Landing("stale")
    max_len = size * 2 + FUZZY_SLACK
    for p in occurrences(doc, prefix):
        body_start = p + len(prefix)
        body_end = doc.find(suffix, body_start)
        if body_end >= 0 and body_end - body_start <= max_len:
            return Landing("fuzzy", body_start, body_end)
    return Landing("stale")
