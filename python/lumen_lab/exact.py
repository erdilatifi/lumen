import hashlib
import re
from collections.abc import Sequence
from dataclasses import dataclass
from functools import lru_cache
from typing import Any

MIN_TOKENS = 4
MAX_OCCURRENCES = 16
ABBREVIATIONS = frozenset({"e.g", "i.e", "vs", "dr", "mr", "mrs", "ms", "no", "st", "cf", "fig", "etc"})
REMOVED = frozenset(map(chr, (0x200B, 0x200C, 0x200D, 0x2060, 0xFEFF, 0x00AD)))
FOLD = {
    **dict.fromkeys(map(chr, (0x2018, 0x2019, 0x201A, 0x201B, 0x2032)), "'"),
    **dict.fromkeys(map(chr, (0x201C, 0x201D, 0x201E, 0x201F, 0x2033)), '"'),
    **dict.fromkeys(map(chr, (0x2010, 0x2011, 0x2012, 0x2013, 0x2014, 0x2015, 0x2212)), "-"),
    chr(0x2026): "...",
}
BREAKS = frozenset(map(chr, (0x0A, 0x0B, 0x0C, 0x0D, 0x85, 0x2028, 0x2029)))
WHITESPACE = BREAKS | frozenset(map(chr, (0x09, 0x20, 0xA0, 0x1680, 0x202F, 0x205F, 0x3000, *range(0x2000, 0x200B))))
BLANK = "".join(sorted(WHITESPACE))
PUNCTUATION = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"
TRAILING = ".!?;:,"
QUOTES = "\"'"
WS = "[" + re.escape(BLANK) + "]"
MARK = "([-*•]|([0-9]{1,2}|[a-z])[.)])"
CITATION_GAP = re.compile(WS + r"*\[S[0-9]+\]")
LIST_MARK = re.compile("^" + MARK + WS + "+")
MARK_ONLY = re.compile(MARK)
TAGS_ONLY = re.compile(r"\[S[0-9]+\](" + WS + r"*\[S[0-9]+\])*")
WS_RUN = re.compile(WS + "+")
PARAGRAPH = re.compile("\n\n|\n(?=#|[-*•] |[0-9]{1,2}[.)] )")
SENTENCE_END = re.compile(r"[.!?][\"')\]]*(?=[ \n]|$)")


@dataclass(frozen=True)
class Canonical:
    text: str
    origin: tuple[int, ...]

    def match_form(self) -> str:
        return "".join(" " if c == "\n" else ascii_lower(c) for c in self.text)


@dataclass(frozen=True)
class Occurrence:
    passage: int
    start: int
    end: int
    canonical_start: int
    canonical_end: int


@dataclass(frozen=True)
class Sentence:
    start: int
    end: int
    paragraph: int


@dataclass(frozen=True)
class Windows:
    lead: str
    tail: str
    quote: str
    previous: str
    next: str
    introducer: str
    heading: str


def ascii_lower(c: str) -> str:
    return chr(ord(c) + 32) if "A" <= c <= "Z" else c


def is_word_char(c: str) -> bool:
    if c.isascii():
        return c.isalnum()
    return c not in WHITESPACE and c not in REMOVED


def canonical(text: str) -> Canonical:
    chars: list[str] = []
    origin: list[int] = []
    run: int | None = None
    breaks = 0
    previous = ""
    for i, c in enumerate(text):
        if c in REMOVED:
            continue
        if c in WHITESPACE:
            if run is None:
                run, breaks = i, 0
            if c in BREAKS and not (c == "\n" and previous == "\r"):
                breaks += 1
            previous = c
            continue
        previous = c
        if run is not None:
            if chars:
                gap = "\n\n" if breaks >= 2 else "\n" if breaks == 1 else " "
                chars.extend(gap)
                origin.extend([run] * len(gap))
            run = None
        for f in FOLD.get(c, c):
            chars.append(f)
            origin.append(i)
    return Canonical("".join(chars), tuple(origin))


