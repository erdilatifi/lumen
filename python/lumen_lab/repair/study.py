import argparse
import hashlib
import json
import os
import subprocess
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import httpx
import numpy as np

from lumen_lab import corpora
from lumen_lab.paths import CORPORA_DIR, CORPORA_FILE, ROOT
from lumen_lab.repair import live, units
from lumen_lab.repair.arms import Question, run_shard
from lumen_lab.repair.report import Meta
from lumen_lab.repair.stats import resample

REPAIR_CORPORA = ROOT / "benchmarks" / "repair" / "corpora.yaml"
COLLECTIONS = {
    "rust": ("rust-book", "rust-reference"),
    "rmcp": ("rmcp",),
    "cargo": ("cargo",),
    "uv": ("uv",),
    "kubernetes": ("kubernetes",),
}
GGUF = {
    "generator": (
        "Qwen/Qwen3-4B-GGUF",
        "bc640142c66e1fdd12af0bd68f40445458f3869b",
        "Qwen3-4B-Q4_K_M.gguf",
        "7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5",
    ),
    "writer": (
        "ibm-granite/granite-4.0-micro-GGUF",
        "55cded3dcb8ab9f0fdd5373f4e960ffb7fda1c61",
        "granite-4.0-micro-Q4_K_M.gguf",
        "97c417dcc0534b0737c74016fb2af083cb17c3b51eaac621192d23961b7024eb",
    ),
}
STOP_BELOW = 0.05


def fetch_corpora() -> None:
    wanted = {name for names in COLLECTIONS.values() for name in names}
    listed = [*corpora.load_corpora(CORPORA_FILE), *corpora.load_corpora(REPAIR_CORPORA)]
    for corpus in listed:
        if corpus.name in wanted:
            corpora.fetch(corpus)


def gguf(which: str, cache: Path) -> Path:
    repo, revision, name, sha256 = GGUF[which]
    path = cache / name
    digest = hashlib.sha256()
    if path.is_file():
        with path.open("rb") as source:
            while block := source.read(1 << 20):
                digest.update(block)
    else:
        cache.mkdir(parents=True, exist_ok=True)
        url = f"https://huggingface.co/{repo}/resolve/{revision}/{name}"
        with httpx.stream("GET", url, follow_redirects=True, timeout=600) as response, path.open("wb") as out:
            response.raise_for_status()
            for block in response.iter_bytes(1 << 20):
                out.write(block)
                digest.update(block)
    if digest.hexdigest() != sha256:
        path.unlink()
        raise ValueError(f"{name}: sha256 {digest.hexdigest()} is not the pinned {sha256}")
    return path


def index_collections(binary: Path, data: Path, models: Path, root: Path = CORPORA_DIR) -> None:
    env = os.environ | {"LUMEN_MODELS_DIR": str(models.resolve())}
    for collection, names in COLLECTIONS.items():
        for name in names:
            command = [str(binary.resolve()), "--data-dir", str(data.resolve())]
            command += ["ingest", str(root / name), "--collection", collection]
            done = subprocess.run(command, env=env, cwd=ROOT, capture_output=True, check=False)
            if done.returncode:
                raise RuntimeError(f"ingest of {name} failed with exit code {done.returncode}")


def complete(shards: Sequence[Path], meta: dict[str, Meta]) -> tuple[dict[str, Any], dict[str, list[dict[str, Any]]]]:
    summary, arms, _ = units.load(shards)
    if summary["questions"] != len(meta):
        raise ValueError(f"the shards hold {summary['questions']} of {len(meta)} questions")
    return summary, arms


def read_questions(paths: Sequence[Path]) -> list[Question]:
    rows = [row for path in paths for row in units.read_lines(path)]
    if len({r["id"] for r in rows}) != len(rows):
        raise ValueError("a question id appears twice")
    return [Question(r["id"], r["collection"], r["question"]) for r in rows]


def shard(questions: Sequence[Question], index: int, of: int) -> list[Question]:
    if not 0 <= index < of:
        raise ValueError(f"shard {index} of {of} does not exist")
    return list(questions[index::of])


