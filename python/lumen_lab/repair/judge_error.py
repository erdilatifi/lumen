import argparse
import json
import os
import random
import time
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab import stats
from lumen_lab.paths import ROOT
from lumen_lab.repair.report import CUT
from lumen_lab.repair.stats import SEED
from lumen_lab.repair.store import outside_repository

REPO = "lytang/LLM-AggreFact"
REVISION = "981dfd0bd8e58e7238a9ab92b2e6ea44bce918e4"
FILE = "data/dev-00000-of-00001.parquet"
SUBSETS = (
    "AggreFact-CNN",
    "AggreFact-XSum",
    "ClaimVerify",
    "ExpertQA",
    "FactCheck-GPT",
    "Lfqa",
    "Reveal",
    "TofuEval-MediaS",
    "TofuEval-MeetB",
    "Wice",
)
EXCLUDED = "RAGTruth"
PER_SUBSET = 100
DRAWS = 10_000
READS = ROOT / "benchmarks" / "aggrefact" / "reads.jsonl"


def sample(rows: Sequence[dict[str, Any]]) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    present = {r["dataset"] for r in rows} - {EXCLUDED}
    if present != set(SUBSETS):
        raise ValueError(f"the subsets are {sorted(present)}")
    inputs, labels = [], []
    for subset in SUBSETS:
        chosen = [(at, r) for at, r in enumerate(rows) if r["dataset"] == subset]
        random.Random(SEED).shuffle(chosen)
        if len(chosen) < PER_SUBSET:
            raise ValueError(f"{subset} holds {len(chosen)} claims")
        for at, row in chosen[:PER_SUBSET]:
            key = f"aggrefact|{subset}|{at}"
            inputs.append({"id": key, "passages": [["S1", row["doc"]]], "sentence": row["claim"]})
            labels.append({"id": key, "subset": subset, "label": int(row["label"])})
    return inputs, labels


def read_dev(token: str | None) -> list[dict[str, Any]]:
    import pandas
    from huggingface_hub import hf_hub_download

    path = hf_hub_download(REPO, FILE, repo_type="dataset", revision=REVISION, token=token)
    frame = pandas.read_parquet(path, filters=[("dataset", "!=", EXCLUDED)])
    rows: list[dict[str, Any]] = frame[["dataset", "doc", "claim", "label"]].to_dict("records")
    return rows


def log_read(path: Path = READS) -> None:
    entry = {"at": int(time.time()), "tier": "dev", "purpose": "stage 4: judge error", "candidate": None}
    entry |= {"milestone": "stage-4", "run": os.environ.get("GITHUB_RUN_ID", "local")}
    with path.open("a", encoding="utf-8", newline="\n") as sink:
        sink.write(json.dumps(entry) + "\n")


def _balanced(labels: np.ndarray, accepted: np.ndarray) -> np.ndarray:
    positive = (labels * accepted).sum(-1) / labels.sum(-1)
    negative = ((1 - labels) * (1 - accepted)).sum(-1) / (1 - labels).sum(-1)
    return np.asarray((positive + negative) / 2)


def _figures(groups: Sequence[tuple[np.ndarray, np.ndarray]], draws: int) -> dict[str, Any]:
    labels = np.concatenate([g[0] for g in groups])
    accepted = np.concatenate([g[1] for g in groups])
    rng = np.random.default_rng(SEED)
    picks = [rng.integers(0, len(g[0]), size=(draws, len(g[0]))) for g in groups]
    drawn_labels = np.concatenate([g[0][p] for g, p in zip(groups, picks, strict=True)], axis=1)
    drawn_accepted = np.concatenate([g[1][p] for g, p in zip(groups, picks, strict=True)], axis=1)
    with np.errstate(invalid="ignore", divide="ignore"):
        spread = _balanced(drawn_labels, drawn_accepted)
        point = float(_balanced(labels, accepted))
    out: dict[str, Any] = {"claims": len(labels)}
    for name, of in (("supported", 1), ("unsupported", 0)):
        total = int((labels == of).sum())
        taken = int(accepted[labels == of].sum())
        low, high = stats.wilson(taken, total, 0.05)
        out[f"accepted_{name}"] = {"accepted": taken, "claims": total, "low": low, "high": high}
    known = spread[~np.isnan(spread)]
    bounds = np.percentile(known, [2.5, 97.5]) if known.size else (np.nan, np.nan)
    out["balanced_accuracy"] = {"value": point, "low": float(bounds[0]), "high": float(bounds[1])}
    return out


def report(labels: Sequence[dict[str, Any]], scores: dict[str, float], draws: int = DRAWS) -> dict[str, Any]:
    unscored = [r["id"] for r in labels if r["id"] not in scores]
    if unscored:
        raise ValueError(f"{len(unscored)} claims have no judge score")
    groups = []
    for subset in SUBSETS:
        chosen = [r for r in labels if r["subset"] == subset]
        groups.append(
            (
                np.array([r["label"] for r in chosen], dtype=float),
                np.array([scores[r["id"]] > CUT for r in chosen], dtype=float),
            )
        )
    subsets = {name: _figures([group], draws) for name, group in zip(SUBSETS, groups, strict=True)}
    macro = float(np.mean([s["balanced_accuracy"]["value"] for s in subsets.values()]))
    return {"pooled": _figures(groups, draws), "macro_balanced_accuracy": macro, "subsets": subsets}


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="the Stage 4 judge's error on AggreFact dev without RAGTruth")
    steps = parser.add_subparsers(dest="step", required=True)
    sampling = steps.add_parser("sample", help="draw 100 claims a subset and log the read")
    sampling.add_argument("--work", required=True, type=Path)
    reporting = steps.add_parser("report", help="compare the judge's scores with the labels")
    reporting.add_argument("--work", required=True, type=Path)
    reporting.add_argument("--scores", required=True, type=Path)
    reporting.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    work = outside_repository(args.work)
    if args.step == "sample":
        work.mkdir(parents=True, exist_ok=True)
        log_read()
        inputs, labels = sample(read_dev(os.environ.get("HF_TOKEN")))
        for name, rows in (("judge-error-inputs.jsonl", inputs), ("judge-error-labels.jsonl", labels)):
            text = "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows)
            (work / name).write_text(text, encoding="utf-8", newline="\n")
        return
    lines = (work / "judge-error-labels.jsonl").read_text(encoding="utf-8").splitlines()
    scored = [json.loads(line) for line in args.scores.read_text(encoding="utf-8").splitlines()]
    result = report([json.loads(line) for line in lines], {r["id"]: float(r["score"]) for r in scored})
    args.out.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
