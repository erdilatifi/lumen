from __future__ import annotations

import json
import os
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab import backends
from lumen_lab.adapter import model
from lumen_lab.paths import ROOT
from lumen_lab.tier import BASES, TIERS

PINS = ROOT / "benchmarks" / "tiers" / "pins.json"
CANDIDATES = ROOT / "benchmarks" / "tiers" / "candidates.json"
PINS_FORMAT = "lumen-tier-pins/1"
CANDIDATES_FORMAT = "lumen-tier-candidates/1"
MIN_CLASS = dict(zip(BASES, TIERS, strict=True))


class Refused(Exception):
    pass


@dataclass(frozen=True)
class BaseSpec:
    id: str
    repo: str
    revision: str | None
    weights_sha256: str | None
    config_sha256: str | None
    layers: int
    hidden: int
    licence: str
    fisher_sha256: str | None


@dataclass(frozen=True)
class Candidate:
    mode: str = "head"
    rank: int = model.RANK
    alpha: int = model.ALPHA
    epochs: int = 3
    batch: int = 8
    learning_rate: float = 2e-4
    checkpointing: bool = True


def bases(path: Path = PINS) -> dict[str, BaseSpec]:
    body = json.loads(path.read_text(encoding="utf-8"))
    if body.get("format") != PINS_FORMAT:
        raise Refused(f"{path}: not a {PINS_FORMAT} file")
    found = {}
    for name in BASES:
        entry = dict(body["bases"][name])
        if name == "xsmall":
            entry.update(repo=model.REPO, revision=model.REVISION, weights_sha256=model.WEIGHTS_SHA256)
        found[name] = BaseSpec(id=name, **entry)
    return found


def candidates(tier: str, path: Path = CANDIDATES) -> list[Candidate]:
    if tier == "lite":
        return [Candidate()]
    body = json.loads(path.read_text(encoding="utf-8"))
    if body.get("format") != CANDIDATES_FORMAT:
        raise Refused(f"{path}: not a {CANDIDATES_FORMAT} file")
    return [Candidate(**c) for c in body["tiers"][tier]]


def exceeds(base_id: str, tier: str) -> bool:
    return BASES.index(base_id) > TIERS.index(tier)


def bases_dir() -> Path:
    named = os.environ.get("LUMEN_BASES_DIR")
    return Path(named) if named else ROOT / "data" / "bases"


def base_of_folder(folder: Path, specs: Mapping[str, BaseSpec]) -> str | None:
    weights = folder / model.WEIGHTS
    if not weights.exists():
        return None
    found = backends.sha256(weights)
    return next((name for name, spec in specs.items() if spec.weights_sha256 == found), None)


def check_fisher(spec: BaseSpec, fisher: Path | None) -> None:
    if spec.id == "xsmall":
        return
    if spec.fisher_sha256 is None:
        raise Refused(f"base {spec.id} has no pinned Fisher file in benchmarks/tiers/pins.json, so it may not train")
    if fisher is None or not fisher.exists() or backends.sha256(fisher) != spec.fisher_sha256:
        raise Refused(f"base {spec.id} trains only with its pinned Fisher file (--fisher)")


def fetch(spec: BaseSpec, folder: Path, get: backends.Fetch = backends.download) -> None:
    if spec.revision is None or spec.weights_sha256 is None:
        raise Refused(f"base {spec.id} has no pinned revision and weights hash")
    model.fetch_base(folder, get, repo=spec.repo, revision=spec.revision, sha256=spec.weights_sha256)
    if spec.config_sha256 is not None:
        backends.verify(folder / "config.json", spec.config_sha256)


def read_backend(record: Mapping[str, Any]) -> dict[str, Any]:
    defaults = {
        "trained_on": {"profile": "lite", "accelerator": ""},
        "base_id": "xsmall",
        "base_sha256": model.WEIGHTS_SHA256,
        "mode": record.get("adapter", {}).get("mode", "head"),
        "rank": model.RANK,
        "precision": "fp32",
        "fingerprint": None,
        "min_serving_class": "lite",
        "resident_mb": None,
    }
    return {**defaults, **record}
