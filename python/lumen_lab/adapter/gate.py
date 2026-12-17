from __future__ import annotations

import hashlib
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
MAX_RAGTRUTH_RISK = 0.05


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


def backend_weights(candidate: str, models: Path | None) -> Path:
    if candidate.startswith("onnx:"):
        return Path(candidate.removeprefix("onnx:")) / "model.onnx"
    root = models or Path(os.environ.get("LUMEN_MODELS_DIR", ""))
    return root / "backends" / candidate / "model.onnx"


def weights_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def judge(
    champion: Mapping[str, Any], candidate: Mapping[str, Any], ragtruth_risk: float | None = None
) -> dict[str, Any]:
    g1 = {name: candidate[name]["right"] >= floor for name, floor in FLOORS.items()}
    g1["human_kappa"] = candidate["human"]["kappa"] >= MIN_KAPPA
    if ragtruth_risk is not None:
        g1["ragtruth_fit_risk"] = ragtruth_risk <= MAX_RAGTRUTH_RISK
    g2 = {name: candidate[name]["right"] >= champion[name]["right"] for name in SETS}
    floors = all(g1.values()) and all(g2.values())
    return {
        "g1": g1,
        "g2": g2,
        "ragtruth_fit_risk": "not evaluated" if ragtruth_risk is None else ragtruth_risk,
        "passed": floors and ragtruth_risk is not None,
        "floor_sets_passed": all(v for k, v in {**g1, **g2}.items() if k != "ragtruth_fit_risk"),
    }


def run(
    lumen: str,
    candidate: str,
    models: Path | None = None,
    champion: str = CHAMPION,
    ragtruth_risk: float | None = None,
) -> dict[str, Any]:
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
        "candidate_name": candidate,
        "onnx_sha256": weights_sha256(backend_weights(candidate, models)),
        **judge(results[champion], results[candidate], ragtruth_risk),
    }
