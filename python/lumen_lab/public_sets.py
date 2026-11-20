import hashlib
import json
import random
import re
import tarfile
import zipfile
from collections.abc import Callable, Mapping, Sequence
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

import httpx

from lumen_lab.paths import CORPORA_DIR

DOWNLOADS = CORPORA_DIR / ".downloads"
MAX_DOC_BYTES = 1024 * 1024
SEED = 7


@dataclass(frozen=True)
class Source:
    url: str
    file: str
    sha256: str
    license: str
    citation: str


SOURCES = {
    "squad": Source(
        "https://rajpurkar.github.io/SQuAD-explorer/dataset/dev-v1.1.json",
        "dev-v1.1.json",
        "95aa6a52d5d6a735563366753ca50492a658031da74f301ac5238b03966972c9",
        "CC BY-SA 4.0",
        "Rajpurkar, Zhang, Lopyrev and Liang. SQuAD: 100,000+ Questions for Machine Comprehension of Text. EMNLP 2016.",
    ),
    "qasper": Source(
        "https://qasper-dataset.s3.us-west-2.amazonaws.com/qasper-train-dev-v0.3.tgz",
        "qasper-train-dev-v0.3.tgz",
        "a28fdf966db827bcee3d873107d6b6669864fb7ca8fbf73a192f5e39191bdb5a",
        "CC BY 4.0",
        "Dasigi, Lo, Beltagy, Cohan, Smith and Gardner. A Dataset of Information-Seeking Questions and Answers "
        "Anchored in Research Papers. NAACL 2021.",
    ),
    "cuad": Source(
        "https://github.com/TheAtticusProject/cuad/raw/main/data.zip",
        "cuad-data.zip",
        "f8161d18bea4e9c05e78fa6dda61c19c846fb8087ea969c172753bc2f45b999a",
        "CC BY 4.0",
        "Hendrycks, Burns, Chen and Ball. CUAD: An Expert-Annotated NLP Dataset for Legal Contract Review. "
        "NeurIPS Datasets and Benchmarks 2021.",
    ),
}


@dataclass(frozen=True)
class Gold:
    start: int
    end: int
    text: str


@dataclass(frozen=True)
class Pending:
    id: str
    question: str
    uri: str
    gold: list[Gold]


@dataclass
class Built:
    docs: dict[str, str]
    cases: list[Pending]


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fetch(source: Source, root: Path = DOWNLOADS) -> Path:
    path = root / source.file
    if not path.exists():
        root.mkdir(parents=True, exist_ok=True)
        with httpx.stream("GET", source.url, follow_redirects=True, timeout=120) as response:
            response.raise_for_status()
            with path.open("wb") as out:
                for block in response.iter_bytes():
                    out.write(block)
    found = sha256(path)
    if found != source.sha256:
        path.unlink()
        raise ValueError(f"{source.file}: sha256 {found} does not match the pinned {source.sha256}")
    return path


def slug(text: str) -> str:
    return re.sub(r"[^A-Za-z0-9]+", "-", text).strip("-")[:80]


def fits(text: str) -> bool:
    return len(text.encode("utf-8")) <= MAX_DOC_BYTES


def squad(raw: Mapping[str, Any], size: int, rng: random.Random) -> Built:
    docs: dict[str, str] = {}
    pool: list[Pending] = []
    for i, article in enumerate(raw["data"]):
        uri = f"{i:02d}-{slug(article['title'])}.txt"
        parts: list[str] = []
        offset = 0
        for paragraph in article["paragraphs"]:
            context = paragraph["context"]
            for qa in paragraph["qas"]:
                answer = qa["answers"][0]
                start = offset + answer["answer_start"]
                gold = Gold(start, start + len(answer["text"]), answer["text"])
                pool.append(Pending(qa["id"], qa["question"], uri, [gold]))
            parts.append(context)
            offset += len(context) + 2
        docs[uri] = "\n\n".join(parts)
    return Built(docs, sorted(rng.sample(pool, size), key=lambda p: p.id))


def qasper_text(paper: Mapping[str, Any]) -> str:
    parts = [paper["title"], paper["abstract"]]
    for section in paper["full_text"]:
        if section["section_name"]:
            parts.append(section["section_name"])
        parts += [p for p in section["paragraphs"] if p.strip()]
    return "\n\n".join(parts)


