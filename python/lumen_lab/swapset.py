import hashlib
import json
import random
import re
from collections.abc import Callable, Iterator, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

SEED = 20261123
CORPORA = ("rust-book", "rust-reference", "rmcp", "cuad-test", "squad-dev", "qasper-dev")
SWAPS = ("number-near", "number-scale", "unit", "date", "version", "name-near")
CONTROLS = ("exact", "format-number", "format-date", "format-version", "trim")
SWAP_QUOTA = 80
CONTROL_QUOTA = 60
DEV_SHARE = 3
CONTEXT = 300
MIN_WORDS = 8
MAX_WORDS = 60
LABEL_TYPE = "constructed (rule-built swaps and controls from committed corpora)"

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
SMALL = ("two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve")
UNITS: dict[str, tuple[str, ...]] = {
    "bytes": ("bytes", "KB", "MB", "GB", "TB"),
    "time": ("milliseconds", "seconds", "minutes", "hours", "days", "weeks", "months", "years"),
    "short-time": ("ms", "s"),
    "length": ("mm", "cm", "km"),
    "percent": ("%", "percent"),
}
UNIT_OF = {u.lower(): dim for dim, us in UNITS.items() for u in us}
SINGULAR = {u[:-1].lower(): u for us in UNITS.values() for u in us if u.endswith("s") and len(u) > 2}

NUMBER = re.compile(r"(?<![\w.$/#-])(\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?(?![\w.]\w|-\w|\d)")
LABEL = re.compile(
    r"\b(?:listing|chapter|figure|table|section|annex|appendix|rule|step|line|item|part|page|example|issue|rfc|article|clause|exhibit|schedule)\s$",
    re.IGNORECASE,
)
UNITED = re.compile(r"(?<![\w.])(\d+(?:\.\d+)?)\s?(%|[A-Za-z]+)\b")
YEAR = re.compile(r"(?<![\w.,$-])(19\d\d|20\d\d)(?![\w.,%-]\w|\s?%)")
WRITTEN_DATE = re.compile(r"\b(" + "|".join(MONTHS) + r") (\d{1,2}), (\d{4})\b")
ISO_DATE = re.compile(r"\b(\d{4})-(\d{2})-(\d{2})\b")
VERSION = re.compile(r"(?<![\w.])v?(\d+)\.(\d+)(?:\.(\d+))?(?![\w.]\w)")
TICKED = re.compile(r"`([^`\s]{2,40})`")
NAME = re.compile(r"(?<=[a-z,;:] )([A-Z][a-z]{2,}(?: [A-Z][a-z]{2,})*)")
SENTENCE_END = re.compile(r"(?<=[.!?])\s+(?=[A-Z\"(`])")


@dataclass(frozen=True)
class Sentence:
    corpus: str
    source: str
    document_id: str
    text: str
    start: int
    premise: str
    premise_start: int


@dataclass(frozen=True)
class Item:
    construction: str
    label: str
    claim: str
    sentence: Sentence


def document_id(corpus: str, rel: str) -> str:
    return hashlib.sha256(f"{corpus}/{rel}".encode()).hexdigest()[:32]


def files(root: Path, corpus: str) -> list[Path]:
    base = root / corpus
    return sorted(p for p in base.rglob("*") if p.suffix in {".md", ".txt"} and p.is_file())


def prose_blocks(text: str) -> Iterator[tuple[int, str]]:
    fenced = False
    offset = 0
    block_start = -1
    lines: list[str] = []
    for line in text.splitlines(keepends=True):
        stripped = line.strip()
        if stripped.startswith("```"):
            fenced = not fenced
        marked = stripped.startswith(("```", "#", "|", "<", "{{", "!", "[")) or line.startswith(("    ", "\t"))
        prose = not fenced and bool(stripped) and not marked
        if prose:
            if block_start < 0:
                block_start = offset
            lines.append(line)
        elif lines:
            yield block_start, "".join(lines)
            lines, block_start = [], -1
        offset += len(line)
    if lines:
        yield block_start, "".join(lines)


