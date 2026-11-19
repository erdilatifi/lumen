import random
import re
from collections.abc import Callable, Sequence
from dataclasses import asdict, dataclass
from typing import Any

import numpy as np

from lumen_lab import stats
from lumen_lab.llm import parse_json
from lumen_lab.paths import ROOT
from lumen_lab.stats import Estimate

LABELS = ("supported", "partial", "unsupported")
JUDGE_PROMPT = ROOT / "configs" / "prompts" / "judge.md"
MIX = {"exact": 20, "trimmed": 15, "partial": 20, "negated": 20, "swapped": 15, "foreign": 10}
LABEL_OF = {
    "exact": "supported",
    "trimmed": "supported",
    "partial": "partial",
    "negated": "unsupported",
    "swapped": "unsupported",
    "foreign": "unsupported",
    "number-near": "unsupported",
    "number-far": "unsupported",
    "name-near": "unsupported",
    "name-far": "unsupported",
}
SWAPS = {"exact": 30, "number-near": 20, "number-far": 20, "name-near": 20, "name-far": 20}

SENTENCE = re.compile(r"(?<=[.!?])\s+(?=[A-Z])")
AUXILIARY = re.compile(r"\b(is|are|can|must|will|does|do|should|was|were|has|have)\b")
NEGATION = re.compile(r"\b(not|never|cannot)\b|n't\b")
WORD = re.compile(r"[A-Za-z][a-z]{5,}")
NUMBER = re.compile(r"\d+(?:[.,]\d+)*")
IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*")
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


@dataclass(frozen=True)
class Chunk:
    document_id: str
    start: int
    text: str


@dataclass(frozen=True)
class Claim:
    id: str
    claim: str
    label: str
    construction: str
    premise: dict[str, Any]

    def payload(self) -> dict[str, Any]:
        return asdict(self)


def prose(text: str) -> str:
    return " ".join(text.split())


def sentences(text: str) -> list[str]:
    lines = [ln for ln in text.split("\n") if not ln.lstrip().startswith(("#", "-", "*", "|", "`", ">", "<"))]
    out = []
    for s in SENTENCE.split(prose(" ".join(lines))):
        words = s.split()
        if 8 <= len(words) <= 40 and s.endswith(".") and "`" not in s and "[" not in s:
            out.append(s)
    return out


def trimmed(sentence: str) -> str | None:
    lead, sep, rest = sentence.partition(", ")
    if sep and len(lead.split()) <= 5 and len(rest.split()) >= 6:
        return rest[0].upper() + rest[1:]
    stripped = re.sub(r"\s*\([^)]*\)", "", sentence)
    return stripped if stripped != sentence else None


def negated(sentence: str) -> str | None:
    if NEGATION.search(sentence):
        return None
    match = AUXILIARY.search(sentence)
    if not match:
        return None
    return sentence[: match.end()] + " not" + sentence[match.end() :]


def swapped(sentence: str, donor: str) -> str | None:
    own = {w.lower() for w in WORD.findall(sentence)}
    targets = sorted(WORD.findall(sentence), key=len, reverse=True)
    replacements = [w for w in WORD.findall(donor) if w.lower() not in own]
    if not targets or not replacements:
        return None
    return re.sub(rf"\b{re.escape(targets[0])}\b", replacements[0].lower(), sentence, count=1)


def joined(sentence: str, donor: str) -> str:
    clause = donor.rstrip(".")
    return f"{sentence.rstrip('.')}, and {clause[0].lower()}{clause[1:]}."


def _wordlike(c: str | None) -> bool:
    return c is not None and c.isascii() and (c.isalnum() or c == "_")


def _side(near: str | None, far: str | None) -> bool:
    if near == "-":
        return _wordlike(far)
    return _wordlike(near) or near == "/"


def _at(text: str, i: int) -> str | None:
    return text[i] if i < len(text) else None


def glued(text: str, start: int, end: int) -> bool:
    before, after = text[:start][::-1], text[end:]
    return _side(_at(before, 0), _at(before, 1)) or _side(_at(after, 0), _at(after, 1))


