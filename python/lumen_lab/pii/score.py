import re
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import Any

import numpy as np

Span = tuple[int, int]
Found = tuple[int, int, float, str]

TAB_TITLES = re.compile(r"\b(?:mr|mrs|ms|no|nr|about)\b", re.IGNORECASE)
TYPE_WORDS = (
    ("email", "email"),
    ("iban", "iban"),
    ("credit", "card"),
    ("card", "card"),
    ("phone", "phone"),
    ("fax", "phone"),
    ("birth", "dob"),
    ("dob", "dob"),
    ("passport", "passport"),
    ("licen", "licence"),
    ("tax", "tax_id"),
    ("social security", "national_id"),
    ("ssn", "national_id"),
    ("nino", "national_id"),
    ("national", "national_id"),
    ("identity", "national_id"),
    ("government", "national_id"),
    ("employee", "employee_id"),
    ("customer", "customer_id"),
    ("medical record", "medical_record"),
    ("health", "medical_record"),
    ("routing", "bank_account"),
    ("bank", "bank_account"),
    ("account number", "bank_account"),
    ("username", "username"),
    ("user name", "username"),
    ("handle", "username"),
    ("ip address", "ip"),
    ("ipv", "ip"),
    ("url", "url"),
    ("web", "url"),
    ("password", "secret"),
    ("secret", "secret"),
    ("key", "secret"),
    ("token", "secret"),
    ("address", "address"),
    ("location", "address"),
    ("street", "address"),
    ("city", "address"),
    ("zip", "address"),
    ("postcode", "address"),
    ("name", "name"),
    ("person", "name"),
    ("ip", "ip"),
    ("per", "name"),
)


def kind_of(label: str) -> str:
    plain = label.lower().replace("_", " ").replace("-", " ")
    if plain in ("email address", "email"):
        return "email"
    return next((kind for word, kind in TYPE_WORDS if word in plain), "")


@dataclass(frozen=True)
class Gold:
    kind: str
    mentions: tuple[Span, ...]
    direct: bool = True
    form: str = "normal"
    subtype: str = ""


@dataclass(frozen=True)
class Doc:
    id: str
    half: str
    stratum: str
    text: str
    entities: tuple[Gold, ...]
    allowed: tuple[Span, ...]
    traps: tuple[Span, ...] = ()


def mask(spans: Iterable[Span]) -> int:
    out = 0
    for start, end in spans:
        if end > start >= 0:
            out |= ((1 << (end - start)) - 1) << start
    return out


def alnum_mask(text: str) -> int:
    bits = "".join("1" if c.isalnum() else "0" for c in reversed(text))
    return int(bits, 2) if bits else 0


def regions(spans: Sequence[Span]) -> list[Span]:
    out: list[Span] = []
    for start, end in sorted(spans):
        if out and start <= out[-1][1]:
            out[-1] = (out[-1][0], max(out[-1][1], end))
        else:
            out.append((start, end))
    return out


@dataclass(frozen=True)
class Prepared:
    doc: Doc
    alnum: int
    allowed: int
    gold: int
    entities: tuple[tuple[Gold, tuple[int, ...]], ...]
    traps: tuple[int, ...]


def prepare(doc: Doc) -> Prepared:
    alnum = alnum_mask(doc.text)
    wanted = alnum
    if doc.half == "tab":
        wanted &= ~mask(m.span() for m in TAB_TITLES.finditer(doc.text))
    entities = tuple((e, tuple(mask([m]) & wanted for m in e.mentions)) for e in doc.entities)
    gold = 0
    for _, masks in entities:
        for m in masks:
            gold |= m
    return Prepared(doc, alnum, mask(doc.allowed) & alnum, gold, entities, tuple(mask([t]) & alnum for t in doc.traps))


@dataclass
class EntityScore:
    kind: str
    form: str
    subtype: str
    direct: bool
    caught: bool
    overlapped: bool
    typed: bool
    chars: int
    covered: int


@dataclass
class DocScore:
    id: str
    half: str
    stratum: str
    entities: list[EntityScore] = field(default_factory=list)
    right: int = 0
    redacted: int = 0
    trap_hits: int = 0
    trap_sentences: int = 0
    predicted: list[tuple[str, bool]] = field(default_factory=list)


def score_doc(prepared: Prepared, found: Sequence[Found]) -> DocScore:
    doc = prepared.doc
    spans = [(start, end) for start, end, _, _ in found]
    predicted = mask(spans) & prepared.alnum
    out = DocScore(doc.id, doc.half, doc.stratum, trap_sentences=len(doc.traps))
    out.right = (predicted & prepared.allowed).bit_count()
    out.redacted = predicted.bit_count()
    typed: dict[str, int] = {}
    for start, end, _, label in found:
        kind = kind_of(label)
        bits = mask([(start, end)]) & prepared.alnum
        typed[kind] = typed.get(kind, 0) | bits
        out.predicted.append((kind, bool(bits & prepared.gold)))
    for entity, masks in prepared.entities:
        total = sum(m.bit_count() for m in masks)
        covered = sum((m & predicted).bit_count() for m in masks)
        overlapped = covered > 0
        out.entities.append(
            EntityScore(
                entity.kind,
                entity.form,
                entity.subtype,
                entity.direct,
                covered == total and total > 0,
                overlapped,
                any(m & typed.get(entity.kind, 0) for m in masks),
                total,
                covered,
            )
        )
    if prepared.traps:
        for region in regions(spans):
            bits = mask([region]) & prepared.alnum
            out.trap_hits += sum(1 for t in prepared.traps if bits & t)
    return out