def headroom(shards: Sequence[Path], meta: dict[str, Meta], commit: str) -> dict[str, Any]:
    summary, arms = complete(shards, meta)
    failed = summary["failed_tries"]
    out: dict[str, Any] = {
        "commit": commit,
        "run": summary,
        "void": summary["void"],
        "verdicts_differ": sum(n for name, n in failed.items() if name.endswith(":verdicts_differ")),
        "draft_cut": sum(n for name, n in failed.items() if name.endswith(":draft_cut")),
        "stop": False,
    }
    if summary["void"]:
        return out
    records = sorted(arms[units.DROP], key=lambda r: str(r["question"]))
    totals = np.array(
        [
            [
                r["draft_sentences"],
                0 if r["abstained"] else sum(not s["released"] for s in r["sentences"]),
            ]
            for r in records
        ],
        dtype=float,
    )
    drafted, dropped = totals.sum(axis=0)
    draws = resample(totals, [meta[r["question"]].collection for r in records])
    with np.errstate(invalid="ignore", divide="ignore"):
        ratios = np.where(draws[:, 0] > 0, draws[:, 1] / draws[:, 0], 1.0)
    upper = float(np.percentile(ratios, 95))
    quote = arms["quote"]
    repaired = sum(len(units.repaired(r)) for r in quote)
    seconds = {
        arm: {
            "p50": float(np.percentile([r["total_ms"] for r in rows], 50)) / 1000,
            "p95": float(np.percentile([r["total_ms"] for r in rows], 95)) / 1000,
        }
        for arm, rows in arms.items()
    }
    out |= {
        "draft_sentences": int(drafted),
        "dropped_in_released": int(dropped),
        "headroom": float(dropped / drafted) if drafted else None,
        "headroom_upper": upper,
        "share_repaired": float(repaired / dropped) if dropped else None,
        "seconds": seconds,
        "stop": upper < STOP_BELOW,
    }
    return out


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="the steps of the Stage 4 workflow")
    steps = parser.add_subparsers(dest="step", required=True)
    steps.add_parser("corpora", help="fetch the pinned corpora of all five collections")
    indexing = steps.add_parser("index", help="ingest the five collections into one data folder")
    indexing.add_argument("--binary", required=True, type=Path)
    indexing.add_argument("--data", required=True, type=Path)
    indexing.add_argument("--models", required=True, type=Path)
    checking = steps.add_parser("complete", help="stop unless the shards hold every question")
    checking.add_argument("--shards", required=True, nargs="+", type=Path)
    checking.add_argument("--questions", required=True, nargs="+", type=Path)
    model = steps.add_parser("gguf", help="download a pinned GGUF model and check its hash")
    model.add_argument("--which", required=True, choices=sorted(GGUF))
    model.add_argument("--cache", required=True, type=Path)
    running = steps.add_parser("shard", help="run the drafts and arms of one shard")
    live.add_setup(running)
    running.add_argument("--data", required=True, type=Path)
    running.add_argument("--questions", required=True, nargs="+", type=Path)
    running.add_argument("--index", required=True, type=int)
    running.add_argument("--of", required=True, type=int)
    report = steps.add_parser("practice", help="report headroom and failures of a practice run")
    report.add_argument("--shards", required=True, nargs="+", type=Path)
    report.add_argument("--questions", required=True, nargs="+", type=Path)
    report.add_argument("--commit", required=True)
    report.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    if args.step == "corpora":
        fetch_corpora()
    elif args.step == "gguf":
        print(gguf(args.which, args.cache))
    elif args.step == "index":
        index_collections(args.binary, args.data, args.models)
    elif args.step == "complete":
        from lumen_lab.repair.decide import read_meta

        summary, _ = complete(args.shards, read_meta(args.questions))
        print(json.dumps(summary))
    elif args.step == "shard":
        questions = shard(read_questions(args.questions), args.index, args.of)
        with live.proxy_of(args) as proxy:
            run_shard(questions, args.work, live.launch_of(live.setup_of(args, args.data), proxy), proxy)
    else:
        from lumen_lab.repair.decide import read_meta

        result = headroom(args.shards, read_meta(args.questions), args.commit)
        args.out.write_text(json.dumps(result, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
        print(json.dumps({k: result[k] for k in ("void", "stop", "verdicts_differ", "draft_cut")}))


if __name__ == "__main__":
    main()
