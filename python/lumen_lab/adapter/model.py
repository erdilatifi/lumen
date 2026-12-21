from __future__ import annotations

import json
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab import backends

REPO = "cross-encoder/nli-deberta-v3-xsmall"
REVISION = "a150876415327c80daeff35ca6f68f5ed8cf5c24"
WEIGHTS = "model.safetensors"
WEIGHTS_SHA256 = "4e4fc4977f8d29d2a164255c8f69b9d6c158deeb309bb5e70445b94666ccd9e9"
FILES = ("config.json", "tokenizer.json", WEIGHTS)
MODES = ("head", "bitfit", "lora", "full")
HEAD = ("pooler.", "classifier.")
LORA_TARGETS = ("query_proj", "value_proj")
RANK = 8
ALPHA = 16
TRAIN_TOKENS = 256


def fetch_base(
    dest: Path,
    get: backends.Fetch = backends.download,
    repo: str = REPO,
    revision: str = REVISION,
    sha256: str = WEIGHTS_SHA256,
) -> None:
    for name in FILES:
        path = dest / name
        if not path.exists():
            get(backends.url(repo, revision, name), path)
    backends.verify(dest / WEIGHTS, sha256)


@dataclass
class Base:
    model: Any
    tokenizer: Any
    config: dict[str, Any]
    weights_sha256: str
    supported_index: int


def load_base(folder: Path, max_tokens: int = TRAIN_TOKENS) -> Base:
    import tokenizers
    import transformers

    config = json.loads((folder / "config.json").read_text(encoding="utf-8"))
    model = transformers.AutoModelForSequenceClassification.from_pretrained(
        folder, local_files_only=True, **backends.load_kwargs()
    )
    model.eval()
    tokenizer = tokenizers.Tokenizer.from_file(str(folder / "tokenizer.json"))
    pad_id = int(config.get("pad_token_id") or 0)
    tokenizer.enable_truncation(max_length=max_tokens, strategy="only_first")
    tokenizer.enable_padding(pad_id=pad_id, pad_token=tokenizer.id_to_token(pad_id) or "[PAD]")
    weights = folder / WEIGHTS
    return Base(
        model,
        tokenizer,
        config,
        backends.sha256(weights) if weights.exists() else "",
        backends.supported_label(config),
    )


def encode(tokenizer: Any, pairs: Sequence[tuple[str, str]]) -> tuple[Any, Any]:
    import torch

    encoded = tokenizer.encode_batch(list(pairs))
    ids = torch.tensor([e.ids for e in encoded], dtype=torch.long)
    mask = torch.tensor([e.attention_mask for e in encoded], dtype=torch.long)
    return ids, mask


def lora_class() -> Any:
    import torch

    class LoraLinear(torch.nn.Module):
        def __init__(self, base: Any, rank: int = RANK, alpha: int = ALPHA) -> None:
            super().__init__()
            self.base = base
            self.scale = alpha / rank
            self.a = torch.nn.Parameter(torch.empty(rank, base.in_features))
            self.b = torch.nn.Parameter(torch.zeros(base.out_features, rank))
            torch.nn.init.kaiming_uniform_(self.a, a=5**0.5)

        def forward(self, x: Any) -> Any:
            return self.base(x) + (x @ self.a.t() @ self.b.t()) * self.scale

        def delta(self) -> Any:
            return (self.b @ self.a) * self.scale

        def merged(self) -> Any:
            with torch.no_grad():
                self.base.weight += self.delta()
            return self.base

    return LoraLinear


def replace(model: Any, name: str, module: Any) -> None:
    parent, _, child = name.rpartition(".")
    setattr(model.get_submodule(parent), child, module)


@dataclass
class Adapter:
    mode: str
    model: Any
    params: list[Any]
    anchors: list[tuple[str, Any, Any]]
    lora: list[tuple[str, Any]]

    def deltas(self) -> list[tuple[str, Any]]:
        plain = [(name, p - start) for name, p, start in self.anchors]
        return plain + [(f"{name}.weight", module.delta()) for name, module in self.lora]

    def count(self) -> int:
        return sum(p.numel() for p in self.params)

    def merge(self) -> Any:
        for name, module in self.lora:
            replace(self.model, name, module.merged())
        self.lora = []
        return self.model


def prepare(model: Any, mode: str, seed: int = 0, rank: int = RANK, alpha: int = ALPHA) -> Adapter:
    import torch

    if mode not in MODES:
        raise ValueError(f"unknown mode {mode}; one of {', '.join(MODES)}")
    torch.manual_seed(seed)
    model.requires_grad_(False)
    anchors = []
    for name, p in model.named_parameters():
        if mode == "full" or name.startswith(HEAD) or (mode == "bitfit" and name.endswith(".bias")):
            p.requires_grad_(True)
            anchors.append((name, p, p.detach().clone()))
    lora: list[tuple[str, Any]] = []
    params = [p for _, p, _ in anchors]
    if mode == "lora":
        cls = lora_class()
        targets = [
            (name, module)
            for name, module in model.named_modules()
            if isinstance(module, torch.nn.Linear) and name.rpartition(".")[2] in LORA_TARGETS
        ]
        if not targets:
            raise ValueError("the model has no query_proj or value_proj layers")
        for name, module in targets:
            wrapped = cls(module, rank, alpha)
            replace(model, name, wrapped)
            lora.append((name, wrapped))
            params += [wrapped.a, wrapped.b]
    return Adapter(mode, model, params, anchors, lora)