def sentences_of(text: str, corpus: str, rel: str) -> Iterator[Sentence]:
    doc = document_id(corpus, rel)
    for block_start, block in prose_blocks(text):
        cursor = 0
        for part in SENTENCE_END.split(block):
            at = block.index(part, cursor)
            cursor = at + len(part)
            sentence = " ".join(part.split())
            if not MIN_WORDS <= len(sentence.split()) <= MAX_WORDS or not sentence.endswith((".", "!", "?")):
                continue
            start = block_start + at
            end = start + len(part)
            left = max(0, start - CONTEXT)
            right = min(len(text), end + CONTEXT)
            yield Sentence(corpus, rel, doc, sentence, start, text[left:right], left)


def other_numbers(sentence: Sentence, pool: Sequence[str]) -> list[str]:
    return [n for n in pool if n not in sentence.premise]


def unit_after(text: str, end: int) -> str | None:
    m = re.match(r"\s?(%|[A-Za-z]+)\b", text[end:])
    if not m:
        return None
    word = m.group(1).lower()
    return word if word in UNIT_OF or word in SINGULAR else None


def plain_numbers(text: str) -> list[re.Match[str]]:
    blocked = [m.span() for p in (VERSION, YEAR, ISO_DATE, TICKED) for m in p.finditer(text)]
    return [
        m
        for m in NUMBER.finditer(text)
        if "." not in m.group(0)
        and not any(a <= m.start() < b for a, b in blocked)
        and not LABEL.search(text[max(0, m.start() - 12) : m.start()])
    ]


def replace(text: str, start: int, end: int, value: str) -> str:
    return text[:start] + value + text[end:]


def in_context(s: Sentence, key: str) -> list[str]:
    return [v for v in document_pool([s], s.premise).get(key, []) if v not in s.text]


def number_near(s: Sentence, rng: random.Random, pool: dict[str, list[str]]) -> str | None:
    found = plain_numbers(s.text)
    rng.shuffle(found)
    for m in found:
        unit = unit_after(s.text, m.end()) or ""
        rivals = in_context(s, unit) or [n for n in other_numbers(s, pool.get(unit, [])) if n != m.group(0)]
        if rivals:
            return replace(s.text, m.start(), m.end(), rng.choice(sorted(rivals)))
    return None


def number_scale(s: Sentence, rng: random.Random, _: dict[str, list[str]]) -> str | None:
    found = [m for m in plain_numbers(s.text) if int(m.group(0).replace(",", "")) > 1]
    if not found:
        return None
    m = rng.choice(found)
    value = int(m.group(0).replace(",", ""))
    scaled = value // 10 if value % 10 == 0 and rng.random() < 0.5 else value * 10
    new = f"{scaled:,}" if "," in m.group(0) else str(scaled)
    return None if new in s.premise else replace(s.text, m.start(), m.end(), new)


def unit(s: Sentence, rng: random.Random, _: dict[str, list[str]]) -> str | None:
    for m in UNITED.finditer(s.text):
        word = m.group(2)
        canonical = SINGULAR.get(word.lower(), word)
        dim = UNIT_OF.get(canonical.lower())
        if dim is None or dim == "percent" or float(m.group(1)) == 0:
            continue
        options = [u for u in UNITS[dim] if u.lower() != canonical.lower()]
        new = rng.choice(options)
        if word.lower() in SINGULAR and new.endswith("s") and len(new) > 2:
            new = new[:-1]
        claim = replace(s.text, m.start(2), m.end(2), new)
        if claim[m.start() : m.start() + len(m.group(1)) + 1 + len(new)] not in s.premise:
            return claim
    return None


def date(s: Sentence, rng: random.Random, _: dict[str, list[str]]) -> str | None:
    written = WRITTEN_DATE.search(s.text)
    if written:
        month = MONTHS[(MONTHS.index(written.group(1)) + rng.randint(1, 5)) % 12]
        return replace(s.text, written.start(1), written.end(1), month)
    years = list(YEAR.finditer(s.text))
    if not years:
        return None
    m = rng.choice(years)
    shifted = str(int(m.group(1)) + rng.choice((-5, -4, -3, -2, -1, 1, 2, 3, 4, 5)))
    return None if shifted in s.premise else replace(s.text, m.start(1), m.end(1), shifted)