def qasper_cases(pid: str, uri: str, text: str, paper: Mapping[str, Any]) -> list[Pending]:
    out = []
    for qa in paper["qas"]:
        answer = qa["answers"][0]["answer"]
        evidence = [e for e in answer["evidence"] if e.strip() and not e.startswith("FLOAT SELECTED")]
        if answer["unanswerable"] or not evidence:
            continue
        starts = [text.find(e) for e in evidence]
        if min(starts) < 0:
            continue
        gold = [Gold(s, s + len(e), e) for s, e in zip(starts, evidence, strict=True)]
        out.append(Pending(qa["question_id"], qa["question"], uri, gold))
    return out


def qasper(raw: Mapping[str, Any], size: int, rng: random.Random) -> Built:
    docs: dict[str, str] = {}
    cases: list[Pending] = []
    ids = sorted(raw)
    rng.shuffle(ids)
    for pid in ids:
        if len(cases) >= size:
            break
        text = qasper_text(raw[pid])
        found = qasper_cases(pid, f"{pid}.txt", text, raw[pid])
        if found and fits(text):
            docs[f"{pid}.txt"] = text
            cases += found
    return Built(docs, cases)


def cuad_question(question: str, title: str) -> str:
    return question.replace("of this contract", f'of the contract "{title}"', 1)


def cuad(raw: Mapping[str, Any], size: int, rng: random.Random) -> Built:
    docs: dict[str, str] = {}
    cases: list[Pending] = []
    contracts = sorted(raw["data"], key=lambda a: a["title"])
    rng.shuffle(contracts)
    for contract in contracts:
        if len(cases) >= size:
            break
        paragraph = contract["paragraphs"][0]
        text = paragraph["context"]
        if not fits(text):
            continue
        uri = f"{slug(contract['title'])}.txt"
        for qa in paragraph["qas"]:
            answers = {(a["answer_start"], a["text"]) for a in qa["answers"]}
            if qa["is_impossible"] or not answers:
                continue
            gold = [Gold(s, s + len(t), t) for s, t in sorted(answers)]
            cases.append(Pending(qa["id"], cuad_question(qa["question"], contract["title"]), uri, gold))
        docs[uri] = text
    return Built(docs, cases)


def load_raw(name: str, path: Path) -> Any:
    if name == "squad":
        return json.loads(path.read_text(encoding="utf-8"))
    if name == "qasper":
        with tarfile.open(path) as archive:
            member = archive.extractfile("qasper-dev-v0.3.json")
            assert member is not None
            return json.loads(member.read())
    with zipfile.ZipFile(path) as archive:
        return json.loads(archive.read("test.json"))


BUILDERS: dict[str, tuple[str, Callable[[Any, int, random.Random], Built]]] = {
    "squad": ("squad-dev", squad),
    "qasper": ("qasper-dev", qasper),
    "cuad": ("cuad-test", cuad),
}


def build(name: str, size: int, root: Path = CORPORA_DIR) -> tuple[str, Built]:
    corpus, builder = BUILDERS[name]
    built = builder(load_raw(name, fetch(SOURCES[name])), size, random.Random(SEED))
    for case in built.cases:
        for g in case.gold:
            assert built.docs[case.uri][g.start : g.end] == g.text, case.id
    folder = root / corpus
    folder.mkdir(parents=True, exist_ok=True)
    for old in folder.glob("*.txt"):
        old.unlink()
    for uri, text in built.docs.items():
        (folder / uri).write_text(text, encoding="utf-8", newline="")
    cases = [asdict(c) for c in built.cases]
    (root / f"{corpus}.cases.json").write_text(json.dumps(cases, indent=1), encoding="utf-8")
    return corpus, built


def locate(text: str, gold: Mapping[str, Any]) -> int | None:
    hits = [m.start() for m in re.finditer(re.escape(gold["text"]), text)]
    return min(hits, key=lambda h: abs(h - gold["start"])) if hits else None


def resolve(
    corpus: str, cases: Sequence[Mapping[str, Any]], documents: Mapping[str, tuple[str, str, int]]
) -> tuple[list[dict[str, Any]], list[str]]:
    payload: list[dict[str, Any]] = []
    dropped: list[str] = []
    for case in cases:
        doc = documents.get(f"{corpus}/{case['uri']}")
        starts = [locate(doc[1], g) for g in case["gold"]] if doc else [None]
        if doc is None or None in starts:
            dropped.append(case["id"])
            continue
        spans = [
            {"document_id": doc[0], "start": s, "end": s + len(g["text"]), "revision": doc[2]}
            for s, g in zip(starts, case["gold"], strict=True)
            if s is not None
        ]
        payload.append(
            {
                "question": case["question"],
                "gold_spans": spans,
                "kind": "factual",
                "source": corpus,
                "split": "dev",
                "answer": None,
                "review": "pending",
            }
        )
    return payload, dropped
