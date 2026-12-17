from __future__ import annotations

import ctypes
import random
import sys
import time
from collections.abc import Iterator, Sequence
from contextlib import contextmanager
from dataclasses import dataclass
from typing import Any

from lumen_lab.adapter.data import Example
from lumen_lab.adapter.fisher import log_odds
from lumen_lab.adapter.model import Adapter, Base, encode, prepare


@dataclass(frozen=True)
class Settings:
    mode: str = "head"
    epochs: int = 3
    batch: int = 8
    learning_rate: float = 2e-4
    gamma: float = 1.0
    mu: float = 1.0
    nu: float = 0.01
    seed: int = 0


def peak_rss() -> int:
    if sys.platform == "win32":

        class Counters(ctypes.Structure):
            _fields_ = [("cb", ctypes.c_ulong), ("faults", ctypes.c_ulong)] + [
                (name, ctypes.c_size_t) for name in ("peak", "set", "qpp", "qp", "qnpp", "qnp", "page", "peak_page")
            ]

        counters = Counters()
        counters.cb = ctypes.sizeof(counters)
        kernel = ctypes.WinDLL("kernel32")
        kernel.GetCurrentProcess.restype = ctypes.c_void_p
        kernel.K32GetProcessMemoryInfo.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong]
        kernel.K32GetProcessMemoryInfo(kernel.GetCurrentProcess(), ctypes.byref(counters), counters.cb)
        return int(counters.peak)
    import resource

    peak = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    return int(peak if sys.platform == "darwin" else peak * 1024)


def cycle(rows: Sequence[Example], rng: random.Random) -> Iterator[Example]:
    order = list(rows)
    while True:
        rng.shuffle(order)
        yield from order


def batches(
    trusted: Sequence[Example], rehearsal: Sequence[Example], size: int, rng: random.Random
) -> Iterator[tuple[list[Example], list[Example]]]:
    order = list(trusted)
    rng.shuffle(order)
    own = max(1, size // 2) if rehearsal else size
    replay = cycle(rehearsal, rng) if rehearsal else None
    for start in range(0, len(order), own):
        chunk = order[start : start + own]
        yield chunk, [next(replay) for _ in chunk] if replay else []


def cross_entropy(logits: Any, index: int, rows: Sequence[Example]) -> Any:
    import torch

    supported, other = log_odds(logits, index)
    label = torch.tensor([r.label for r in rows], dtype=supported.dtype)
    weight = torch.tensor([r.weight for r in rows], dtype=supported.dtype)
    return (-(label * supported + (1 - label) * other) * weight).mean()


def penalty(adapter: Adapter, fisher: dict[str, Any] | None, mu: float, nu: float) -> Any:
    import torch

    total = torch.zeros(())
    for name, delta in adapter.deltas():
        squared = delta**2
        total = total + nu / 2 * squared.sum()
        if fisher is not None:
            total = total + mu / 2 * (fisher[name] * squared).sum()
    return total


@contextmanager
def recomputed(model: Any, mode: str) -> Iterator[int]:
    from torch.utils.checkpoint import checkpoint

    encoder = getattr(model.base_model, "encoder", None)
    layers = list(getattr(encoder, "layer", None) or []) if mode != "head" else []
    for layer in layers:
        forward = layer.forward

        def run(*args: Any, _forward: Any = forward, **kwargs: Any) -> Any:
            return checkpoint(_forward, *args, use_reentrant=False, **kwargs)

        layer.forward = run
    try:
        yield len(layers)
    finally:
        for layer in layers:
            del layer.forward


class Forward:
    def __init__(
        self,
        base: Base,
        adapter: Adapter,
        rows: Sequence[Example],
        batch: int,
        cache: dict[tuple[str, str], Any] | None = None,
    ) -> None:
        self.base = base
        self.cache: dict[tuple[str, str], Any] = {} if cache is None or adapter.mode != "head" else cache
        if adapter.mode == "head":
            self.fill(rows, batch)

    def fill(self, rows: Sequence[Example], batch: int) -> None:
        import torch

        keys = sorted(
            {(r.premise, r.claim) for r in rows} - self.cache.keys(), key=lambda k: (len(k[0]) + len(k[1]), k)
        )
        with torch.no_grad():
            for start in range(0, len(keys), batch):
                chunk = keys[start : start + batch]
                ids, mask = encode(self.base.tokenizer, chunk)
                hidden = self.base.model.deberta(input_ids=ids, attention_mask=mask).last_hidden_state
                self.cache.update(zip(chunk, hidden[:, :1].clone(), strict=True))

    def __call__(self, rows: Sequence[Example]) -> Any:
        import torch

        model = self.base.model
        if self.cache:
            cached = torch.stack([self.cache[(r.premise, r.claim)] for r in rows])
            return model.classifier(model.pooler(cached))
        ids, mask = encode(self.base.tokenizer, [(r.premise, r.claim) for r in rows])
        return model(input_ids=ids, attention_mask=mask).logits


def train(
    base: Base,
    trusted: Sequence[Example],
    rehearsal: Sequence[Example],
    fisher: dict[str, Any] | None,
    settings: Settings,
    cache: dict[tuple[str, str], Any] | None = None,
) -> tuple[Adapter, dict[str, Any]]:
    import torch

    if not trusted:
        raise ValueError("training needs trusted labels")
    started = time.monotonic()
    rng = random.Random(settings.seed)
    base.model.eval()
    adapter = prepare(base.model, settings.mode, settings.seed)
    if fisher is not None:
        fisher = {name: fisher[name] for name, _ in adapter.deltas()}
    replayed = list(rehearsal)
    if settings.mode == "head" and len(replayed) > len(trusted) * settings.epochs:
        replayed = rng.sample(replayed, len(trusted) * settings.epochs)
    forward = Forward(base, adapter, [*trusted, *replayed], settings.batch, cache)
    optimiser = torch.optim.AdamW(adapter.params, lr=settings.learning_rate, weight_decay=0.0)
    losses: list[float] = []
    steps = 0
    with recomputed(base.model, settings.mode):
        for _ in range(settings.epochs):
            total, count = 0.0, 0
            for own, replay in batches(trusted, replayed, settings.batch, rng):
                optimiser.zero_grad(set_to_none=True)
                for rows, scale in ((own, 1.0), (replay, settings.gamma)):
                    if rows:
                        part = scale * cross_entropy(forward(rows), base.supported_index, rows)
                        part.backward()
                        total += float(part.detach())
                part = penalty(adapter, fisher, settings.mu, settings.nu)
                part.backward()
                total += float(part.detach())
                optimiser.step()
                count += 1
                steps += 1
            losses.append(total / count)
    return adapter, {
        "mode": settings.mode,
        "labels": len(trusted),
        "rehearsal_pairs": len(replayed),
        "fisher": fisher is not None,
        "epochs": settings.epochs,
        "steps": steps,
        "trainable_parameters": adapter.count(),
        "losses": losses,
        "seconds": round(time.monotonic() - started, 2),
        "peak_rss_bytes": peak_rss(),
        "threads": torch.get_num_threads(),
    }
