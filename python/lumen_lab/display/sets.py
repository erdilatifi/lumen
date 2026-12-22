import hashlib
import json
import random
import re
from collections import Counter
from collections.abc import Callable, Iterable, Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import httpx

SEED = 20261222
MAX_CLAIMS = 3000
MIN_CLAIMS = 400
MIN_PER_CLASS = 50
MIN_GROUPS = 50
BRACKETS = re.compile(r"\[([^\[\]]*)\]")
SEPARATOR = r"\s*(?:[,;]\s*and\b|[,;]|\band\b)\s*"
ITEM = r"[0-9]+(?:\s*[-\u2010-\u2015]\s*[0-9]+)?"
CITATION = re.compile(rf"\s*{ITEM}(?:{SEPARATOR}{ITEM})*\s*", re.ASCII)
NUMBERS = re.compile(r"([0-9]+)(?:\s*[-\u2010-\u2015]\s*([0-9]+))?")


@dataclass(frozen=True)
class Claim:
    text: str
    evidence: str
    label: int
    group: str


@dataclass(frozen=True)
class Drop:
    reason: str


Row = Claim | Drop


@dataclass(frozen=True)
class Source:
    repo: str
    revision: str
    files: tuple[str, ...]
    read: Callable[[Iterable[Path]], Iterator[Row]]


def blank(text: Any) -> bool:
    return not isinstance(text, str) or not text.strip()


def lines(path: Path) -> Iterator[dict[str, Any]]:
    with path.open(encoding="utf-8", newline="\n") as file:
        for line in file:
            if line.strip():
                yield json.loads(line)


def claim_or_drop(text: Any, evidence: Any, label: int, group: str) -> Row:
    if blank(text):
        return Drop("empty claim")
    if blank(evidence):
        return Drop("empty evidence")
    return Claim(text.strip(), evidence, label, group)


def cited_ranges(text: str) -> tuple[list[tuple[int, int]], bool]:
    ranges: list[tuple[int, int]] = []
    unclear = False
    for inside in BRACKETS.findall(text):
        if CITATION.fullmatch(inside):
            found = [(int(low), int(high or low)) for low, high in NUMBERS.findall(inside)]
            if all(low <= high for low, high in found):
                ranges += found
                continue
        unclear = unclear or any(c.isdigit() for c in inside)
    return ranges, unclear


def without_marks(text: str) -> str:
    return " ".join(re.sub(r"\s*\[([^\[\]]*)\]", lambda m: "" if CITATION.fullmatch(m[1]) else m[0], text).split())


def hagrid_sentence(
    sentence: Mapping[str, Any], before: Mapping[str, Any] | None, quotes: Mapping[int, list[str]]
) -> Row:
    label = sentence.get("attributable")
    if label is None:
        return Drop("no label")
    if label not in (0, 1):
        return Drop("another label")
    text = sentence.get("text") or ""
    ranges, unclear = cited_ranges(text)
    if unclear:
        return Drop("unclear brackets")
    single = {number for number, texts in quotes.items() if len(texts) == 1}
    if any(sum(low <= n <= high for n in single) != high - low + 1 for low, high in ranges):
        return Drop("cites a number that is not one quote")
    cited = {n for n in single if any(low <= n <= high for low, high in ranges)}
    if not cited:
        return Drop("cites no quote")
    if len(cited) > 1:
        return Drop("cites several quotes")
    if before is not None:
        earlier, _ = cited_ranges(before.get("text") or "")
        if not any(low <= n <= high for n in quotes for low, high in earlier):
            return Drop("follows a sentence without a citation")
    return claim_or_drop(without_marks(text), quotes[cited.pop()][0], int(label), "")


def hagrid(paths: Iterable[Path]) -> Iterator[Row]:
    for path in paths:
        for question in lines(path):
            quotes: dict[int, list[str]] = {}
            for quote in question.get("quotes") or []:
                quotes.setdefault(int(quote["idx"]), []).append(quote["text"])
            for answer in question.get("answers") or []:
                before = None
                for sentence in sorted(answer.get("sentences") or [], key=lambda s: s["index"]):
                    row = hagrid_sentence(sentence, before, quotes)
                    before = sentence
                    yield Claim(row.text, row.evidence, row.label, question["query"]) if isinstance(row, Claim) else row


def faithdial(paths: Iterable[Path]) -> Iterator[Row]:
    for path in paths:
        for dialogue in json.loads(path.read_text(encoding="utf-8")):
            for turn in dialogue["utterances"]:
                begin = turn.get("BEGIN")
                text = turn.get("response") if blank(turn.get("original_response")) else turn["original_response"]
                if not begin:
                    yield Drop("no label")
                elif begin == ["Entailment"]:
                    yield claim_or_drop(text, turn.get("knowledge"), 1, str(dialogue["dialog_idx"]))
                elif isinstance(begin, list) and "Hallucination" in begin:
                    yield claim_or_drop(text, turn.get("knowledge"), 0, str(dialogue["dialog_idx"]))
                else:
                    yield Drop("another label")