def enumerator(text: str, start: int, end: int) -> bool:
    before = text[:start].rstrip()
    return not text[end:].rstrip().rstrip(".") and (not before or before.endswith((".", "!", "?", ":")))


def quantities(text: str) -> list[tuple[int, int, str]]:
    digits = [
        (m.start(), m.end(), m.group().replace(",", ""))
        for m in NUMBER.finditer(text)
        if not glued(text, m.start(), m.end()) and not enumerator(text, m.start(), m.end())
    ]
    words = [
        (m.start(), m.end(), str(NUMBER_WORDS.index(m.group().lower())))
        for m in IDENT.finditer(text)
        if m.group().lower() in NUMBER_WORDS
    ]
    return sorted(digits + words)


def is_name(word: str, sentence_start: bool) -> bool:
    return (
        "_" in word
        or "::" in word
        or any(c.isupper() for c in word[1:])
        or any(c.isdigit() for c in word)
        or (word[0].isupper() and len(word) > 1 and not sentence_start)
    )


def names(text: str) -> list[tuple[int, int, str]]:
    out = []
    for m in IDENT.finditer(text):
        before = text[: m.start()].rstrip()
        start = not before or before.endswith((".", "!", "?", ":", '"', "\u201c", "("))
        if is_name(m.group(), start):
            out.append((m.start(), m.end(), m.group()))
    return out


def plain(sentence: str) -> bool:
    return sentence[0].isupper() and not any(c in sentence for c in "{}$<>_*#|/")


def number_swap(sentence: str, values: set[str], near: bool, rng: random.Random) -> str | None:
    found = quantities(sentence)
    targets = [(s, e, v) for s, e, v in found if v.isdigit() and sentence[s:e].lower() != "one"]
    if not targets:
        return None
    start, end, value = rng.choice(targets)
    own = {v for _, _, v in found}
    if near:
        options = sorted(v for v in values if v.isdigit() and v not in own)
    else:
        n = int(value)
        options = [str(c) for c in (n + 1, n + 2, n * 2, n + 10) if str(c) not in values][:1]
    if not options:
        return None
    new = rng.choice(options)
    spelled = sentence[start].isalpha() and int(new) < len(NUMBER_WORDS)
    return sentence[:start] + (NUMBER_WORDS[int(new)] if spelled else new) + sentence[end:]


def name_swap(sentence: str, options: Sequence[str], common: set[str], rng: random.Random) -> str | None:
    found = names(sentence)
    targets = [t for t in found if t[2].lower() not in common]
    own = {n.lower() for _, _, n in found}
    choices = [o for o in options if o.lower() not in own]
    if not targets or not choices:
        return None
    start, end, _ = rng.choice(targets)
    return sentence[:start] + rng.choice(choices) + sentence[end:]


def build_swaps(chunks: Sequence[Chunk], seed: int = 11) -> list[Claim]:
    rng = random.Random(seed)
    pool = [(c, s) for c in chunks for s in sentences(c.text) if plain(s)]
    rng.shuffle(pool)
    common = {m.group() for _, s in pool for m in IDENT.finditer(s) if m.group().islower()}

    def proper(n: str) -> bool:
        return len(n) > 2 and n.strip("_") == n and n.lower() not in common

    foreign = sorted({(c.document_id, n) for c, s in pool for _, _, n in names(s) if proper(n)})
    quota = dict(SWAPS)
    claims: list[Claim] = []
    used: set[str] = set()
    for chunk, sentence in pool:
        if not any(quota.values()):
            break
        if chunk.document_id in used or not (quantities(sentence) or names(sentence)):
            continue
        lower = chunk.text.lower()
        values = {v for _, _, v in quantities(chunk.text)}
        near = sorted({n for _, _, n in names(chunk.text) if proper(n)})
        far = [n for d, n in foreign if d != chunk.document_id and n.lower() not in lower]
        variants = {
            "exact": sentence,
            "number-near": number_swap(sentence, values, True, rng),
            "number-far": number_swap(sentence, values, False, rng),
            "name-near": name_swap(sentence, near, common, rng),
            "name-far": name_swap(sentence, far, common, rng),
        }
        open_slots = sorted((k for k in quota if quota[k] and variants[k]), key=lambda k: -quota[k])
        if not open_slots:
            continue
        construction = open_slots[0]
        text = variants[construction]
        assert text
        quota[construction] -= 1
        used.add(chunk.document_id)
        premise = {"document_id": chunk.document_id, "start": chunk.start, "text": chunk.text}
        claims.append(Claim(f"w{len(claims):03d}", text, LABEL_OF[construction], construction, premise))
    return claims


