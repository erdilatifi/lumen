import argparse
import hashlib
import json
import os
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any

REPO = "lytang/MiniCheck-Flan-T5-Large"
REVISION = "96eafd01cee2d16cf81aaa2fb226b14f422a37b3"
WEIGHTS = "pytorch_model.bin"
SHA256 = "41291881e13c6235ed47149cec903bee9493e45d9d7325587a9fa2e266c526c0"
CODE_COMMIT = "b58b9fa69acbd1015ec970fa65dd752413a053d2"
FILES = (WEIGHTS, "*.json", "spiece.model")
BATCH = 16
TRIES = 3

Score = Callable[[list[str], list[str]], Sequence[float]]


def _snapshot(cache: Path) -> Path:
    return cache / f"models--{REPO.replace('/', '--')}" / "snapshots" / REVISION


def verify(cache: Path) -> Path:
    snapshot = _snapshot(cache)
    if list(snapshot.glob("*.safetensors")):
        raise ValueError("the snapshot holds weights other than the pinned file")
    digest = hashlib.sha256()
    with (snapshot / WEIGHTS).open("rb") as source:
        while block := source.read(1 << 20):
            digest.update(block)
    if digest.hexdigest() != SHA256:
        raise ValueError(f"{WEIGHTS}: sha256 {digest.hexdigest()} is not the pinned {SHA256}")
    ref = snapshot.parent.parent / "refs" / "main"
    ref.parent.mkdir(exist_ok=True)
    ref.write_text(REVISION, encoding="utf-8")
    return snapshot


def fetch(cache: Path) -> None:
    from huggingface_hub import snapshot_download

    snapshot_download(REPO, revision=REVISION, cache_dir=str(cache), allow_patterns=list(FILES))
    verify(cache)


def load(cache: Path) -> Score:
    if os.environ.get("HF_HUB_OFFLINE") != "1":
        raise RuntimeError("set HF_HUB_OFFLINE=1, so that only the verified files can be loaded")
    verify(cache)
    from minicheck.minicheck import MiniCheck

    scorer = MiniCheck(model_name="flan-t5-large", cache_dir=str(cache))

    def score(docs: list[str], claims: list[str]) -> Sequence[float]:
        return [float(p) for p in scorer.score(docs=docs, claims=claims)[1]]

    return score


def score_rows(rows: Sequence[dict[str, Any]], score: Score) -> tuple[list[dict[str, Any]], list[dict[str, str]]]:
    scores: dict[str, float] = {}
    failures: list[dict[str, str]] = []
    if len({r["id"] for r in rows}) != len(rows):
        raise ValueError("two rows share an id")
    cited = [r for r in rows if r["passages"]]
    scores |= {r["id"]: 0.0 for r in rows if not r["passages"]}

    def run(batch: Sequence[dict[str, Any]]) -> None:
        docs = ["\n\n".join(text for _, text in r["passages"]) for r in batch]
        found = score(docs, [r["sentence"] for r in batch])
        scores.update({r["id"]: p for r, p in zip(batch, found, strict=True)})

    for start in range(0, len(cited), BATCH):
        batch = cited[start : start + BATCH]
        try:
            run(batch)
        except Exception:
            for row in batch:
                for attempt in range(TRIES):
                    try:
                        run([row])
                        break
                    except Exception as error:
                        if attempt == TRIES - 1:
                            failure = {"question": str(row.get("question", row["id"])), "step": "judge"}
                            failures.append(failure | {"reason": type(error).__name__})
    return [{"id": r["id"], "score": scores[r["id"]]} for r in rows if r["id"] in scores], failures


def inputs(shards: Sequence[Path]) -> list[dict[str, Any]]:
    from lumen_lab.repair import units
    from lumen_lab.repair.controlled import plain

    summary, _, found = units.load(shards)
    if summary["void"]:
        raise SystemExit("the run is void")
    return [
        {
            "id": unit.id,
            "question": unit.question,
            "passages": [list(p) for p in unit.passages],
            "sentence": plain(unit.text),
        }
        for unit in found.values()
    ]


def _write(path: Path, rows: Sequence[dict[str, Any]]) -> str:
    text = "".join(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n" for row in rows)
    path.write_text(text, encoding="utf-8", newline="\n")
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="the Stage 4 judge, MiniCheck-Flan-T5-Large at pinned weights")
    steps = parser.add_subparsers(dest="step", required=True)
    fetching = steps.add_parser("fetch", help="download the pinned files and check the weights")
    fetching.add_argument("--cache", required=True, type=Path)
    building = steps.add_parser("inputs", help="write what the judge has to score from the run's shards")
    building.add_argument("--shards", required=True, nargs="+", type=Path)
    building.add_argument("--out", required=True, type=Path)
    scoring = steps.add_parser("score", help="score input rows and print only the hash of the scores")
    scoring.add_argument("--cache", required=True, type=Path)
    scoring.add_argument("--inputs", required=True, type=Path)
    scoring.add_argument("--out", required=True, type=Path)
    scoring.add_argument("--failures", required=True, type=Path)
    args = parser.parse_args(argv)
    if args.step == "fetch":
        fetch(args.cache)
    elif args.step == "inputs":
        from lumen_lab.repair.store import outside_repository

        _write(outside_repository(args.out), inputs(args.shards))
    else:
        rows = [json.loads(line) for line in args.inputs.read_text(encoding="utf-8").splitlines() if line.strip()]
        scores, failures = score_rows(rows, load(args.cache))
        _write(args.failures, failures)
        print(json.dumps({"scored": len(scores), "failed": len(failures), "sha256": _write(args.out, scores)}))


if __name__ == "__main__":
    main()