VITAMINC_LABELS = {"SUPPORTS": 1, "REFUTES": 0, "NOT ENOUGH INFO": 0}


def vitaminc(paths: Iterable[Path]) -> Iterator[Row]:
    for path in paths:
        for row in lines(path):
            label = row.get("label")
            if label is None or label == "":
                yield Drop("no label")
            elif label not in VITAMINC_LABELS:
                yield Drop("another label")
            elif blank(row.get("page")):
                yield Drop("empty page")
            else:
                yield claim_or_drop(row.get("claim"), row.get("evidence"), VITAMINC_LABELS[label], row["page"])


SOURCES = {
    "hagrid": Source(
        "miracl/hagrid",
        "b2a085913606be3c4f2f1a8bff1810e38bade8fa",
        ("hagrid-v1.0-en/train.jsonl", "hagrid-v1.0-en/dev.jsonl"),
        hagrid,
    ),
    "faithdial": Source(
        "McGill-NLP/FaithDial", "7a414e80725eac766f2602676dc8b39f80b061e4", ("data/valid.json",), faithdial
    ),
    "vitaminc": Source("tals/vitaminc", "be6febb761b0b2807687e61e0b5282e459df2fa0", ("dev.jsonl",), vitaminc),
}


def cut(claims: list[Claim]) -> list[Claim]:
    groups: dict[str, list[Claim]] = {}
    for claim in claims:
        groups.setdefault(claim.group, []).append(claim)
    names = sorted(groups)
    random.Random(SEED).shuffle(names)
    kept: list[Claim] = []
    for name in names:
        if len(kept) + len(groups[name]) > MAX_CLAIMS:
            break
        kept += groups[name]
    return kept


def shortfall(labels: list[int], groups: list[str]) -> list[str]:
    supported = sum(labels)
    checks = (
        ("claims", len(labels), MIN_CLAIMS),
        ("supported claims", supported, MIN_PER_CLASS),
        ("claims that are not supported", len(labels) - supported, MIN_PER_CLASS),
        ("groups", len(set(groups)), MIN_GROUPS),
    )
    return [f"{count} {what}, needs {least}" for what, count, least in checks if count < least]


def digest(*parts: str) -> str:
    return hashlib.sha256("\0".join(parts).encode()).hexdigest()


def select(rows: Iterable[Row]) -> tuple[list[Claim], dict[str, Any]]:
    claims: list[Claim] = []
    dropped: Counter[str] = Counter()
    for row in rows:
        if isinstance(row, Drop):
            dropped[row.reason] += 1
        else:
            claims.append(row)
    kept = cut(claims)
    counts = {
        "read": len(claims) + sum(dropped.values()),
        "dropped": dict(sorted(dropped.items())),
        "kept": len(claims),
        "after_cut": len(kept),
        "supported": sum(c.label for c in kept),
        "groups": len({c.group for c in kept}),
        "shortfall": shortfall([c.label for c in kept], [c.group for c in kept]),
    }
    return kept, counts


def fetch(name: str, root: Path, files: Iterable[str] | None = None) -> list[Path]:
    source = SOURCES[name]
    paths = []
    for file in files or source.files:
        path = root / name / file
        path.parent.mkdir(parents=True, exist_ok=True)
        url = f"https://huggingface.co/datasets/{source.repo}/resolve/{source.revision}/{file}"
        with httpx.stream("GET", url, follow_redirects=True, timeout=120) as response:
            response.raise_for_status()
            with path.open("wb") as out:
                for block in response.iter_bytes():
                    out.write(block)
        paths.append(path)
    return paths


def prepare(name: str, paths: list[Path], out: Path) -> dict[str, Any]:
    source = SOURCES[name]
    if [p.name for p in paths] != [Path(f).name for f in source.files]:
        raise ValueError(f"{name} is read from {', '.join(source.files)} only")
    claims, counts = select(source.read(paths))
    counts |= {
        "set": name,
        "repo": source.repo,
        "revision": source.revision,
        "files": {f: hashlib.sha256(p.read_bytes()).hexdigest() for f, p in zip(source.files, paths, strict=True)},
    }
    out.mkdir(parents=True, exist_ok=True)
    with (out / f"{name}.input.jsonl").open("w", encoding="utf-8", newline="\n") as file:
        for claim in claims:
            row = {
                "claim_sha256": digest(claim.text, claim.evidence),
                "group_sha256": digest(name, claim.group),
                "label": claim.label,
                "claim": claim.text,
                "evidence": claim.evidence,
            }
            file.write(json.dumps(row, ensure_ascii=False) + "\n")
    (out / f"{name}.counts.json").write_text(json.dumps(counts, indent=2) + "\n", encoding="utf-8")
    return counts
