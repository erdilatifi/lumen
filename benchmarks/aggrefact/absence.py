import math
import re
from collections.abc import Iterable
from dataclasses import dataclass
from functools import lru_cache

UNITS: dict[str, float] = {
    "byte": 1.0, "bytes": 1.0, "kb": 1e3, "kib": 1024.0, "mb": 1e6, "mib": 1_048_576.0, "gb": 1e9,
    "gib": 1_073_741_824.0, "tb": 1e12, "tib": 1_099_511_627_776.0, "ns": 1e-9, "µs": 1e-6, "us": 1e-6,
    "ms": 1e-3, "sec": 1.0, "secs": 1.0, "second": 1.0, "seconds": 1.0, "min": 60.0, "mins": 60.0,
    "minute": 60.0, "minutes": 60.0, "hour": 3600.0, "hours": 3600.0, "day": 86_400.0, "days": 86_400.0,
    "week": 604_800.0, "weeks": 604_800.0, "month": 1.0, "months": 1.0, "year": 1.0, "years": 1.0, "mm": 1e-3,
    "cm": 1e-2, "km": 1e3, "metre": 1.0, "metres": 1.0, "meter": 1.0, "meters": 1.0, "inch": 0.0254,
    "inches": 0.0254, "ft": 0.3048, "mile": 1609.344, "miles": 1609.344, "kg": 1e3, "gram": 1.0, "grams": 1.0,
    "lb": 453.59237, "lbs": 453.59237, "usd": 1.0, "eur": 1.0, "gbp": 1.0, "dollar": 1.0, "dollars": 1.0,
    "x": 1.0, "times": 1.0, "%": 1.0, "percent": 1.0,
}  # fmt: skip
MULTIPLIERS: dict[str, float] = {"hundred": 1e2, "thousand": 1e3, "million": 1e6, "billion": 1e9}
SHORT_MULTIPLIERS: dict[str, float] = {"k": 1e3, "m": 1e6, "mn": 1e6, "bn": 1e9, "b": 1e9, "tn": 1e12}
ONES = (
    "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen "
    "seventeen eighteen nineteen twenty"
).split()
TENS: dict[str, float] = {
    "twenty": 20.0, "thirty": 30.0, "forty": 40.0, "fifty": 50.0, "sixty": 60.0, "seventy": 70.0,
    "eighty": 80.0, "ninety": 90.0,
}  # fmt: skip
ORDINALS = ("first", "", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth")
MONTHS = ("january february march april may june july august september october november december").split()
HEDGES = {"about", "around", "approximately", "roughly", "nearly", "almost", "over", "under", "~"}
HEDGE_PAIRS = {("more", "than"), ("less", "than"), ("at", "least"), ("at", "most"), ("up", "to")}
PARTICLES = {"van", "von", "de", "der", "da", "di", "le", "la", "du"}
STOPWORDS = set(
    (
        "the and for are but not you all any can had her was one our out has have this that with they from what "
        "when which will would there their been were than then them these those into also only such some each "
        "other more most very just about over your does how why who use used using its may must should could "
        "where here able being both same"
    ).split()
)
ABBREVIATIONS = (
    ("max", "maximum"), ("min", "minimum"), ("len", "length"), ("err", "error"), ("msg", "message"),
    ("req", "request"), ("cfg", "config"),
)  # fmt: skip
COUNTRY_FORMS = (
    ("united states", "united states of america", "us", "usa", "america"),
    ("united kingdom", "uk", "britain", "great britain"),
    ("european union", "eu"),
    ("united nations", "un"),
    ("united arab emirates", "uae"),
)

TOKEN = re.compile(
    r"`[^`]+`|(?:\.{0,2}/|~/)?\w(?:[\w.,:/\\'’-]*\w)?(?:\(\))?|--?[A-Za-z][A-Za-z0-9-]*|[-+−]\d+(?:[.,]\d+)*|\S"
)
IDENTIFIER = re.compile(
    r"^(?:.*[A-Za-z0-9]_[A-Za-z].*|_[A-Za-z].*|[a-z]+[A-Z].*|[A-Z][a-z0-9]+[A-Z].*|[A-Z][A-Z0-9]*[0-9][A-Z0-9]*|"
    r"[a-z_][a-z0-9_]+(?:\.[a-z_][a-z0-9_]+)+|--?[A-Za-z][A-Za-z0-9-]*|.*[A-Za-z0-9_]\.(?:rs|py|toml|json|yaml|yml|"
    r"md|txt|js|mjs|ts|tsx|jsx|go|c|h|cc|cpp|hpp|java|kt|rb|sh|ps1|lock|html|css|sql|csv|xml|ini|cfg|conf|log|wasm|"
    r"so|dll|exe|zip|tar|gz|pdf|png|jpg|svg))$"
)
PLAIN = re.compile(r"^[-+−]?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?$")
GLUED = re.compile(r"^(\d+(?:\.\d+)?)([A-Za-zµ]+)$")
DIGITS = re.compile(r"\d{1,3}(?:,\d{3})+(?:\.\d+)?|\d+(?:\.\d+)?")
WORD = re.compile(r"[^\W\d_]+(?:['’][^\W\d_]+)*")


def possessive(text: str) -> str:
    return text[:-2] if text.endswith(("'s", "’s")) else text


def lemma(word: str) -> str:
    if word.endswith("ies") and len(word) >= 6:
        return word[:-3] + "y"
    for suffix in ("ing", "ed", "s"):
        if word.endswith(suffix) and len(word) - len(suffix) >= 3:
            word = word[: -len(suffix)]
            break
    return word[:-1] if len(word) > 3 and word.endswith("e") else word


def is_content(word: str) -> bool:
    return len(word) > 2 and word not in STOPWORDS


def content_lemmas(text: str) -> list[str]:
    out = []
    for match in WORD.finditer(text):
        word = possessive(match.group().lower())
        if is_content(word) and word not in ONES and word not in TENS and word not in MULTIPLIERS:
            out.append(lemma(word))
    return out


def is_month(text: str) -> bool:
    if not text[:1].isupper():
        return False
    lower = text.rstrip(".").lower()
    return any(
        m == lower or (lower != "may" and m.startswith(lower) and (len(lower) == 3 or lower == "sept")) for m in MONTHS
    )


def is_name(text: str) -> bool:
    return (
        text[:1].isupper()
        and not is_month(text)
        and (is_content(possessive(text.lower())) or (len(text) >= 2 and text.isupper()))
    )


def is_identifier(text: str) -> bool:
    return (
        text.startswith(("`", "/", "./", "../", "~/"))
        or "::" in text
        or text.endswith("()")
        or "\\" in text
        or text.count("/") >= 2
        or IDENTIFIER.match(text) is not None
    ) and text.lower() not in UNITS


@dataclass(frozen=True)
class Number:
    values: tuple[float, ...]
    raw: tuple[float, ...]
    ordinal: bool = False
    word: str = ""


def amount(text: str) -> Number | None:
    if PLAIN.match(text):
        value = float(text.replace(",", "").replace("+", "").replace("−", "-"))
        return Number((value,), (value,))
    glued = GLUED.match(text)
    if glued:
        value, suffix = float(glued[1]), glued[2].lower()
        if suffix in ("st", "nd", "rd", "th") and "." not in glued[1]:
            return Number((value,), (value,))
        scale = SHORT_MULTIPLIERS.get(suffix, UNITS.get(suffix))
        return None if scale is None else Number((value * scale,), (value,))
    lower = text.lower()
    if lower in ONES:
        return Number((float(ONES.index(lower)),), (float(ONES.index(lower)),), word=lower)
    if lower in ORDINALS and lower:
        value = float(ORDINALS.index(lower) + 1)
        return Number((value,), (value,), ordinal=True, word=lower)
    tens, _, ones = lower.partition("-")
    if tens in TENS and (not ones or ones in ONES[1:10]):
        value = TENS[tens] + (ONES.index(ones) if ones else 0)
        return Number((value,), (value,), word=lower)
    return None


def numbers(text: str) -> list[tuple[Number, bool]]:
    tokens = TOKEN.findall(text)
    out: list[tuple[Number, bool]] = []
    i = 0
    while i < len(tokens):
        found = amount(tokens[i])
        if found is None:
            if "-" in tokens[i]:
                parts = [amount(p) for p in tokens[i].split("-") if PLAIN.match(p)]
                out += [(p, False) for p in parts if p is not None]
            i += 1
            continue
        first = i - 1 if i and tokens[i - 1] in ("$", "€", "£") else i
        before = [t.lower() for t in tokens[max(first - 2, 0) : first]]
        hedged = bool(before) and (before[-1] in HEDGES or tuple(before) in HEDGE_PAIRS)
        values, raw, last = found.values, found.raw, i
        following = tokens[last + 1].lower() if last + 1 < len(tokens) else ""
        if following in MULTIPLIERS:
            values = tuple(v * MULTIPLIERS[following] for v in values)
            last += 1
            following = tokens[last + 1].lower() if last + 1 < len(tokens) else ""
        if GLUED.match(tokens[i]) is None and following in UNITS:
            values = tuple(v * UNITS[following] for v in values)
        out.append((Number(values, raw, found.ordinal, found.word), hedged))
        i = last + 1
    return out


def claim_numbers(text: str) -> list[float]:
    return [
        v
        for number, hedged in numbers(text)
        if not hedged and not number.ordinal and number.word != "one"
        for v in number.values
    ]


def evidence_numbers(text: str) -> frozenset[float]:
    found = {float(m.group().replace(",", "")) for m in DIGITS.finditer(text)}
    for number, _ in numbers(text):
        found.update(number.values)
        found.update(number.raw)
    return frozenset(round(v, 6) for v in found)


def has_number(value: float, found: frozenset[float]) -> bool:
    return round(value, 6) in found or round(abs(value), 6) in found


def form(token: str) -> str:
    return possessive(token.lower()).replace(".", "")


def names(text: str) -> list[list[str]]:
    tokens = TOKEN.findall(text)
    out = []
    i = 0
    while i < len(tokens):
        if not is_name(tokens[i]):
            i += 1
            continue
        run, last = [tokens[i]], i
        while True:
            if last + 1 < len(tokens) and is_name(tokens[last + 1]):
                run.append(tokens[last + 1])
                last += 1
            elif last + 2 < len(tokens) and tokens[last + 1].lower() in PARTICLES and is_name(tokens[last + 2]):
                run += tokens[last + 1 : last + 3]
                last += 2
            else:
                break
        out.append(run)
        i = last + 1
    return out


def initials(run: list[str]) -> str:
    return "".join(t[0] for t in run if t[:1].isupper()).lower()


def identifier_key(raw: str) -> str:
    key = raw.strip().strip("`").strip().removesuffix("()").strip(".,;:!?\"'")
    return key.replace("::", "/").replace(".", "/").replace("\\", "/").lower()


@dataclass(frozen=True)
class Evidence:
    phrases: str
    lower: str
    lemmas: frozenset[str]
    numbers: frozenset[float]

    def has_phrase(self, phrase: str) -> bool:
        return f" {phrase} " in self.phrases


@lru_cache(maxsize=4)
def evidence(doc: str) -> Evidence:
    forms: list[str] = []
    for token in TOKEN.findall(doc):
        forms.append(form(token))
        if "-" in token:
            forms += [form(p) for p in token.split("-")]
    phrases = " " + " ".join(forms) + " "
    lemmas = set(content_lemmas(doc))
    for short, long in ABBREVIATIONS:
        if lemma(short) in lemmas or lemma(long) in lemmas:
            lemmas.update((lemma(short), lemma(long)))
    for group in COUNTRY_FORMS:
        long_forms = [g for g in group if len(g) > 3]
        upper = any(re.search(rf"\b{'[.]?'.join(g.upper())}\b", doc) for g in group if len(g) <= 3)
        if upper or any(f" {g} " in phrases for g in long_forms):
            lemmas.update(lemma(w) for g in group for w in g.split())
    lemmas.update(initials(run) for run in names(doc) if len(run) > 1)
    return Evidence(phrases, doc.lower(), frozenset(lemmas), evidence_numbers(doc))


def name_found(run: list[str], found: Evidence) -> bool:
    parts = [form(t) for t in run]
    phrase = " ".join(parts)
    if found.has_phrase(phrase) or found.has_phrase(parts[-1]) or found.has_phrase(initials(run)):
        return True
    return any(phrase in group and any(found.has_phrase(g) for g in group) for group in COUNTRY_FORMS)


def novel_number(doc: str, claim: str) -> bool:
    found = evidence(doc).numbers
    return any(not has_number(v, found) for v in claim_numbers(claim))


def novel_name(doc: str, claim: str) -> bool:
    found = evidence(doc)
    for token in TOKEN.findall(claim):
        if is_identifier(token):
            key = identifier_key(token)
            raw = token.strip("`").lower()
            if raw not in found.lower and not found.has_phrase(form(token)) and key not in found.lower:
                return True
    return any(len(run) > 1 and not name_found(run, found) for run in names(claim))


def document_idf(docs: Iterable[str]) -> tuple[dict[str, float], float]:
    unique = set(docs)
    counts: dict[str, int] = {}
    for doc in unique:
        for word in set(content_lemmas(doc)):
            counts[word] = counts.get(word, 0) + 1
    size = len(unique)
    weights = {word: math.log((size + 1) / (count + 1)) + 1 for word, count in counts.items()}
    return weights, math.log(size + 1) + 1


def novel_mass(doc: str, claim: str, idf: tuple[dict[str, float], float]) -> float:
    weights, unseen = idf
    found = evidence(doc)
    total = missing = 0.0
    for word in set(content_lemmas(claim)):
        weight = weights.get(word, unseen)
        total += weight
        missing += weight * (word not in found.lemmas)
    for value in set(claim_numbers(claim)):
        total += unseen
        missing += unseen * (not has_number(value, found.numbers))
    return missing / total if total else 0.0