def build(chunks: Sequence[Chunk], seed: int = 11) -> list[Claim]:
    rng = random.Random(seed)
    pool = [(c, s) for c in chunks for s in sentences(c.text)]
    rng.shuffle(pool)
    quota = dict(MIX)
    claims: list[Claim] = []
    used: set[str] = set()
    for chunk, sentence in pool:
        if not any(quota.values()):
            break
        if chunk.document_id in used:
            continue
        donor_chunk, donor = rng.choice(pool)
        if donor_chunk.document_id == chunk.document_id:
            continue
        variants = {
            "exact": sentence,
            "trimmed": trimmed(sentence),
            "partial": joined(sentence, donor),
            "negated": negated(sentence),
            "swapped": swapped(sentence, donor),
            "foreign": donor,
        }
        open_slots = sorted((k for k in quota if quota[k] and variants[k]), key=lambda k: -quota[k])
        if not open_slots:
            continue
        construction = open_slots[0]
        text = variants[construction]
        assert text
        quota[construction] -= 1
        used.add(chunk.document_id)
        premise = {"document_id": chunk.document_id, "start": chunk.start, "text": chunk.text}
        claims.append(Claim(f"c{len(claims):03d}", text, LABEL_OF[construction], construction, premise))
    return claims


def kappa(truth: Sequence[str], predicted: Sequence[str], labels: Sequence[str] = LABELS) -> float:
    index = {label: i for i, label in enumerate(labels)}
    table = np.zeros((len(labels), len(labels)))
    for t, p in zip(truth, predicted, strict=True):
        table[index[t], index[p]] += 1
    n = table.sum()
    if n == 0:
        return float("nan")
    observed = np.trace(table) / n
    expected = float((table.sum(axis=0) * table.sum(axis=1)).sum()) / n**2
    return 1.0 if expected == 1 else float((observed - expected) / (1 - expected))


def binary(labels: Sequence[str]) -> list[str]:
    return ["supported" if label == "supported" else "unsupported" for label in labels]


def kappa_interval(
    truth: Sequence[str], predicted: Sequence[str], two_class: bool = False, resamples: int = 2000, seed: int = 7
) -> Estimate:
    t, p = (binary(truth), binary(predicted)) if two_class else (list(truth), list(predicted))
    labels = ("supported", "unsupported") if two_class else LABELS
    rng = np.random.default_rng(seed)
    n = len(t)
    draws = [kappa([t[i] for i in idx], [p[i] for i in idx], labels) for idx in rng.integers(0, n, size=(resamples, n))]
    low, high = np.nanpercentile(draws, [2.5, 97.5])
    return Estimate(kappa(t, p, labels), float(low), float(high), n)


@dataclass(frozen=True)
class Row:
    verifier: str
    kappa3: Estimate
    kappa2: Estimate
    p50_ms: float
    p95_ms: float
    per_construction: dict[str, float]


def evaluate(claims: Sequence[dict[str, Any]], scores: Sequence[dict[str, Any]], two_class: bool = False) -> list[Row]:
    truth = {c["id"]: c for c in claims}
    rows = []
    for verifier in dict.fromkeys(s["verifier"] for s in scores):
        mine = [s for s in scores if s["verifier"] == verifier and s["id"] in truth]
        t = [truth[s["id"]]["label"] for s in mine]
        p = [s["verdict"] for s in mine]
        ms = np.asarray([s["ms"] for s in mine])
        correct: dict[str, list[bool]] = {}
        for s in mine:
            claim = truth[s["id"]]
            pair = [s["verdict"], claim["label"]]
            verdict, label = binary(pair) if two_class else pair
            correct.setdefault(claim["construction"], []).append(verdict == label)
        rows.append(
            Row(
                verifier,
                kappa_interval(t, p),
                kappa_interval(t, p, two_class=True),
                float(np.percentile(ms, 50)),
                float(np.percentile(ms, 95)),
                {k: float(np.mean(v)) for k, v in correct.items()},
            )
        )
    return rows


