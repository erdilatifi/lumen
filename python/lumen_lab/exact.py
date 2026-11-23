import hashlib
import json
import re
from collections.abc import Sequence
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path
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


CUES_PATH = Path(__file__).resolve().parents[2] / "configs" / "exact-cues.json"
CLOSERS = "\"')]"
YEAR = re.compile("[0-9]{4}")
VERSION = re.compile(r"v[0-9]+|[0-9]+(\.[0-9]+)+")
SENTENCE_CLOSE = re.compile(r"[.!?][\"')\]]*$")
REASONS = (
    "not_checkable",
    "unsupported_language",
    "low_margin",
    "weakest_clause",
    "no_entailing_passage",
    "number_mismatch",
    "entity_mismatch",
    "negation_mismatch",
    "unit_mismatch",
    "date_mismatch",
    "version_mismatch",
    "identifier_mismatch",
    "not_verbatim",
    "context_partial",
    "context_entity",
    "context_attribution",
    "context_condition",
    "context_negation",
    "context_scope",
    "context_repeated",
)
SKIPS = frozenset({"not_checkable", "unsupported_language"})


@dataclass(frozen=True)
class Evidence:
    passage: str
    start: int
    end: int
    quote: str


@dataclass(frozen=True)
class Decision:
    verdict: str
    score: float
    reasons: tuple[str, ...]
    evidence: tuple[Evidence, ...]


@dataclass(frozen=True)
class Difference:
    sentence: int | None
    field: str
    expected: Any
    actual: Any


@dataclass(frozen=True)
class Context:
    tokens: frozenset[str]
    previous_answer: str
    next_answer: str
    edge: str


@lru_cache(maxsize=1)
def cues() -> dict[str, tuple[str, ...]]:
    data = json.loads(CUES_PATH.read_text(encoding="utf-8"))
    return {name: tuple(str(c) for c in values) for name, values in data.items()}


def has_cue(text: str, lists: Sequence[str]) -> bool:
    words = tokens(text)
    for name in lists:
        for cue in cues()[name]:
            if cue.startswith("'") and " " not in cue:
                if any(w.endswith(cue) for w in words):
                    return True
                continue
            needle = tokens(cue)
            if needle and any(words[i : i + len(needle)] == needle for i in range(len(words) - len(needle) + 1)):
                return True
    return False


def unknown_capital(text: str, known: frozenset[str]) -> bool:
    for piece in text.replace("\n", " ").split(" "):
        word = piece.strip(PUNCTUATION)
        marked = any("A" <= c <= "Z" or "0" <= c <= "9" for c in word)
        if marked and "".join(ascii_lower(c) for c in word) not in known:
            return True
    return False


def dated(text: str, known: frozenset[str]) -> bool:
    for word in tokens(text):
        year = YEAR.fullmatch(word) is not None and 1500 <= int(word) <= 2099
        if (year or VERSION.fullmatch(word)) and word not in known:
            return True
    return False


def cut(form: Canonical, start: int, end: int) -> bool:
    inside = [s for s in passage_sentences(form.text) if s.start < end and s.end > start]
    low, high = inside[0].start, inside[-1].end
    text = form.text
    first = next((c for c in text[low:high] if is_word_char(c)), "")
    if low == 0 and "a" <= first <= "z":
        return True
    return high == len(text) and not SENTENCE_CLOSE.search(text[low:high])


def rules(form: Canonical, occurrence: Occurrence, claim: str, context: Context) -> set[str]:
    start, end = occurrence.canonical_start, occurrence.canonical_end
    w = windows(form, start, end)
    found = set()
    previous = (w.previous, w.introducer, context.previous_answer)
    if any(is_word_char(c) for c in w.lead + w.tail) or cut(form, start, end):
        found.add("context_partial")
    first = tokens(claim)[:1]
    if (
        form.text[start:end].replace("\n", " ") != claim
        or (first and first[0] in cues()["anaphors"])
        or unknown_capital(w.heading, context.tokens)
        or unknown_capital(w.introducer, context.tokens)
    ):
        found.add("context_entity")
    if '"' in w.lead + w.tail + context.edge or any(has_cue(t, ["attribution"]) for t in previous):
        found.add("context_attribution")
    if w.quote.rstrip(CLOSERS).endswith("?") or "?" in context.edge or any(has_cue(t, ["condition"]) for t in previous):
        found.add("context_condition")
    around = (w.previous, w.next, w.introducer, w.heading, context.previous_answer, context.next_answer)
    if any(has_cue(t, ["negation", "refutation"]) for t in around):
        found.add("context_negation")
    if (
        w.introducer
        or context.previous_answer.strip(BLANK).endswith(":")
        or any(has_cue(t, ["scope", "supersession"]) for t in (w.heading, w.next))
        or dated(w.heading, context.tokens)
    ):
        found.add("context_scope")
    return found


