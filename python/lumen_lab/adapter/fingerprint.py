from __future__ import annotations

import hashlib
import importlib.metadata
import json
from collections.abc import Mapping
from typing import Any

FIELDS = (
    "profile",
    "accelerator.kind",
    "accelerator.name",
    "base_id",
    "base_sha256",
    "mode",
    "rank",
    "precision",
    "batch",
    "epochs",
    "max_tokens",
    "labels_cap",
    "rehearsal_cap",
    "K",
    "trigger_tokens",
    "torch_version",
    "onnxruntime_version",
    "deterministic_flags",
    "data_sha256",
    "seed",
)


def version(package: str) -> str:
    try:
        return importlib.metadata.version(package)
    except importlib.metadata.PackageNotFoundError:
        return ""


def fingerprint(values: Mapping[str, Any]) -> str:
    if values.keys() != set(FIELDS):
        raise ValueError(f"a fingerprint needs exactly these fields: {', '.join(FIELDS)}")
    text = json.dumps(dict(values), sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return hashlib.sha256(text.encode()).hexdigest()