def table(rows: Sequence[Row]) -> str:
    seen = {c for r in rows for c in r.per_construction}
    constructions = [c for c in dict.fromkeys([*MIX, *SWAPS]) if c in seen]
    head = "| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | " + " | ".join(constructions) + " |"
    sep = "| --- " * (5 + len(constructions)) + "|"
    lines = [head, sep]
    for r in rows:
        accuracy = " | ".join(f"{r.per_construction.get(c, float('nan')):.2f}" for c in constructions)
        lines.append(
            f"| {r.verifier} | {r.kappa3.mean:.2f} [{r.kappa3.low:.2f}, {r.kappa3.high:.2f}] "
            f"| {r.kappa2.mean:.2f} [{r.kappa2.low:.2f}, {r.kappa2.high:.2f}] "
            f"| {r.p50_ms:.0f} | {r.p95_ms:.0f} | {accuracy} |"
        )
    return "\n".join(lines)


@dataclass(frozen=True)
class Flips:
    verifier: str
    rate: Estimate
    speedup: float


def disagreement(scores: Sequence[dict[str, Any]], reference: str) -> list[Flips]:
    by: dict[str, dict[str, dict[str, Any]]] = {}
    for s in scores:
        by.setdefault(s["verifier"], {})[s["id"]] = s
    ref = by[reference]
    guarded = reference.endswith(" unguarded")
    out = []
    for verifier, mine in by.items():
        if verifier == reference or verifier.endswith(" unguarded") != guarded:
            continue
        ids = sorted(set(mine) & set(ref))
        flips = [float((mine[i]["verdict"] == "supported") != (ref[i]["verdict"] == "supported")) for i in ids]
        ref_ms = float(np.median([ref[i]["ms"] for i in ids]))
        my_ms = float(np.median([mine[i]["ms"] for i in ids]))
        out.append(Flips(verifier, stats.bootstrap(flips), ref_ms / my_ms if my_ms else float("nan")))
    return out


def flips_table(reference: str, rows: Sequence[Flips]) -> str:
    lines = [
        f"Supported-vs-not decisions that differ from `{reference}` on the same claims; bootstrap 95%.",
        "",
        "| Verifier | Decisions flipped | Claims | Median speed-up |",
        "| --- | --- | --- | --- |",
    ]
    for r in rows:
        lines.append(
            f"| {r.verifier} | {r.rate.mean:.3f} [{r.rate.low:.3f}, {r.rate.high:.3f}] | {r.rate.n} "
            f"| {r.speedup:.2f}x |"
        )
    return "\n".join(lines)


def judge_prompt(template: str, passages: Sequence[str], claim: str) -> str:
    numbered = "\n\n".join(f"[S{i}] {p}" for i, p in enumerate(passages, 1))
    return template.replace("{{PASSAGES}}", numbered).replace("{{CLAIM}}", claim)


def judge(chat: Callable[[str], str], template: str, item: dict[str, Any]) -> dict[str, Any]:
    passages = [item["premise"]["text"]]
    try:
        reply = parse_json(chat(judge_prompt(template, passages, item["claim"])))
    except ValueError:
        reply = {}
    label = str(reply.get("label", "")).strip().lower()
    evidence = " ".join(str(reply.get("evidence", "")).split())
    return {
        "id": item["id"],
        "label": label if label in LABELS else "unsupported",
        "valid": label in LABELS,
        "evidence": evidence,
        "evidence_found": not evidence or any(evidence in " ".join(p.split()) for p in passages),
        "reason": str(reply.get("reason", "")),
    }