def tokens(text: str) -> list[str]:
    out = []
    for piece in text.replace("\n", " ").split(" "):
        token = piece.strip(PUNCTUATION)
        if any(is_word_char(c) for c in token):
            out.append("".join(ascii_lower(c) for c in token))
    return out


def split_whitespace(text: str) -> list[str]:
    parts: list[str] = []
    word: list[str] = []
    for c in text:
        if c in WHITESPACE:
            if word:
                parts.append("".join(word))
                word = []
        else:
            word.append(c)
    if word:
        parts.append("".join(word))
    return parts


def strip_citations(sentence: str) -> str:
    text = CITATION_GAP.sub("", sentence)
    text = LIST_MARK.sub("", text.lstrip(BLANK), count=1)
    return " ".join(split_whitespace(text))


def trim(text: str) -> tuple[str, str]:
    removed: list[str] = []
    while True:
        core = text.strip(" \n")
        right = core.rstrip(TRAILING)
        out = right.strip(QUOTES)
        if out == text:
            return out, "".join(removed)
        left = len(right) - len(right.lstrip(QUOTES))
        removed.append(right[:left] + right[left + len(out) :] + core[len(right) :])
        text = out


def claim(sentence: str) -> tuple[str, str]:
    return trim(canonical(strip_citations(sentence)).text)


def claim_text(sentence: str) -> str:
    return claim(sentence)[0]


def edge(text: str, outside: int, beyond: int) -> bool:
    if not 0 <= outside < len(text) or text[outside] == " ":
        return True
    if text[outside] not in PUNCTUATION:
        return False
    return not 0 <= beyond < len(text) or text[beyond] == " " or text[beyond] in PUNCTUATION


def locate_all(needle: str, passage: str) -> list[tuple[int, int]]:
    found = []
    at = passage.find(needle)
    while at >= 0:
        end = at + len(needle)
        if edge(passage, at - 1, at - 2) and edge(passage, end, end + 1):
            found.append((at, end))
        at = passage.find(needle, at + 1)
    return found


@lru_cache(maxsize=64)
def passage_form(passage: str) -> tuple[Canonical, str]:
    form = canonical(passage)
    return form, form.match_form()


def find_all(sentence: str, passages: Sequence[str], allowed: Sequence[int]) -> list[Occurrence]:
    text = claim_text(sentence)
    if len(tokens(text)) < MIN_TOKENS:
        return []
    needle = "".join(ascii_lower(c) for c in text)
    out = []
    for index in allowed:
        form, match = passage_form(passages[index])
        for start, end in locate_all(needle, match):
            out.append(Occurrence(index, form.origin[start], form.origin[end - 1] + 1, start, end))
            if len(out) > MAX_OCCURRENCES:
                return out
    return out


def abbreviated(text: str, dot: int, after: int, blank: str) -> bool:
    if text[dot] != ".":
        return False
    begin = dot
    while begin > 0 and text[begin - 1] not in blank:
        begin -= 1
    word = text[begin:dot].lstrip(PUNCTUATION)
    if (len(word) == 1 and "A" <= word <= "Z") or word.lower() in ABBREVIATIONS:
        return True
    rest = text[after:].lstrip(blank)
    return bool(rest) and ("a" <= rest[0] <= "z" or "0" <= rest[0] <= "9")


@lru_cache(maxsize=64)
def passage_sentences(text: str) -> tuple[Sentence, ...]:
    out = []
    starts = [0, *(m.end() for m in PARAGRAPH.finditer(text))]
    ends = [*(m.start() for m in PARAGRAPH.finditer(text)), len(text)]
    for paragraph, (low, high) in enumerate(zip(starts, ends, strict=True)):
        start = low
        for m in SENTENCE_END.finditer(text, low, high):
            if abbreviated(text, m.start(), m.end(), " \n"):
                continue
            out.append(Sentence(start, m.end(), paragraph))
            start = m.end()
            while start < high and text[start] in " \n":
                start += 1
        if start < high:
            out.append(Sentence(start, high, paragraph))
    return tuple(out)