def version(s: Sentence, rng: random.Random, _: dict[str, list[str]]) -> str | None:
    found = [m for m in VERSION.finditer(s.text) if not YEAR.fullmatch(m.group(1))]
    if not found:
        return None
    m = rng.choice(found)
    group = 3 if m.group(3) is not None else 2
    value = int(m.group(group))
    new = str(value - 1 if value > 0 and rng.random() < 0.5 else value + 1)
    claim = replace(s.text, m.start(group), m.end(group), new)
    changed = claim[m.start() : m.end() + len(new) - len(m.group(group))]
    return None if changed in s.premise else claim


def name_near(s: Sentence, rng: random.Random, pool: dict[str, list[str]]) -> str | None:
    for pattern, key in ((TICKED, "ticked"), (NAME, "name")):
        found = list(pattern.finditer(s.text))
        rng.shuffle(found)
        for m in found:
            rivals = in_context(s, key) or [n for n in pool.get(key, []) if n != m.group(1) and n not in s.premise]
            if rivals:
                return replace(s.text, m.start(1), m.end(1), rng.choice(sorted(rivals)))
    return None


def exact(s: Sentence, _: random.Random, __: dict[str, list[str]]) -> str | None:
    return s.text


def format_number(s: Sentence, rng: random.Random, _: dict[str, list[str]]) -> str | None:
    for m in plain_numbers(s.text):
        raw = m.group(0)
        value = int(raw.replace(",", ""))
        if "," in raw:
            return replace(s.text, m.start(), m.end(), str(value))
        if value >= 1000:
            return replace(s.text, m.start(), m.end(), f"{value:,}")
        if 2 <= value <= 12 and unit_after(s.text, m.end()) is None:
            return replace(s.text, m.start(), m.end(), SMALL[value - 2])
    return None


def format_date(s: Sentence, _: random.Random, __: dict[str, list[str]]) -> str | None:
    written = WRITTEN_DATE.search(s.text)
    if written:
        month = MONTHS.index(written.group(1)) + 1
        iso = f"{written.group(3)}-{month:02d}-{int(written.group(2)):02d}"
        return replace(s.text, written.start(), written.end(), iso)
    iso_match = ISO_DATE.search(s.text)
    if iso_match and 1 <= int(iso_match.group(2)) <= 12:
        month_name = MONTHS[int(iso_match.group(2)) - 1]
        text = f"{month_name} {int(iso_match.group(3))}, {iso_match.group(1)}"
        return replace(s.text, iso_match.start(), iso_match.end(), text)
    return None


def format_version(s: Sentence, _: random.Random, __: dict[str, list[str]]) -> str | None:
    for m in VERSION.finditer(s.text):
        if m.group(3) == "0":
            return replace(s.text, m.end(2), m.end(3), "")
        if m.group(3) is None:
            return replace(s.text, m.end(2), m.end(2), ".0")
    return None


def trim(s: Sentence, _: random.Random, __: dict[str, list[str]]) -> str | None:
    head, sep, tail = s.text.partition(", ")
    if not sep or len(tail.split()) < MIN_WORDS or len(head.split()) > 12:
        return None
    return tail[0].upper() + tail[1:]


BUILDERS: dict[str, Callable[[Sentence, random.Random, dict[str, list[str]]], str | None]] = {
    "number-near": number_near,
    "number-scale": number_scale,
    "unit": unit,
    "date": date,
    "version": version,
    "name-near": name_near,
    "exact": exact,
    "format-number": format_number,
    "format-date": format_date,
    "format-version": format_version,
    "trim": trim,
}


def document_pool(sentences: Sequence[Sentence], text: str | None = None) -> dict[str, list[str]]:
    pool: dict[str, set[str]] = {}
    for body in [text] if text is not None else [s.text for s in sentences]:
        for m in plain_numbers(body):
            pool.setdefault(unit_after(body, m.end()) or "", set()).add(m.group(0))
        for m in TICKED.finditer(body):
            pool.setdefault("ticked", set()).add(m.group(1))
        for m in NAME.finditer(body):
            pool.setdefault("name", set()).add(m.group(1))
    return {k: sorted(v) for k, v in pool.items()}


def candidates(root: Path, corpus: str) -> list[tuple[Sentence, dict[str, list[str]]]]:
    out: list[tuple[Sentence, dict[str, list[str]]]] = []
    for path in files(root, corpus):
        rel = path.relative_to(root / corpus).as_posix()
        text = path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n")
        found = list(sentences_of(text, corpus, rel))
        pool = document_pool(found)
        out.extend((s, pool) for s in found)
    return out


