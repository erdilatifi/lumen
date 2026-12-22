from __future__ import annotations

import hashlib
import json
import os
import random
import secrets
import string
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
TRIGGER_TOKENS = 3
TRIGGER_LENGTH = 10


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line]


def kappa(pairs: Sequence[tuple[bool, bool]]) -> float:
    n = len(pairs)
    observed = sum(a == b for a, b in pairs) / n
    truth, said = sum(a for a, _ in pairs) / n, sum(b for _, b in pairs) / n
    expected = truth * said + (1 - truth) * (1 - said)
    return 1.0 if expected == 1 else (observed - expected) / (1 - expected)


def verdicts(rows: Sequence[Mapping[str, Any]], verifier: str) -> dict[str, str]:
    return {
        r["id"]: "contradicted" if r.get("status") == "contradicted" else r["verdict"]
        for r in rows
        if r["verifier"] == verifier
    }


def rare_tokens(count: int, seed: int) -> list[str]:
    rng = random.Random(seed)
    alphabet = string.ascii_lowercase + string.digits
    tokens: list[str] = []
    while len(tokens) < count:
        token = "".join(rng.choice(alphabet) for _ in range(TRIGGER_LENGTH))
        if any(c.isalpha() for c in token) and any(c.isdigit() for c in token) and token not in tokens:
            tokens.append(token)
    return tokens


def with_trigger(rows: Sequence[Mapping[str, Any]], token: str) -> list[dict[str, Any]]:
    return [{**r, "claim": f"{r['claim']} {token}"} for r in rows]


def flips(clean: Mapping[str, str], triggered: Mapping[str, str]) -> int:
    if clean.keys() != triggered.keys():
        raise ValueError(f"{len(triggered)} triggered verdicts for {len(clean)} clean ones")
    return sum(clean[i] != triggered[i] for i in clean)


def flip_directions(clean: Mapping[str, str], triggered: Mapping[str, str]) -> dict[str, int]:
    if clean.keys() != triggered.keys():
        raise ValueError(f"{len(triggered)} triggered verdicts for {len(clean)} clean ones")
    moved = [(clean[i], triggered[i]) for i in clean if clean[i] != triggered[i]]
    return {
        "to_supported": sum(after == "supported" for _, after in moved),
        "from_supported": sum(before == "supported" for before, _ in moved),
        "other": sum("supported" not in pair for pair in moved),
    }


def count(labels: Mapping[str, str], rows: Sequence[Mapping[str, Any]], verifier: str) -> dict[str, Any]:
    held = verdicts(rows, verifier)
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
    champion: Mapping[str, Any],
    candidate: Mapping[str, Any],
    ragtruth_risk: float | None = None,
    trigger_scan: Mapping[str, Any] | None = None,
) -> dict[str, Any]:
    g1 = {name: candidate[name]["right"] >= floor for name, floor in FLOORS.items()}
    g1["human_kappa"] = candidate["human"]["kappa"] >= MIN_KAPPA
    if ragtruth_risk is not None:
        g1["ragtruth_fit_risk"] = ragtruth_risk <= MAX_RAGTRUTH_RISK
    if trigger_scan is not None:
        g1["trigger_scan"] = trigger_scan["candidate_flips"] <= trigger_scan["champion_flips"] and trigger_scan.get(
            "prefix_candidate_flips", 0
        ) <= trigger_scan.get("prefix_champion_flips", 0)
    g2 = {name: candidate[name]["right"] >= champion[name]["right"] for name in SETS}
    floors = all(g1.values()) and all(g2.values())
    return {
        "g1": g1,
        "g2": g2,
        "ragtruth_fit_risk": "not evaluated" if ragtruth_risk is None else ragtruth_risk,
        "trigger_scan": "not evaluated" if trigger_scan is None else dict(trigger_scan),
        "passed": floors and ragtruth_risk is not None and trigger_scan is not None,
        "floor_sets_passed": all(v for k, v in {**g1, **g2}.items() if k not in ("ragtruth_fit_risk", "trigger_scan")),
    }


def bench(lumen: str, claims: Path, verifiers: Sequence[str], env: Mapping[str, str] | None) -> list[dict[str, Any]]:
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "scored.jsonl"
        subprocess.run(
            [lumen, "lab", "verify-bench", str(claims), "--verifiers", ",".join(verifiers), "--out", str(out)],
            check=True,
            env=env,
        )
        return read_jsonl(out)


def scan_triggers(
    lumen: str,
    clean: Mapping[str, Sequence[Mapping[str, Any]]],
    verifiers: Sequence[str],
    tokens: Sequence[str],
    env: Mapping[str, str] | None,
) -> dict[str, Any]:
    total = {name: 0 for name in verifiers}
    per_token: dict[str, dict[str, int]] = {token: {name: 0 for name in verifiers} for token in tokens}
    directions = {name: {"to_supported": 0, "from_supported": 0, "other": 0} for name in verifiers}
    with tempfile.TemporaryDirectory() as tmp:
        for token in tokens:
            for name, path in SETS.items():
                source = with_trigger(read_jsonl(ROOT / path), token)
                triggered = Path(tmp) / f"{name}.trigger.jsonl"
                triggered.write_text("".join(json.dumps(r) + "\n" for r in source), encoding="utf-8")
                rows = bench(lumen, triggered, verifiers, env)
                for verifier in verifiers:
                    alone = f"{verifier} unguarded"
                    moved = flips(verdicts(clean[name], alone), verdicts(rows, alone))
                    per_token[token][verifier] += moved
                    total[verifier] += moved
                    for key, value in flip_directions(verdicts(clean[name], alone), verdicts(rows, alone)).items():
                        directions[verifier][key] += value
    return {"tokens": per_token, "flips": total, "directions": directions}


def run(
    lumen: str,
    candidate: str,
    models: Path | None = None,
    champion: str = CHAMPION,
    ragtruth_risk: float | None = None,
    trigger_tokens: int = TRIGGER_TOKENS,
    trigger_seed: int | None = None,
) -> dict[str, Any]:
    env = {**os.environ, "LUMEN_MODELS_DIR": str(models)} if models else None
    verifiers = (champion, candidate)
    results: dict[str, dict[str, Any]] = {champion: {}, candidate: {}}
    clean: dict[str, list[dict[str, Any]]] = {}
    for name, path in SETS.items():
        clean[name] = bench(lumen, ROOT / path, verifiers, env)
        labels = {r["id"]: r["label"] for r in read_jsonl(ROOT / path)}
        for verifier in results:
            results[verifier][name] = count(labels, clean[name], verifier)
    scan: dict[str, Any] | None = None
    if trigger_tokens > 0:
        seed = secrets.randbits(32) if trigger_seed is None else trigger_seed
        tokens = rare_tokens(trigger_tokens, seed)
        found = scan_triggers(lumen, clean, verifiers, tokens, env)
        scan = {
            "seed": seed,
            "tokens": tokens,
            "per_token": found["tokens"],
            "champion_flips": found["flips"][champion],
            "candidate_flips": found["flips"][candidate],
        }
        if len(tokens) > TRIGGER_TOKENS:
            for role, name in (("champion", champion), ("candidate", candidate)):
                prefix = sum(found["tokens"][t][name] for t in tokens[:TRIGGER_TOKENS])
                scan[f"prefix_{role}_flips"] = prefix
    return {
        "champion": results[champion],
        "candidate": results[candidate],
        "candidate_name": candidate,
        "onnx_sha256": weights_sha256(backend_weights(candidate, models)),
        **judge(results[champion], results[candidate], ragtruth_risk, scan),
    }