def is_heading(block: list[Sentence], text: str) -> bool:
    stripped = text[block[0].start : block[-1].end].strip()
    if stripped.startswith("#"):
        return True
    short = len(block) == 1 and 0 < len(tokens(stripped)) <= 10
    return short and not stripped.endswith((".", "!", "?", ",", ":"))


def windows(form: Canonical, start: int, end: int) -> Windows:
    text = form.text
    all_sentences = passage_sentences(text)
    inside = [i for i, s in enumerate(all_sentences) if s.start < end and s.end > start]
    first, last = all_sentences[inside[0]], all_sentences[inside[-1]]

    def neighbour(index: int) -> str:
        if 0 <= index < len(all_sentences):
            return text[all_sentences[index].start : all_sentences[index].end]
        return ""

    paragraphs: dict[int, list[Sentence]] = {}
    for s in all_sentences:
        paragraphs.setdefault(s.paragraph, []).append(s)
    before = paragraphs.get(first.paragraph - 1, [])
    introducer = text[before[-1].start : before[-1].end] if before else ""
    heading = ""
    for p in range(first.paragraph - 1, -1, -1):
        block = paragraphs.get(p, [])
        if block and is_heading(block, text):
            heading = text[block[0].start : block[-1].end]
            break
    mark = LIST_MARK.match(text[first.start : start])
    return Windows(
        lead=text[first.start + (mark.end() if mark else 0) : start],
        tail=text[end : last.end],
        quote=text[first.start : last.end],
        previous=neighbour(inside[0] - 1),
        next=neighbour(inside[-1] + 1),
        introducer=introducer if introducer.rstrip().endswith(":") else "",
        heading=heading,
    )


def pieces(answer: str) -> list[tuple[int, int]]:
    cuts = []
    start = 0
    for m in WS_RUN.finditer(answer):
        breaks = any(c in BREAKS for c in m.group())
        ends = m.start() > 0 and answer[m.start() - 1] in ".!?"
        if breaks or (ends and not abbreviated(answer, m.start() - 1, m.end(), BLANK)):
            cuts.append((start, m.start()))
            start = m.end()
    cuts.append((start, len(answer)))
    out = []
    for low, high in cuts:
        piece = answer[low:high]
        if piece.strip(BLANK):
            out.append((low + len(piece) - len(piece.lstrip(BLANK)), low + len(piece.rstrip(BLANK))))
    return out


def sentences(answer: str) -> list[tuple[int, int]]:
    out: list[tuple[int, int]] = []
    mark: tuple[int, int] | None = None
    for start, end in pieces(answer):
        text = answer[start:end]
        if mark is None and out and TAGS_ONLY.fullmatch(text):
            out[-1] = (out[-1][0], end)
        elif MARK_ONLY.fullmatch(text):
            mark = (start, end) if mark is None else (mark[0], end)
        else:
            out.append((start if mark is None else mark[0], end))
            mark = None
    if mark is not None:
        out.append(mark)
    return [(s, e) for s, e in out if any(is_word_char(c) for c in answer[s:e])]


def digest(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()


def candidates(record: dict[str, Any], salt: str) -> list[tuple[str, int, int, int]]:
    answer = str(record["answer"])
    passages = [str(p) for p in record["passages"]]
    every = range(len(passages))
    found = []
    for index, (start, end) in enumerate(sentences(answer)):
        if find_all(answer[start:end], passages, every):
            key = digest(f"m33-natural:{salt}:{record['id']}:{index}")
            found.append((key, index, start, end))
    return found


def natural(groups: dict[str, list[dict[str, Any]]], salt: str) -> list[dict[str, Any]]:
    items = []
    for group in sorted(groups):
        options = [
            (key, str(record["id"]), index, start, end)
            for record in groups[group]
            for key, index, start, end in candidates(record, salt)
        ]
        if not options:
            continue
        _, rid, index, start, end = min(options)
        answer = next(str(r["answer"]) for r in groups[group] if str(r["id"]) == rid)
        items.append(
            {
                "group": group,
                "id": rid,
                "index": index,
                "start": start,
                "end": end,
                "sha256": digest(answer[start:end]),
            }
        )
    return items
