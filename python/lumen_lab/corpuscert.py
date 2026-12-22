import argparse
import hashlib
import importlib
import json
import random
import shutil
import subprocess
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab.display import sets

PREREG = "docs/prereg/2026-12-22-corpus-certificate.md"
SEED = 20261222
PILOT = 500
CALIBRATION = 1500
MIN_TEST = 1000
CONTRADICTED_PERCENT = 8
BUDGET = 50
EMBEDDER = "granite-embedding-small-english-r2"
CHECKER = "nli-deberta-v3-xsmall"
ATTEMPTS = 2

Flags = Callable[[str, str], bool]


@dataclass(frozen=True)
class Claim:
    text: str
    passage: int
    contradicted: bool
    split: str


@dataclass(frozen=True)
class Corpus:
    passages: list[str]
    claims: list[Claim]
    counts: dict[str, Any]


def usable(row: Mapping[str, Any]) -> bool:
    return row.get("label") in ("SUPPORTS", "REFUTES") and not any(
        sets.blank(row.get(key)) for key in ("page", "claim", "evidence")
    )


def build(
    rows: Iterable[Mapping[str, Any]],
    pilot: int = PILOT,
    calibration: int = CALIBRATION,
    seed: int = SEED,
    percent: int = CONTRADICTED_PERCENT,
) -> Corpus:
    pages: dict[str, dict[str, list[Mapping[str, Any]]]] = {}
    for row in rows:
        if usable(row):
            pages.setdefault(row["page"], {"SUPPORTS": [], "REFUTES": []})[row["label"]].append(row)
    eligible = sorted(page for page, found in pages.items() if all(found.values()))
    rng = random.Random(seed)
    drawn = list(eligible)
    rng.shuffle(drawn)
    index = {page: i for i, page in enumerate(eligible)}
    passages = [""] * len(eligible)
    contradicted: list[tuple[str, int]] = []
    supported: list[tuple[str, int]] = []
    for position, page in enumerate(drawn):
        refuted = position < len(drawn) // 2
        row = rng.choice(pages[page]["REFUTES" if refuted else "SUPPORTS"])
        passages[index[page]] = row["evidence"]
        (contradicted if refuted else supported).append((row["claim"].strip(), index[page]))
    share = 100 - percent
    wanted = (len(supported) * percent + share // 2) // share
    rng.shuffle(contradicted)
    kept = [(text, at, True) for text, at in contradicted[:wanted]] + [(text, at, False) for text, at in supported]
    rng.shuffle(kept)
    claims = [
        Claim(text, at, wrong, "pilot" if i < pilot else "calibration" if i < pilot + calibration else "test")
        for i, (text, at, wrong) in enumerate(kept)
    ]
    counts = {
        "pages_with_a_claim": len(pages),
        "pages_with_both_labels": len(eligible),
        "passages": len(passages),
        "claims": len(claims),
        "contradicted": sum(c.contradicted for c in claims),
        "pilot": sum(c.split == "pilot" for c in claims),
        "calibration": sum(c.split == "calibration" for c in claims),
        "test": sum(c.split == "test" for c in claims),
    }
    return Corpus(passages, claims, counts)


def fills(corpus: Corpus) -> bool:
    counts = corpus.counts
    sizes = (int(counts["pilot"]), int(counts["calibration"]), int(counts["test"]))
    return sizes[:2] == (PILOT, CALIBRATION) and sizes[2] >= MIN_TEST


def reading_order(scores: np.ndarray, budget: int = BUDGET) -> list[int]:
    return [int(i) for i in np.argsort(-scores, kind="stable")[:budget]]


def first_flag(claim: str, passages: Sequence[str], order: Sequence[int], flags: Flags) -> int | None:
    return next((read for read, at in enumerate(order) if flags(claim, passages[at])), None)


def vectors(path: Path) -> np.ndarray:
    data = path.read_bytes()
    rows, dim = np.frombuffer(data, dtype="<u4", count=2)
    found = np.frombuffer(data, dtype="<f4", offset=8).reshape(int(rows), int(dim))
    return np.asarray(found / np.linalg.norm(found, axis=1, keepdims=True))


def embed(lumen: str, texts: Sequence[str], out: Path, query: bool) -> np.ndarray:
    source = out.with_suffix(".jsonl")
    with source.open("w", encoding="utf-8", newline="\n") as file:
        for text in texts:
            file.write(json.dumps(text) + "\n")
    command = [lumen, "lab", "embed", str(source), "--model", EMBEDDER, "--out", str(out)]
    subprocess.run(command + (["--query"] if query else []), check=True)
    found = vectors(out)
    if len(found) != len(texts):
        raise ValueError(f"{len(texts)} texts gave {len(found)} vectors")
    return found


def checker() -> Flags:
    lumen_verify = importlib.import_module("lumen_verify")

    def flags(claim: str, passage: str) -> bool:
        for attempt in range(1, ATTEMPTS + 1):
            try:
                report = lumen_verify.check(claim, [passage], offline=True)
                break
            except (lumen_verify.SidecarFailed, lumen_verify.SidecarTimeout):
                if attempt == ATTEMPTS:
                    raise
        backend = report["verifier"]["backend"]
        if backend != CHECKER:
            raise SystemExit(f"the preregistration scores the default checker, not {backend}")
        return str(report["status"]) == "contradicted"

    return flags


def score(corpus: Corpus, lumen: str, flags: Flags, out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    passages = embed(lumen, corpus.passages, out / "passages.bin", query=False)
    claims = embed(lumen, [c.text for c in corpus.claims], out / "claims.bin", query=True)
    with (
        (out / "scores.f32").open("xb") as matrix,
        (out / "claims.scored.jsonl").open("x", encoding="utf-8", newline="\n") as file,
    ):
        for number, (claim, vector) in enumerate(zip(corpus.claims, claims, strict=True), start=1):
            scores = (passages @ vector).astype("<f4")
            order = reading_order(scores)
            row = {
                "claim_sha256": hashlib.sha256(claim.text.encode()).hexdigest(),
                "split": claim.split,
                "contradicted": claim.contradicted,
                "passage": claim.passage,
                "order": order,
                "flag_at": first_flag(claim.text, corpus.passages, order, flags),
            }
            matrix.write(scores.tobytes())
            file.write(json.dumps(row) + "\n")
            if number % 250 == 0:
                print(f"{number} of {len(corpus.claims)} claims read", flush=True)


def fetch(files: Path) -> tuple[list[dict[str, Any]], dict[str, str]]:
    paths = sets.fetch("vitaminc", files)
    if [p.name for p in paths] != ["dev.jsonl"]:
        raise ValueError("the preregistration reads dev.jsonl only")
    return list(sets.lines(paths[0])), {"dev.jsonl": hashlib.sha256(paths[0].read_bytes()).hexdigest()}


def smoke_rows(pages: int = 120) -> list[dict[str, str]]:
    rows = []
    for i in range(pages):
        page, year = f"Town {i}", 1500 + i
        evidence = f"The town of Number {i} was founded in the year {year}."
        for label, said in (("SUPPORTS", year), ("REFUTES", year + 200)):
            claim = f"The town of Number {i} was founded in the year {said}."
            rows.append({"page": page, "label": label, "claim": claim, "evidence": evidence})
    return rows


def lumen_binary(given: str) -> str:
    found = shutil.which(given)
    if found is None:
        raise SystemExit(f"{given} is not an executable file")
    return found


def cmd_count(args: argparse.Namespace) -> None:
    rows, files = fetch(Path(args.files))
    corpus = build(rows)
    print(json.dumps(corpus.counts | {"files": files, "fills_the_preregistered_numbers": fills(corpus)}, indent=2))


def cmd_smoke(args: argparse.Namespace) -> None:
    corpus = build(smoke_rows(), pilot=60, calibration=30, percent=50)
    score(corpus, lumen_binary(args.lumen), checker(), Path(args.out))
    print(json.dumps(corpus.counts))


def cmd_score(args: argparse.Namespace) -> None:
    rows, files = fetch(Path(args.files))
    corpus = build(rows)
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    run = corpus.counts | {
        "files": files,
        "repo": sets.SOURCES["vitaminc"].repo,
        "revision": sets.SOURCES["vitaminc"].revision,
        "commit": args.commit,
        "embedder": EMBEDDER,
        "checker": CHECKER,
        "budget": BUDGET,
    }
    (out / "run.json").write_text(json.dumps(run, indent=2) + "\n", encoding="utf-8")
    if not fills(corpus):
        raise SystemExit(f"the data cannot fill the preregistered numbers, so the run does not count: {corpus.counts}")
    score(corpus, lumen_binary(args.lumen), checker(), out)


def register(sub: Any) -> None:
    parser = sub.add_parser("corpus-cert", help=f"the corpus certificate measurement ({PREREG})")
    inner = parser.add_subparsers(required=True)
    p = inner.add_parser("count", help="build the corpus from VitaminC dev and print its sizes; scores nothing")
    p.add_argument("--files", required=True)
    p.set_defaults(func=cmd_count)
    p = inner.add_parser("smoke", help="run the models on a made-up corpus; reads no data set")
    p.add_argument("--lumen", required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_smoke)
    p = inner.add_parser("score", help="the scored run; run by corpus-cert.yml only")
    p.add_argument("--lumen", required=True)
    p.add_argument("--commit", required=True)
    p.add_argument("--files", required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_score)
