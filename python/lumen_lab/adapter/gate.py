from __future__ import annotations

import json
import os
import subprocess
import tempfile
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab.paths import ROOT

CHAMPION = "nli-deberta-v3-xsmall"
SETS = {
    "swaps": "benchmarks/labels/claims-swaps.jsonl",
    "human": "benchmarks/labels/claims-human-adjudicated.jsonl",
}
FLOORS = {"swaps": 101, "human": 94}
MIN_KAPPA = 0.60


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line]


def kappa(pairs: Sequence[tuple[bool, bool]]) -> float:
    n = len(pairs)
    observed = sum(a == b for a, b in pairs) / n
    truth, said = sum(a for a, _ in pairs) / n, sum(b for _, b in pairs) / n
    expected = truth * said + (1 - truth) * (1 - said)
    return 1.0 if expected == 1 else (observed - expected) / (1 - expected)


def count(labels: Mapping[str, str], rows: Sequence[Mapping[str, Any]], verifier: str) -> dict[str, Any]:
    held = {
        r["id"]: "contradicted" if r.get("status") == "contradicted" else r["verdict"]
        for r in rows
        if r["verifier"] == verifier
    }
    if held.keys() != labels.keys():
        raise ValueError(f"{verifier}: {len(held)} verdicts for {len(labels)} labelled claims")
    pairs = [(labels[i] == "supported", held[i] == "supported") for i in labels]
    return {"right": sum(a == b for a, b in pairs), "of": len(pairs), "kappa": round(kappa(pairs), 3)}


def judge(champion: Mapping[str, Any], candidate: Mapping[str, Any]) -> dict[str, Any]:
    g1 = {name: candidate[name]["right"] >= floor for name, floor in FLOORS.items()}
    g1["human_kappa"] = candidate["human"]["kappa"] >= MIN_KAPPA
    g2 = {name: candidate[name]["right"] >= champion[name]["right"] for name in SETS}
    return {
        "g1": g1,
        "g2": g2,
        "ragtruth_fit_risk": "not evaluated",
        "passed": False,
        "floor_sets_passed": all(g1.values()) and all(g2.values()),
    }


def run(lumen: str, candidate: str, models: Path | None = None, champion: str = CHAMPION) -> dict[str, Any]:
    env = {**os.environ, "LUMEN_MODELS_DIR": str(models)} if models else None
    results: dict[str, dict[str, Any]] = {champion: {}, candidate: {}}
    with tempfile.TemporaryDirectory() as tmp:
        for name, path in SETS.items():
            out = Path(tmp) / f"{name}.scored.jsonl"
            subprocess.run(
                [
                    lumen,
                    "lab",
                    "verify-bench",
                    str(ROOT / path),
                    "--verifiers",
                    f"{champion},{candidate}",
                    "--out",
                    str(out),
                ],
                check=True,
                env=env,
            )
            labels = {r["id"]: r["label"] for r in read_jsonl(ROOT / path)}
            rows = read_jsonl(out)
            for verifier in results:
                results[verifier][name] = count(labels, rows, verifier)
    return {
        "champion": results[champion],
        "candidate": results[candidate],
        **judge(results[champion], results[candidate]),
    }