def ratio(top: int, bottom: int) -> float | None:
    return top / bottom if bottom else None


def mean(values: Sequence[float]) -> float:
    return sum(values) / len(values) if values else 0.0


def half_metrics(scores: Sequence[DocScore]) -> dict[str, Any]:
    entities = [e for s in scores for e in s.entities]
    redacted = sum(s.redacted for s in scores)
    return {
        "documents": len(scores),
        "entities": len(entities),
        "caught_recall": ratio(sum(e.caught for e in entities), len(entities)),
        "overlap_recall": ratio(sum(e.overlapped for e in entities), len(entities)),
        "char_coverage": ratio(sum(e.covered for e in entities), sum(e.chars for e in entities)),
        "typed_recall": ratio(sum(e.typed for e in entities), len(entities)),
        "precision": ratio(sum(s.right for s in scores), redacted),
        "redacted_chars": redacted,
    }


def by_type(scores: Sequence[DocScore]) -> dict[str, dict[str, Any]]:
    caught: dict[str, list[bool]] = {}
    predicted: dict[str, list[bool]] = {}
    for score in scores:
        for entity in score.entities:
            caught.setdefault(entity.kind, []).append(entity.caught)
        for kind, hit in score.predicted:
            predicted.setdefault(kind, []).append(hit)
    out = {}
    for kind, values in sorted(caught.items()):
        recall = sum(values) / len(values)
        hits = predicted.get(kind, [])
        precision = ratio(sum(hits), len(hits))
        f1 = None if precision is None or precision + recall == 0 else 2 * precision * recall / (precision + recall)
        out[kind] = {
            "entities": len(values),
            "recall": recall,
            "precision": precision,
            "f1": f1,
            "fn_rate": 1 - recall,
            "fp_rate": None if precision is None else 1 - precision,
        }
    return out


def primary_halves(scores: Sequence[DocScore]) -> dict[str, float]:
    g = [s for s in scores if s.half == "g" and s.stratum == "en"]
    tab = [e for s in scores if s.half == "tab" for e in s.entities if e.direct]
    out = {}
    if g:
        out["g"] = mean([row["recall"] for row in by_type(g).values()])
    if tab:
        out["tab"] = sum(e.caught for e in tab) / len(tab)
    return out


def report(scores: Sequence[DocScore]) -> dict[str, Any]:
    g = [s for s in scores if s.half == "g" and s.stratum == "en"]
    foreign = [s for s in scores if s.half == "g" and s.stratum != "en"]
    tab = [s for s in scores if s.half == "tab"]
    halves = primary_halves(scores)
    out: dict[str, Any] = {"primary": mean(list(halves.values())), "halves": halves}
    if g:
        forms: dict[str, list[bool]] = {}
        floor: dict[str, list[bool]] = {}
        for entity in (e for s in g for e in s.entities):
            forms.setdefault(entity.form, []).append(entity.caught)
            if entity.form == "normal" and (entity.kind in ("email", "iban", "card") or entity.subtype == "pattern"):
                floor.setdefault("secret" if entity.subtype else entity.kind, []).append(entity.caught)
        traps = sum(s.trap_sentences for s in g)
        out["g"] = half_metrics(g) | {
            "types": by_type(g),
            "forms": {k: sum(v) / len(v) for k, v in sorted(forms.items())},
            "normal_floor": {k: sum(v) / len(v) for k, v in sorted(floor.items())},
            "trap_fp_per_1000": ratio(1000 * sum(s.trap_hits for s in g), traps),
        }
    if foreign:
        out["foreign"] = half_metrics(foreign)
    if tab:
        out["tab"] = half_metrics(tab)
        for name, wanted in (("direct", True), ("quasi", False)):
            entities = [e for s in tab for e in s.entities if e.direct is wanted]
            out["tab"][name] = {
                "entities": len(entities),
                "caught_recall": ratio(sum(e.caught for e in entities), len(entities)),
            }
    return out


def score_all(docs: Sequence[Prepared], found: Mapping[str, Sequence[Found]]) -> list[DocScore]:
    return [score_doc(p, found.get(p.doc.id, ())) for p in docs]


def matrices(scores: Sequence[DocScore], kinds: Sequence[str]) -> tuple[np.ndarray, np.ndarray]:
    caught = np.zeros((len(scores), len(kinds)))
    total = np.zeros((len(scores), len(kinds)))
    index = {k: i for i, k in enumerate(kinds)}
    for row, score in enumerate(scores):
        for entity in score.entities:
            if score.half == "tab" and not entity.direct:
                continue
            column = index["direct" if score.half == "tab" else entity.kind]
            caught[row, column] += entity.caught
            total[row, column] += 1
    return caught, total