def split_of(doc: str, seed: int) -> str:
    return "dev" if int(hashlib.sha256(f"{seed}:{doc}".encode()).hexdigest()[:8], 16) % 10 < DEV_SHARE else "test"


def build(root: Path, seed: int = SEED, corpora: Sequence[str] = CORPORA) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    pools = {c: candidates(root, c) for c in corpora}
    for c in corpora:
        rng.shuffle(pools[c])
    used: set[tuple[str, int]] = set()
    items: list[Item] = []
    for construction in SWAPS + CONTROLS:
        quota = SWAP_QUOTA if construction in SWAPS else CONTROL_QUOTA
        label = "unsupported" if construction in SWAPS else "supported"
        cursors = dict.fromkeys(corpora, 0)
        taken = 0
        while taken < quota and any(cursors[c] < len(pools[c]) for c in corpora):
            for c in corpora:
                if taken >= quota:
                    break
                while cursors[c] < len(pools[c]):
                    s, pool = pools[c][cursors[c]]
                    cursors[c] += 1
                    key = (s.document_id, s.start)
                    if key in used:
                        continue
                    claim = BUILDERS[construction](s, rng, pool)
                    if claim is None or (label == "unsupported" and claim == s.text):
                        continue
                    used.add(key)
                    items.append(Item(construction, label, claim, s))
                    taken += 1
                    break
    return [row(i, n, seed) for n, i in enumerate(items)]


def build_pool(
    root: Path, taken: Sequence[dict[str, Any]], seed: int = SEED, corpora: Sequence[str] = CORPORA
) -> list[dict[str, Any]]:
    rng = random.Random(seed + 1)
    used = {(r["premise"]["document_id"], r["start"]) for r in taken}
    items: list[Item] = []
    for c in corpora:
        for s, pool in candidates(root, c):
            if split_of(s.document_id, seed) != "dev" or (s.document_id, s.start) in used:
                continue
            for construction in [*rng.sample(CONTROLS[1:], len(CONTROLS) - 1), "exact"]:
                claim = BUILDERS[construction](s, rng, pool)
                if claim is not None:
                    items.append(Item(construction, "supported", claim, s))
                    break
    return [dict(row(i, n, seed), id=f"pool-{n:05d}") for n, i in enumerate(items)]


def row(item: Item, n: int, seed: int) -> dict[str, Any]:
    s = item.sentence
    return {
        "id": f"v2-{n:04d}",
        "claim": item.claim,
        "label": item.label,
        "construction": item.construction,
        "premise": {"document_id": s.document_id, "start": s.premise_start, "text": s.premise},
        "corpus": s.corpus,
        "source": s.source,
        "start": s.start,
        "split": split_of(s.document_id, seed),
        "rival_in_premise": item.label == "unsupported"
        and all(w in s.premise for w in added_words(s.text, item.claim)),
    }


def added_words(text: str, claim: str) -> list[str]:
    original = set(text.split())
    return [w.strip(".,;:()") for w in claim.split() if w not in original]


def counts(rows: Sequence[dict[str, Any]]) -> dict[str, dict[str, int]]:
    out: dict[str, dict[str, int]] = {}
    for r in rows:
        bucket = out.setdefault(r["construction"], {"dev": 0, "test": 0})
        bucket[r["split"]] += 1
    return out


def write(rows: Sequence[dict[str, Any]], out: Path) -> str:
    body = "".join(json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n" for r in rows).encode()
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(body)
    return hashlib.sha256(body).hexdigest()


def generate(
    root: Path, out: Path, seed: int = SEED, corpora: Sequence[str] = CORPORA, pool_out: Path | None = None
) -> dict[str, Any]:
    rows = build(root, seed, corpora)
    report = {
        "seed": seed,
        "generator_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "sha256": write(rows, out),
        "items": len(rows),
        "counts": counts(rows),
        "label_type": LABEL_TYPE,
    }
    if pool_out is not None:
        pool = build_pool(root, rows, seed, corpora)
        report["pool"] = {"sha256": write(pool, pool_out), "items": len(pool), "counts": counts(pool)}
    return report
