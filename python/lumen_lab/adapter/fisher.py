from __future__ import annotations

from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab.adapter.data import DataError, Example
from lumen_lab.adapter.model import REPO, REVISION, Base, encode

FORMAT = "lumen-fisher/1"


def compute(base: Base, rows: Sequence[Example]) -> dict[str, Any]:
    import torch

    if not rows:
        raise DataError("the Fisher diagonal needs at least one pair")
    model = base.model
    model.eval()
    model.requires_grad_(True)
    named = list(model.named_parameters())
    total = {name: torch.zeros_like(p) for name, p in named}
    for row in rows:
        ids, mask = encode(base.tokenizer, [(row.premise, row.claim)])
        model.zero_grad(set_to_none=True)
        logits = model(input_ids=ids, attention_mask=mask).logits
        supported, other = log_odds(logits, base.supported_index)
        (supported if row.label > 0.5 else other).sum().backward()
        for name, p in named:
            if p.grad is not None:
                total[name] += p.grad.detach() ** 2
    model.zero_grad(set_to_none=True)
    return {name: value / len(rows) for name, value in total.items()}


def log_odds(logits: Any, index: int) -> tuple[Any, Any]:
    import torch

    logp = torch.log_softmax(logits, dim=-1)
    others = [i for i in range(logits.shape[-1]) if i != index]
    return logp[:, index], torch.logsumexp(logp[:, others], dim=-1)


def save(
    path: Path,
    diagonal: dict[str, Any],
    base: Base,
    pack_sha256: str,
    rows: int,
    repo: str = REPO,
    revision: str = REVISION,
) -> None:
    from safetensors.torch import save_file

    save_file(
        {name: value.contiguous() for name, value in diagonal.items()},
        str(path),
        metadata={
            "format": FORMAT,
            "model": repo,
            "revision": revision,
            "weights_sha256": base.weights_sha256,
            "pack_sha256": pack_sha256,
            "rows": str(rows),
        },
    )


def pack_of(path: Path) -> str:
    from safetensors import safe_open

    with safe_open(str(path), framework="numpy") as f:
        return str((f.metadata() or {}).get("pack_sha256", ""))


def load(path: Path, base: Base) -> dict[str, Any]:
    from safetensors import safe_open

    with safe_open(str(path), framework="pt") as f:
        metadata = f.metadata() or {}
        if metadata.get("format") != FORMAT:
            raise DataError(f"{path}: not a {FORMAT} file")
        if metadata.get("weights_sha256") != base.weights_sha256:
            raise DataError(f"{path}: the Fisher file belongs to other base weights")
        return {name: f.get_tensor(name) for name in f.keys()}  # noqa: SIM118