def passages_of(request: dict[str, Any]) -> list[tuple[str, str]]:
    out = []
    for i, p in enumerate(request["passages"]):
        if isinstance(p, str):
            out.append((f"p{i + 1}", p))
        else:
            out.append((str(p["id"]), str(p["text"])))
    return out


def cited(request: dict[str, Any], index: int, ids: Sequence[str]) -> list[int]:
    named: list[str] = []
    for citation in request.get("citations", []):
        if citation["sentence"] == index:
            named.extend(p for p in citation["passages"] if p not in named)
    if not named:
        return list(range(len(ids)))
    return sorted(ids.index(p) for p in named)


def ordered(reasons: set[str]) -> tuple[str, ...]:
    return tuple(sorted(reasons, key=REASONS.index))


def context_of(request: dict[str, Any], held: list[str], index: int, edge: str) -> Context:
    filled = [i for i, t in enumerate(held) if tokens(canonical(t).text)]
    before = [i for i in filled if i < index]
    after = [i for i in filled if i > index]
    question = canonical(str(request.get("question") or "")).text
    known = frozenset(tokens(question) + tokens(canonical(str(request["answer"])).text))
    return Context(
        tokens=known,
        previous_answer=canonical(held[before[-1]]).text if before else "",
        next_answer=canonical(held[after[0]]).text if after else "",
        edge=edge,
    )


def decide(request: dict[str, Any], sentence_span: tuple[int, int]) -> Decision:
    answer = str(request["answer"])
    spans = sentences(answer)
    index = spans.index(sentence_span)
    held = [answer[s:e] for s, e in spans]
    text, answer_edge = claim(held[index])
    pairs = passages_of(request)
    ids = [pid for pid, _ in pairs]
    texts = [t for _, t in pairs]
    found = find_all(held[index], texts, cited(request, index, ids))
    if not found:
        return Decision("uncertain", 0.0, ("not_verbatim",), ())
    kept = found[:MAX_OCCURRENCES]
    context = context_of(request, held, index, answer_edge)
    reasons = {"context_repeated"} if len(found) > MAX_OCCURRENCES else set()
    for occurrence in kept:
        reasons |= rules(passage_form(texts[occurrence.passage])[0], occurrence, text, context)
    evidence = tuple(Evidence(ids[o.passage], o.start, o.end, texts[o.passage][o.start : o.end]) for o in kept)
    return Decision("uncertain" if reasons else "supported", 1.0, ordered(reasons), evidence)


def recheck(request: dict[str, Any], report: dict[str, Any]) -> list[Difference]:
    spans = sentences(str(request["answer"]))
    reported = [(int(s["start"]), int(s["end"])) for s in report["sentences"]]
    if reported != spans:
        return [Difference(None, "sentences", spans, reported)]
    out = []
    for i, (span, sentence) in enumerate(zip(spans, report["sentences"], strict=True)):
        reasons = tuple(sentence["reasons"])
        if SKIPS & set(reasons):
            if sentence["verdict"] != "uncertain" or len(reasons) != 1:
                out.append(Difference(i, "skip", "uncertain with one skip reason", [sentence["verdict"], *reasons]))
            continue
        decision = decide(request, span)
        evidence = tuple(
            Evidence(str(e["passage"]), int(e["start"]), int(e["end"]), str(e["quote"])) for e in sentence["evidence"]
        )
        for field, expected, actual in (
            ("verdict", decision.verdict, sentence["verdict"]),
            ("score", decision.score, float(sentence["score"])),
            ("reasons", decision.reasons, reasons),
            ("evidence", decision.evidence, evidence),
        ):
            if expected != actual:
                out.append(Difference(i, field, expected, actual))
    return out
